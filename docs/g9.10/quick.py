#!/usr/bin/env python3
"""Non-scoring REG-910 diagnosis. Only replay steps 19–20 of quick in a disposable lab."""
import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import re
import signal
import subprocess as sp
import sys
import tempfile
from threading import Thread
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests"))

import g8_load as quick
from g5_load import hashes, iso, metrics, require, save, send
from smoke import DOCKER, docker_env, lab_env, monitor, postgres

G99 = ROOT / "docs/evidence/g9/4d7da84/regression/quick/manifest.json"
# No statement text, parameters, usernames, addresses or free-form error messages.
BACKENDS = """
SELECT coalesce(json_agg(json_build_object(
  'pid',a.pid,'tls',coalesce(s.ssl,false),'backend_start',a.backend_start,
  'query_start',a.query_start,'state',a.state,'wait',a.wait_event,
  'wait_type',a.wait_event_type,'blocked_by',pg_blocking_pids(a.pid))
  ORDER BY a.pid) FILTER (WHERE a.backend_type='client backend'),'[]'),
  count(*) FILTER (WHERE a.backend_type='parallel worker')
FROM pg_stat_activity a LEFT JOIN pg_stat_ssl s USING(pid)
WHERE a.usename='posql_reader';
"""
COUNTERS = ("sessions_active", "queries_started_total", "queries_failed_total",
            "queries_rejected_total", "cancellations_total", "cancel_send_failures_total",
            "rows_total", "session_io_errors_total", "log_dropped_total")


def cpu():
    path = Path("/sys/fs/cgroup/cpu.stat")
    if not path.is_file():
        return {}
    return {k: int(v) for k, v in (line.split() for line in path.read_text().splitlines())
            if k in ("usage_usec", "nr_throttled", "throttled_usec")}


def event(source, line):
    if source == "client":
        # The immutable SqlClient harness exposes one error after Task.WhenAll,
        # not a per-worker identity. Never infer an ordinal from a PG PID.
        match = re.search(r"SqlException (-?\d+) \(state (\d+), class (\d+)\)", line)
        if match:
            return dict(zip(("number", "state", "class"), map(int, match.groups()), strict=True))
        return {"failure": True} if line.startswith("FAIL ") else None
    match = re.search(r"session=(\d+) request=(\d+) (pg=error|pg_cancel_sent=(true|false))\b", line)
    if match:
        reason = re.search(r"\bcause=(timeout|attention|disconnect|shutdown)\b", line)
        return dict(session=int(match[1]), request=int(match[2]), pg_error=match[3] == "pg=error",
                    cancel_sent=None if match[4] is None else match[4] == "true",
                    cause=reason[1] if reason else None)
    return None


def pg_errors(cid):
    # Filter the PG container's bounded tail in memory. PostgreSQL may include
    # SQL and binds in other lines, so never persist the lines themselves.
    logs = sp.run([*DOCKER, "logs", "--tail", "160", cid], env=docker_env(), text=True,
                  stdout=sp.PIPE, stderr=sp.STDOUT, check=True, timeout=8).stdout
    return [dict(pid=int(pid), category=category) for pid, category in re.findall(
        r"\[(\d+)\] (?:ERROR|FATAL):\s+(?:canceling statement due to )?"
        r"(statement timeout|lock timeout|user request|deadlock detected|"
        r"terminating connection|could not receive data from client)\b", logs)
    ]


