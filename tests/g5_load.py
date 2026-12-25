#!/usr/bin/env python3
"""G5 lab. Compare pinned release gateways on a single disposable PostgreSQL."""
import argparse
from contextlib import ExitStack, redirect_stdout
from datetime import datetime, timezone
from decimal import Decimal
import hashlib
from http.client import HTTPConnection
import json
import os
from pathlib import Path
import platform
import secrets
import select
import signal
import subprocess as sp
import sys
import tempfile
import time

from load import (DOTNET, RELEASE, gateway, gateway_cpu_seconds, percentiles,
                  rss_peak_kib, sessions, startup)
from smoke import ROOT, admin, certs, docker, monitor, postgres, running

G4 = "753cbb18b086a13251af773b3f97837cd030e13e"
CRITERIA = "af49a02eeac48136142840b63aea912c981af86d"
PG = RELEASE / "examples/pg_load"
ORDER = (("direct", "g4", "g5"), ("g5", "direct", "g4"), ("g4", "g5", "direct"))
# warmup, measurement, clients, sizes, repetitions
PROFILES = {
    "calibrate": (15, 60, (10,), (256,), 3),
    "diagnose": (5, 15, (1, 10), (1, 16, 256, 1000), 3),
    "full": (60, 300, (1, 5, 10), (256,), 3),
    "quick": (1, 4, (1, 5, 10), (256,), 3),
    "probe": (1, 2, (1,), (0, 1, 16, 256, 1000), 1),
    "variant": (5, 15, (10,), (256,), 3),
}


def schedule(mode):
    _, _, counts, sizes, repeat = PROFILES[mode]
    for size in sizes:
        for count in counts:
            for trial in range(1, repeat + 1):
                paths = ORDER[trial - 1] if mode in ("full", "quick", "probe") else (
                    ("g4", "g5") if trial % 2 else ("g5", "g4"))
                for path in paths:
                    yield dict(rows=size, clients=count, trial=trial, path=path)


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def iso(when=None):
    return datetime.fromtimestamp(when or time.time(), timezone.utc).isoformat(timespec="seconds")


def save(path, data):
    atomic(path, json.dumps(data, ensure_ascii=False, indent=2, allow_nan=False) + "\n")


def atomic(path, data):
    tmp = path.with_suffix(".tmp")
    tmp.write_text(data)
    tmp.replace(path)


class Progress:
    def __init__(self, directory, mode):
        self.file = directory / "progress.json"
        self.mode = mode
        self.warm, self.duration = PROFILES[mode][:2]
        self.steps = list(schedule(mode))
        self.start = time.monotonic()
        self.done = 0
        self.updated = 0

    def update(self, phase, remaining=0, force=True):
        now = time.monotonic()
        if not force and now - self.updated < 29:
            return
        self.updated = now
        count = len(self.steps)
        current = self.steps[self.done] if self.done < count else {}
        left = max(0, count - self.done - 1) * (self.warm + self.duration + 1) + max(0, remaining)
        doc = dict(mode=self.mode, updated_utc=iso(), completed=self.done, total=count,
                   phase=phase, current=current, elapsed_s=round(now-self.start, 1),
                   remaining_step_s=round(max(0, remaining), 1),
                   estimated_end_utc=iso(time.time()+left) if phase in
                   ("setup", "warmup", "measure", "saving") else None)
        save(self.file, doc)
        print(f"{doc['updated_utc']} {self.mode} {self.done}/{count} complete {phase} "
              f"{current} ETA {doc['estimated_end_utc']}", file=sys.stderr, flush=True)


def metrics(port):
    con = HTTPConnection("127.0.0.1", port, timeout=3)
    try:
        con.request("GET", "/metrics")
        response = con.getresponse()
        require(response.status == 200, "metrics unavailable")
        return {k: int(v) for k, v in (line.split() for line in response.read().decode().splitlines()
                if line.startswith("posql_") and "{" not in line) if v.isdigit()}
    finally:
        con.close()


def profile_boundary(port, snapshot):
    """Wait only outside a profile window, while clients are paused.

    Older synchronous baselines have no writer counters. Their profile
    contents are still checked by the caller, just as for the new server.
    """
    if "posql_log_attempted_total" not in snapshot:
        return
    minimum = snapshot["posql_queries_started_total"] * 3
    deadline = time.monotonic() + 3
    while True:
        data = metrics(port)
        lost = data["posql_log_dropped_total"] + data["posql_log_errors_total"]
        require(lost == 0, f"incomplete diagnostic log: {lost} events lost")
        attempted = data["posql_log_attempted_total"]
        written = data["posql_log_written_total"]
        if attempted == written and written >= minimum and not data["posql_log_queue_depth"]:
            return
        require(time.monotonic() < deadline, f"diagnostic writer lag: {written}/{attempted}")
        time.sleep(.01)


def settled(port, count, size):
    # DONE can reach the client just before Rust records completion and rows.
    deadline = time.monotonic() + 2
    while True:
        snapshot = metrics(port)
        require(snapshot["posql_sessions_active"] == snapshot["posql_max_sessions"] == count,
                "gateway session count changed")
        queries = snapshot["posql_queries_started_total"]
        if (queries > 0 and queries % 2 == 0
                and queries == snapshot["posql_query_duration_seconds_count"]
                and queries * (size + 1) == 2 * snapshot["posql_rows_total"]):
            return snapshot
        require(time.monotonic() < deadline, "incomplete gateway counters")
        time.sleep(.01)


def phase(client, observer, count, progress, name, seconds):
    extra = progress.duration if name == "warmup" else 0
    end = time.monotonic() + seconds
    progress.update(name, seconds+extra)
    while not select.select([client.stdout], [], [], 1)[0]:
        require(sessions(observer) == count, "PG session budget or disconnect")
        left = end - time.monotonic()
        require(left >= -30, "load client exceeded deadline")
        progress.update(name, left+extra, False)
    return client.stdout.readline().strip()


def send(client, word):
    client.stdin.write(word + "\n")
    client.stdin.flush()


def measure(observer, pg, creds, folder, binaries, step, progress):
    path, size, count = step["path"], step["rows"], step["clients"]
    require(sessions(observer) == 0, "unexpected PG sessions at start")
    args = list(map(str, (count, progress.warm, progress.duration, size)))
    server = None
    with ExitStack() as stack:
        if path == "direct":
            cmd, env = [PG, *args], pg
        else:
            limited = pg | dict(POSQL_MAX_SESSIONS=str(count))
            server, env = stack.enter_context(gateway(limited, creds, folder, binary=binaries[path]))
            health = server.stdout.readline().strip()
            require(health.startswith("PoSQL health on 127.0.0.1:"), "missing health port")
            port = int(health.rsplit(":", 1)[-1])
            cmd = ["dotnet", DOTNET, "load", *args, "names"]
        start = time.monotonic()
        with running(cmd, env) as client:
            require(startup(client) == "READY", "failed to open load clients")
            setup = round((time.monotonic()-start)*1000, 3)
            require(sessions(observer) == count, "wrong initial PG session count")
            send(client, "GO")
            require(phase(client, observer, count, progress, "warmup", progress.warm)
                    == "WARMED", "warmup failed")
            if server:
                before = settled(port, count, size)
                cpu = gateway_cpu_seconds(server)
            send(client, "MEASURE")
            result = phase(client, observer, count, progress, "measure", progress.duration).split()
            if server:
                cpu = gateway_cpu_seconds(server) - cpu
                after = settled(port, count, size)
            require(len(result) == 2 and result[0] == "FINISHED", "load verification failed")
            elapsed = int(result[1]) / 1_000_000
            require(elapsed >= progress.duration, "incomplete window")
            require(sessions(observer) == count, "wrong final PG session count")
            progress.update("saving")
            raw, _ = client.communicate("DUMP\n", timeout=30)
            require(client.returncode == 0, "client reporting failed")
        closed = time.monotonic()
        while sessions(observer) or (server and metrics(port)["posql_sessions_active"]):
            require(time.monotonic() - closed < 5, "session cleanup timeout")
            time.sleep(.05)
        cleanup = time.monotonic() - closed
        require(cleanup <= 5, "exceeded cleanup deadline")
        kinds = ("small", "large", "first", "tail") if server and size else ("small", "large")
        stats = percentiles(raw, count, kinds)
        n = stats["large"]["n"]
        require(all(stats[k]["n"] == n for k in kinds), "unpaired samples")
        stats.update(step, setup_ms=setup, elapsed_s=elapsed, cleanup_s=cleanup,
                     peak_sessions=count, sessions_after=0,
                     large_qps=n/elapsed, rows_per_s=n*size/elapsed,
                     approx_queries_per_s=round(n*2/progress.duration, 2))
        if server:
            for key, expected in (("queries_started", 2*n), ("rows", (1+size)*n)):
                name = f"posql_{key}_total"
                require(after[name]-before[name] == expected, "unmatched counter " + key)
            for key in ("queries_failed", "queries_rejected", "sessions_rejected", "login_failures",
                        "cancellations", "cancel_send_failures"):
                require(after[f"posql_{key}_total"] == 0, "unexpected gateway event " + key)
            stats.update(cpu_s=round(cpu, 4), cpu_s_per_1k_rows=cpu*1000/((1+size)*n),
                         rss_kib=rss_peak_kib(server))
        return stats