class Trace:
    warm, duration = quick.PROFILES["quick"]

    def __init__(self, step, observer):
        self.observer, self.pids, self.port = observer, (), None
        self.start = time.monotonic_ns()
        self.data = dict(step=step, samples=[], stderr=[], completed=False)

    def stamp(self):
        return (time.monotonic_ns() - self.start) // 1000

    def update(self, name, *_):
        # g8_load.phase calls this at each ordinary observer heartbeat.
        ts = self.stamp()
        rows, workers = self.observer(BACKENDS).split("|")
        backends = json.loads(rows)
        matches = tuple(b["pid"] for b in backends) == self.pids
        data = metrics(self.port)
        self.data["samples"].append(dict(
            t_us=ts, marker=name, backends=backends, parallel_workers=int(workers),
            same_pids=matches, all_tls=all(b["tls"] for b in backends),
            counters={k: data["posql_" + k] for k in COUNTERS if "posql_" + k in data},
            cpu=cpu()))
        if name not in ("setup", "cleanup", "before_termination"):
            require(matches and all(b["tls"] for b in backends), "diagnostic session mismatch")

    def drain(self, source, pipe):
        for line in pipe:
            record = event(source, line)
            if record and len(self.data["stderr"]) < 128:
                self.data["stderr"].append(dict(t_us=self.stamp(), source=source, **record))

    @contextmanager
    def process(self, source, cmd, env):
        # load.gateway discards stderr. Its profile option would enable timing
        # instrumentation, so run the same loopback settings without that flag.
        with sp.Popen(cmd, stdin=sp.PIPE, stdout=sp.PIPE, stderr=sp.PIPE,
                      text=True, env=lab_env() | env) as child:
            thread = Thread(target=self.drain, args=(source, child.stderr), daemon=True)
            thread.start()
            try:
                yield child
            except BaseException:
                if source == "client":
                    try:
                        self.update("before_termination")
                    except Exception as exc:
                        self.data["sample_error"] = type(exc).__name__
                raise
            finally:
                if child.poll() is None:
                    child.kill()
                child.wait(timeout=5)
                thread.join(timeout=3)
                require(not thread.is_alive(), "stderr did not drain")

    def measure(self, files, pg, credentials, directory):
        step = self.data["step"]
        require(quick.lab.sessions(self.observer) == 0, "sessions at start")
        server_env = pg | credentials | dict(POSQL_PORT="0", POSQL_MODE="staging",
            PGHOST="127.0.0.1", POSQL_BIND="127.0.0.1", POSQL_HEALTH_PORT="0")
        with self.process("gateway", [files[step["path"]]], server_env) as server:
            ready = quick.startup(server)
            require(ready.startswith("PoSQL listening on 127.0.0.1:"), "gateway not ready")
            health = server.stdout.readline().strip()
            require(health.startswith("PoSQL health on 127.0.0.1:"), "missing health")
            self.port = int(health.rsplit(":", 1)[-1])
            self.update("setup")
            env = dict(POSQL_USER=credentials["POSQL_USER"], POSQL_PASSWORD=credentials["POSQL_PASSWORD"],
                       POSQL_PORT=ready.rsplit(":", 1)[1], SSL_CERT_FILE=str(directory/"ca.pem"))
            count = step["clients"]
            cmd = ["dotnet", files["client"], "g8", "load", str(count), str(self.warm),
                   str(self.duration), step["position"] + str(step["rows"])]
            with self.process("client", cmd, env) as client:
                require(quick.startup(client) == "READY", "client setup failed")
                self.pids = quick.sales.tls_sessions(self.observer, count)
                self.data["ready_pids"] = list(self.pids)
                self.update("READY")
                workers = []
                self.update("GO")
                send(client, "GO")
                warm = quick.phase(client, self.observer, self.pids, self, "warmup", self.warm, workers)
                require(warm == "WARMED", "warmup failed")
                self.update("WARMED")
                before = quick.settled(self.port, step)
                self.update("MEASURE")
                send(client, "MEASURE")
                result = quick.phase(client, self.observer, self.pids, self, "measure", self.duration, workers).split()
                require(len(result) == 2 and result[0] == "FINISHED", "measurement failed")
                self.data["elapsed_us"] = int(result[1])
                require(int(result[1]) >= self.duration * 1_000_000, "short measurement")
                self.update("FINISHED")
                after = quick.settled(self.port, step)
                require(quick.sales.tls_sessions(self.observer, count) == self.pids, "changed reader")
                self.update("DUMP")
                send(client, "DUMP")
                # stderr already has its own reader. Don't use communicate here.
                samples = quick.percentiles(client.stdout.read(), count, quick.kinds(step))
                require(client.wait(timeout=30) == 0, "client failed")
                n = samples["walk"]["n"]
                require(n > 0 and samples["page0"] == samples["walk"], "invalid page samples")
                for key, value in (("queries_started", n), ("rows", n*step["rows"])):
                    metric = "posql_" + key + "_total"
                    require(after[metric] - before[metric] == value, "counter mismatch")
                self.data["requests"] = n
            self.data["cleanup_s"] = quick.sales.cleanup(self.observer, self.pids, self.port)
            self.update("cleanup")
            self.data["completed"] = True


def run(args, report):
    files = dict(g7=args.g7.resolve(), g8=args.candidate.resolve(), client=quick.DOTNET)
    baseline = json.loads(G99.read_text())
    report["sha256"] = digests = hashes(files)
    require(digests["g7"] == baseline["sha256"]["g7"] and digests["g7"] != digests["g8"],
            "wrong baseline")
    report["same_client_binary"] = digests["client"] == baseline["sha256"]["client"]
    steps = list(quick.schedule("quick"))[18:20]
    require(steps == baseline["schedule"][18:20] and [s["path"] for s in steps] == ["g8", "g7"]
            and (Trace.warm, Trace.duration) == (1, 2), "quick changed")
    report["revision"] = sp.check_output(["git","rev-parse","HEAD"], text=True, cwd=ROOT).strip()
    with tempfile.TemporaryDirectory() as tmp, postgres(parallel_lab=True) as (cid, pg), monitor(cid) as observer:
        pg, directory, tds, login = quick.sales.secure_pg(cid, pg, Path(tmp))
        pg["POSQL_SQL_PROFILE"] = "sales-v2"
        quick.g7_pg.million_fixture(cid)
        report["environment"] = quick.g7_pg.plan_environment(cid)
        for name in ("g7", "g8"):
            with quick.gateway(pg, tds | login, directory, binary=files[name], secure=True) as (_, env):
                report["verified_pages"][name] = quick.verify_million(env)
        for ordinal, step in enumerate(steps, 19):
            trace = Trace(step, observer)
            report["steps"][str(ordinal)] = trace.data
            try:
                trace.measure(files, pg, tds | login, directory)
            finally:
                save(args.out, report)
                trace.data["pg_error_tail"] = pg_errors(cid)
                save(args.out, report)
        require(digests == hashes(files), "binary changed")
        report["completed"] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--g7", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, default=quick.RELEASE/"posql-server")
    parser.add_argument("--out", type=Path, required=True, help="New diagnostic JSON path")
    args = parser.parse_args()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.touch(exist_ok=False)
    report = dict(started_utc=iso(), scored=False, completed=False, verified_pages={}, steps={},
                  baseline=quick.G7, warmup_s=Trace.warm, duration_s=Trace.duration)
    signal.signal(signal.SIGALRM, signal.default_int_handler)
    signal.alarm(300)
    try:
        run(args, report)
    except BaseException as exc:
        report["failure"] = type(exc).__name__
    finally:
        signal.alarm(0)
        save(args.out, report)
    print(json.dumps(dict(completed=report["completed"], scored=False,
                          steps=[k for k,v in report["steps"].items() if v["completed"]])))
    return 0 if report["completed"] else 1


if __name__ == "__main__":
    sys.exit(main())