def fixture(cid, size, unicode=False):
    name = "repeat('😀',25)" if unicode else "'customer-' || i"
    admin(cid, f"""
        TRUNCATE public.customers;
        INSERT INTO public.customers SELECT i,
          CASE i WHEN 1 THEN NULL WHEN 2 THEN 'Huế' WHEN 3 THEN 'Đà Nẵng' ELSE {name} END,
          CASE i WHEN 1 THEN NULL WHEN 2 THEN 2 WHEN 3 THEN 1 ELSE i END
          FROM generate_series(1,{size}) i;
        ANALYZE public.customers;
    """)


def hashes(files):
    return {name: hashlib.sha256(Path(path).read_bytes()).hexdigest() for name, path in files.items()}


def environment(cid):
    def version(*cmd):
        return sp.check_output(cmd, text=True, cwd=ROOT).strip()

    def resource(name):
        path = Path("/sys/fs/cgroup") / name
        return path.read_text().strip() if path.is_file() else None

    cpu = next((line.split(":", 1)[1].strip() for line in Path("/proc/cpuinfo").read_text()
                .splitlines() if line.startswith("model name")), None)
    return dict(os=platform.freedesktop_os_release()["PRETTY_NAME"], kernel=platform.release(),
                cpu=cpu, cpu_count=os.cpu_count(), cpu_max=resource("cpu.max"),
                cpu_affinity=sorted(os.sched_getaffinity(0)),
                pg_same_affinity=os.environ.get("POSQL_LAB_PIN_PG") == "1",
                memory_max=resource("memory.max"), rustc=version("rustc", "--version"),
                dotnet_sdk=version("dotnet", "--version"), sqlclient="6.1.8",
                postgres=admin(cid, "SHOW server_version;"),
                pg_settings=admin(cid, "SHOW shared_buffers; SHOW work_mem; SHOW jit;").splitlines(),
                image=docker("inspect", "-f", "{{.Image}}", cid),
                dirty=bool(version("git", "status", "--porcelain")))


def run(args, progress, records):
    binaries = {"g4": args.g4.resolve(), "g5": args.candidate.resolve()}
    if args.mode == "calibrate":
        binaries["g5"] = binaries["g4"]
    files = dict(binaries, direct=PG, client=DOTNET)
    digest = hashes(files)
    revision = sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    require(args.mode != "full" or digest["g4"] != digest["g5"], "identical binaries")
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg), monitor(cid) as observer:
        folder = Path(tmp)
        creds = certs(folder) | dict(POSQL_USER="lab", POSQL_PASSWORD=secrets.token_hex(24))
        manifest = dict(
            started_utc=iso(), mode=args.mode, revision=revision, baseline=G4,
            criteria=CRITERIA, sha256=digest, **environment(cid),
            warmup_s=progress.warm, duration_s=progress.duration, schedule=progress.steps,
            tls="TDS 1.2, PostgreSQL loopback NoTls", mapping="customers-v1",
            max_sessions="clients", profile=False)
        if args.mode == "full":
            manifest["control"] = control(args.calibration, manifest)
        save(args.out/"manifest.json", manifest)
        size = None
        for step in progress.steps:
            progress.update("setup", progress.warm+progress.duration)
            if size != step["rows"]:
                size = step["rows"]
                fixture(cid, size)
            stats = measure(observer, pg, creds, folder, binaries, step, progress)
            records.append(stats)
            atomic(args.out/"trials.jsonl", "".join(
                json.dumps(row, allow_nan=False) + "\n" for row in records))
            progress.done += 1
            print(f"{stats['path']} {stats['clients']} clients n={stats['large']['n']} "
                  f"p95={stats['large']['p95_ms']:.3f} ms", file=sys.stderr, flush=True)
        require(digest == hashes(files), "binary changed during run")
        return manifest


def control(folder, current):
    """Require a completed, comparable A/A series. Retain failures for reporting."""
    original = json.loads((folder/"manifest.json").read_text())
    require(original["mode"] == "calibrate" and
            original["schedule"] == list(schedule("calibrate")) and
            (original["warmup_s"], original["duration_s"]) == PROFILES["calibrate"][:2],
            "incorrect control schedule")
    require(not original["dirty"] and not current["dirty"], "use clean checkouts")
    for key in ("criteria", "revision", "baseline", "image", "kernel", "cpu", "cpu_max",
                "memory_max", "postgres", "pg_settings", "tls", "mapping", "max_sessions", "profile"):
        require(original[key] == current[key], "control mismatch " + key)
    require(original["sha256"] == current["sha256"] | {"g5": current["sha256"]["g4"]},
            "unexpected control binaries")
    trials = [json.loads(line) for line in (folder/"trials.jsonl").read_text().splitlines()]
    report = evaluate("calibrate", trials)
    phase = json.loads((folder/"progress.json").read_text())
    require(phase["completed"] == phase["total"] == 6 and
            phase["phase"] == ("passed" if report["passed"] else "rejected")
            and (report | {"scope": "calibrate"}) == json.loads((folder/"result.json").read_text()),
            "incomplete control")
    return dict(started_utc=original["started_utc"], passed=report["passed"],
                qualifying_pairs=report["qualifying_pairs"])


def exact(value):
    return Decimal(str(value))


def evaluate(mode, records):
    """Evaluate raw measurements before display rounding. No pooled percentiles."""
    import math

    expected = list(schedule(mode))
    require(len(records) == len(expected), "incomplete profile")
    pairs = {}
    for step, row in zip(expected, records):
        require(all(row[k] == v for k, v in step.items()), "missing, reordered or duplicate trial")
        require(row["sessions_after"] == 0 and row["peak_sessions"] == row["clients"],
                "invalid session budget")
        require(PROFILES[mode][1] <= row["elapsed_s"] < math.inf, "short measurement")
        require(0 <= row["cleanup_s"] <= 5, "invalid cleanup")
        n = row["large"]["n"]
        require(isinstance(n, int) and n >= (10000 if mode == "full" else 1), "insufficient samples")
        for key in ["large", "small"] + (["first", "tail"] if row["path"] != "direct"
                                         and row["rows"] else []):
            lat = row[key]
            require(lat["n"] == n and 0 <= lat["p50_ms"] <= lat["p95_ms"] <= lat["p99_ms"]
                    < math.inf and (key == "tail" or lat["p95_ms"] > 0), "invalid latency")
        pairs.setdefault((row["rows"], row["clients"], row["trial"]), {})[row["path"]] = row

    violations, ratios = [], []
    wins = 0
    for (size, count, trial), data in pairs.items():
        base, new = data["g4"], data["g5"]

        def ratio(metric, key=None):
            a, b = base[metric], new[metric]
            if key:
                a, b = a[key], b[key]
            require(a > 0 and b > 0 and math.isfinite(a) and math.isfinite(b), "invalid " + metric)
            return exact(b) / exact(a)

        large = ratio("large", "p95_ms")
        result = dict(rows=size, clients=count, trial=trial, p95=large,
                      p99=ratio("large", "p99_ms"), rate=ratio("large_qps"),
                      rss=ratio("rss_kib"))
        if size:
            result["first"] = ratio("first", "p95_ms")
        if "direct" in data:
            result["small_delta_ms"] = (exact(new["small"]["p95_ms"])
                                       - exact(data["direct"]["small"]["p95_ms"]))
        if mode == "calibrate":
            wins += exact(.95) <= large <= exact(1.05)
            if not exact(.90) <= large <= exact(1.10):
                violations.append(f"BASE-05 trial={trial}")
        elif mode == "full":
            result["cpu"] = ratio("cpu_s_per_1k_rows")
            wins += count == 10 and large <= exact(.8)
            for code, passed in (("PERF-05", large <= exact(1.05)),
                                 ("TAIL-05", result["p99"] <= exact(1.1) and result["first"] <= exact(1.1)),
                                 ("LOAD-01", result["small_delta_ms"] <= 10),
                                 ("COST-05", result["rate"] >= exact(.95) and result["rss"] <= exact(1.1)
                                  and result["cpu"] <= exact(1.1))):
                if not passed:
                    violations.append(f"{code} clients={count} trial={trial}")
        ratios.append({k: float(v) if isinstance(v, Decimal) else v for k, v in result.items()})
    if mode in ("calibrate", "full") and wins < 2:
        violations.append("insufficient qualifying pairs")
    return dict(mode=mode, comparisons=ratios, violations=violations,
                passed=not violations, qualifying_pairs=wins if mode in ("calibrate", "full") else None)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=PROFILES)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--g4", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, default=RELEASE / "posql-server")
    parser.add_argument("--calibration", type=Path, help="A/A report directory, required for full")
    args = parser.parse_args()
    if args.mode == "full" and not args.calibration:
        parser.error("full requires --calibration")
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    args.out.mkdir(parents=True, exist_ok=False)
    progress = Progress(args.out, args.mode)
    records = []
    progress.update("setup", progress.warm+progress.duration)
    try:
        with redirect_stdout(sys.stderr):
            manifest = run(args, progress, records)
        report = evaluate(args.mode, records)
        if args.mode == "full" and not manifest["control"]["passed"]:
            report["violations"].append("BASE-05 unstable control")
            report["passed"] = False
        report["scope"] = "load only" if args.mode == "full" else args.mode
    except BaseException as exc:
        progress.update("interrupted" if isinstance(exc, KeyboardInterrupt) else "error")
        save(args.out/"result.json", dict(passed=False, error=type(exc).__name__, completed=len(records)))
        raise
    save(args.out/"result.json", report)
    progress.update("passed" if report["passed"] else "rejected")
    print(json.dumps(report, allow_nan=False))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
