#!/usr/bin/env python3
"""PERF-08. Paired G7/G8 SqlClient measurements on isolated, verified TLS endpoints."""
import argparse
from contextlib import redirect_stdout
from itertools import groupby
import json
import math
from pathlib import Path
import select
import signal
from statistics import median
import subprocess as sp
import sys
import tempfile
import time

import g5_load as lab
from g5_load import exact, hashes, metrics, require, save
import g7_load as sales
import g7_pg
from g8_lab import CRITERIA, G7, verify_million
from load import DOTNET, RELEASE, gateway, gateway_cpu_seconds, percentiles, rss_peak_kib, startup
from smoke import ROOT, monitor, postgres, running

PROFILES = {"quick": (1, 2), "perf": (15, 60)}
WORKLOADS = ("customers", "sales", "million")
PAGES = ("first256", "first1000", "middle256", "middle1000")


def schedule(mode, workloads=WORKLOADS):
    for work in workloads:
        big = work == "million"
        if mode == "perf":
            for trial in range(1, 4):
                routes = ("g7_a", "g7_b")
                for path in routes if trial % 2 else routes[::-1]:
                    yield dict(workload=work, position="middle" if big else "walk",
                               rows=256, clients=10, trial=trial, path=path, calibration=True)
        routes = ("g7", "g8")
        for label in PAGES if big else ("walk256", "walk1000"):
            position = label.rstrip("0123456789")
            for clients in (1, 10):
                for trial in range(1, 4 if mode == "perf" else 2):
                    for path in routes:
                        yield dict(workload=work, position=position, rows=int(label[len(position):]),
                                   clients=clients, trial=trial, path=path, calibration=False)
                    routes = routes[::-1]


class Progress(lab.Progress):
    def __init__(self, folder, mode, workloads):
        self.file = folder/"progress.json"
        self.mode = mode
        self.warm, self.duration = PROFILES[mode]
        self.steps = list(schedule(mode, workloads))
        self.start = time.monotonic()
        self.done = self.updated = 0


def counts(step):
    if step["workload"] == "million":
        return 1, step["rows"], step["rows"]
    return *sales.per_walk(step), sales.ROWS


def kinds(step):
    return ["walk", "page0", "first0"] if step["workload"] == "million" else sales.kinds(step)


def settled(port, step):
    deadline = time.monotonic()+2
    requests, rows, _ = counts(step)
    events = ["queries_failed", "queries_rejected", "sessions_rejected", "login_failures",
              "cancellations", "cancel_send_failures", "session_commands"]
    if step["path"] == "g8":
        events.extend(["preauth_rejected", "peer_limit_rejected", "cooldown_rejected",
                       "prelogin_timeouts", "login_timeouts", "peer_evictions"])
    while True:
        data = metrics(port)
        require(data["posql_sessions_active"] == step["clients"] and data["posql_max_sessions"] == 16,
                "unexpected session count")
        if step["path"] == "g8":
            require(data["posql_preauth_active"] == 0 and data["posql_max_preauth"] == 32,
                    "unexpected admission capacity")
            for counter in ("preauth_reserved_rejected", "login_cooldown_rejected",
                            "log_dropped", "log_errors", "session_io_errors"):
                require(data.get(f"posql_{counter}_total", 0) == 0, "unexpected event " + counter)
        for event in events:
            require(data[f"posql_{event}_total"] == 0, "unexpected event " + event)
        total = data["posql_queries_started_total"]
        if (total > 0 and total % requests == 0
                and total == data["posql_query_duration_seconds_count"]
                and total*rows == data["posql_rows_total"]*requests):
            return data
        require(time.monotonic() < deadline, "incomplete counters")
        time.sleep(.01)


def phase(client, observer, pids, progress, name, seconds, workers):
    # A parallel plan runs under the reader role. Parallel workers are not
    # additional connections. Verify each original TLS client PID instead.
    extra = progress.duration if name == "warmup" else 0
    end = time.monotonic()+seconds
    progress.update(name, seconds+extra)
    while not select.select([client.stdout], [], [], 1)[0]:
        active = observer("""
            SELECT coalesce(string_agg(a.pid::text, ',' ORDER BY a.pid)
                       FILTER (WHERE a.backend_type='client backend'), ''),
                   count(*) FILTER (WHERE a.backend_type='client backend' AND s.ssl),
                   count(*) FILTER (WHERE a.backend_type='parallel worker')
            FROM pg_stat_activity a LEFT JOIN pg_stat_ssl s USING (pid)
            WHERE a.usename='posql_reader';
        """)
        clients, encrypted, parallel = active.split("|")
        observed = tuple(int(pid) for pid in clients.split(",") if pid)
        checks = dict(same_backends=observed == pids, all_tls=int(encrypted) == len(observed),
                      budget=len(observed) == len(pids))
        if not all(checks.values()):
            detail = dict(phase=name, observed_utc=lab.iso(), expected=len(pids), clients=len(observed),
                          encrypted=int(encrypted), workers=int(parallel), **checks)
            if isinstance(progress, Progress):
                save(progress.file.parent/"observer-error.json", detail)
            raise RuntimeError("PG observer mismatch: " + json.dumps(detail))
        workers.append(int(parallel))
        left = end-time.monotonic()
        require(left >= -30, "load client exceeded deadline")
        progress.update(name, left+extra, False)
    return client.stdout.readline().strip()


def measure(observer, pg, creds, folder, files, step, progress):
    count, work = step["clients"], step["workload"]
    requests, rows, business = counts(step)
    binary = files["g8" if step["path"] == "g8" else "g7"]
    command = {"customers": ["pages", "load", "g6"], "sales": ["sales", "load"],
               "million": ["g8", "load"]}[work]
    size = str(step["rows"])
    args = [str(count), str(progress.warm), str(progress.duration),
            step["position"]+size if work == "million" else size]
    require(lab.sessions(observer) == 0, "sessions at start")
    with gateway(pg, creds, folder, binary=binary, secure=True) as (server, env):
        health = server.stdout.readline().strip()
        require(health.startswith("PoSQL health on 127.0.0.1:"), "missing health port")
        port = int(health.rsplit(":", 1)[-1])
        start = time.monotonic()
        with running(["dotnet", files["client"], *command, *args], env) as client:
            require(startup(client) == "READY", "client setup failed")
            setup = time.monotonic()-start
            pids = sales.tls_sessions(observer, count)
            workers = []
            lab.send(client, "GO")
            require(phase(client, observer, pids, progress, "warmup", progress.warm, workers) == "WARMED",
                    "warmup failed")
            before = settled(port, step)
            cpu = gateway_cpu_seconds(server)
            lab.send(client, "MEASURE")
            result = phase(client, observer, pids, progress, "measure", progress.duration, workers).split()
            cpu = gateway_cpu_seconds(server)-cpu
            rss = rss_peak_kib(server)
            require(len(result) == 2 and result[0] == "FINISHED", "measurement failed")
            elapsed = int(result[1])/1_000_000
            require(elapsed >= progress.duration, "short measurement")
            after = settled(port, step)
            require(sales.tls_sessions(observer, count) == pids, "backend changed")
            progress.update("saving")
            raw, _ = client.communicate("DUMP\n", timeout=30)
            require(client.returncode == 0, "client verification failed")
        released = sales.cleanup(observer, pids, port)
        stats = percentiles(raw, count, kinds(step))
        n = stats["walk"]["n"]
        for name, expected in (("queries_started", n*requests), ("rows", n*rows)):
            key = f"posql_{name}_total"
            require(after[key]-before[key] == expected, "counter mismatch " + name)
        stats.update(step, elapsed_s=elapsed, setup_ms=setup*1000, cleanup_s=released,
                     peak_sessions=count, observed_parallel_workers=max(workers, default=0),
                     sessions_after=0, locks_after=0, errors=0, rejections=0,
                     requests=n*requests, verified_rows=n*rows, business_rows=n*business,
                     walks_per_s=n/elapsed, rows_per_s=n*business/elapsed, rss_kib=rss,
                     cpu_s=cpu, cpu_s_per_1k_rows=cpu*1000/(n*business), p99_diagnostic=n < 1000)
        return stats


def validate(mode, step, row):
    require(all(row[key] == value for key, value in step.items()), "wrong path or order")
    require(all(math.isfinite(v) for v in row.values() if isinstance(v, float)), "nonfinite value")
    require(row["peak_sessions"] == step["clients"] and 0 <= row["cleanup_s"] <= 5
            and row["errors"] == row["rejections"] == row["sessions_after"] == row["locks_after"] == 0,
            "session leak or errors")
    require("walk" in row, "missing walk")
    elapsed, n = row["elapsed_s"], row["walk"]["n"]
    require(type(n) is int and n >= (100 if mode == "perf" else 1)
            and PROFILES[mode][1] <= elapsed < math.inf, "insufficient measurement")
    keys = {k for k in row if k in ("walk", "count") or k.startswith(("page", "first"))}
    require(keys == set(kinds(step)), "missing or extra series")
    for key in keys:
        series = row[key]
        require(type(series["n"]) is int and series["n"] == n
                and 0 <= series["p50_ms"] <= series["p95_ms"] <= series["p99_ms"] < math.inf
                and series["p95_ms"] > 0, "invalid percentiles " + key)
    if step["workload"] == "million":
        require(row["page0"] == row["walk"], "expected exactly one RPC")
    queries, rows, business = counts(step)
    require(row["requests"] == queries*n and row["verified_rows"] == rows*n
            and row["business_rows"] == business*n and row["p99_diagnostic"] is (n < 1000),
            "incorrect totals")
    require(row["setup_ms"] >= 0 and row["rss_kib"] > 0 and row["cpu_s"] >= 0
            and math.isclose(row["cpu_s_per_1k_rows"], row["cpu_s"]*1000/(business*n))
            and math.isclose(row["walks_per_s"], n/elapsed)
            and math.isclose(row["rows_per_s"], business*n/elapsed), "bad resource or rate values")


def ratios(first, second):
    pair = {r["path"]: r for r in (first, second)}
    left, right = ("g7_a", "g7_b") if first["calibration"] else ("g7", "g8")
    a, b = pair[left], pair[right]
    return (exact(b["walk"]["p95_ms"])/exact(a["walk"]["p95_ms"]),
            exact(b["walk"]["n"])*exact(a["elapsed_s"])/(exact(a["walk"]["n"])*exact(b["elapsed_s"])))


def calibrated(records):
    require(len(records) == 6, "incomplete G7/G7")
    values = [ratios(*records[i:i+2])[0] for i in range(0, 6, 2)]
    return (all(exact(.90) <= r <= exact(1.10) for r in values)
            and sum(exact(.95) <= r <= exact(1.05) for r in values) >= 2)


def evaluate(mode, records, workloads=WORKLOADS):
    steps = list(schedule(mode, workloads))
    require(len(steps) == len(records), "incomplete schedule")
    for step, row in zip(steps, records):
        validate(mode, step, row)
    pairs, violations, large, medians = [], [], {}, {}
    for i in range(0, len(records), 2):
        step = steps[i]
        ratio, rate = ratios(*records[i:i+2])
        key = f"{step['workload']} {step['position']}{step['rows']} x{step['clients']}"
        pairs.append(dict(case=key, trial=step["trial"], calibration=step["calibration"],
                          p95=float(ratio), rate=float(rate)))
        if mode == "quick" or step["calibration"]:
            continue
        if ratio > exact(1.10) or rate < exact(.90):
            violations.append(f"{key} pair {step['trial']}")
        if step["workload"] == "million":
            large.setdefault(key, []).append(ratio)
    if mode == "perf":
        for work in workloads:
            if not calibrated([r for r in records if r["calibration"] and r["workload"] == work]):
                violations.append(f"{work} G7/G7")
        for key, values in large.items():
            require(len(values) == 3, "missing trial")
            value = median(values)
            medians[key] = float(value)
            if value > exact(.80):
                violations.append(key+" median")
    return dict(passed=not violations, scored=mode == "perf", violations=violations,
                pairs=pairs, median_p95=medians)


def run(args, progress, records):
    files = dict(g7=args.g7.resolve(), g8=args.candidate.resolve(), client=DOTNET)
    digest = hashes(files)
    require(digest["g7"] != digest["g8"], "identical binaries")
    revision = sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    with tempfile.TemporaryDirectory() as tmp, postgres(parallel_lab=True) as (cid, pg), monitor(cid) as observer:
        pg, folder, tds, login = sales.secure_pg(cid, pg, Path(tmp))
        manifest = dict(started_utc=lab.iso(), mode=args.mode, revision=revision, baseline=G7,
                        criteria=CRITERIA, sha256=digest, **lab.environment(cid), profile=False,
                        tool_sha256=hashes({name: ROOT/"tests"/name for name in (
                            "g8_load.py", "g8_lab.py", "g7_pg.py", "g7_load.py", "g5_load.py", "load.py")}),
                        warmup_s=progress.warm, duration_s=progress.duration, schedule=progress.steps,
                        tls="TDS and PostgreSQL verified", shm_mib=512, max_sessions=16, max_preauth=32,
                        per_ip=16, mapping=dict(customers="customers-v1", sales="sales-v2", million="sales-v2"))
        if args.mode == "perf":
            require(not manifest["dirty"] and manifest["postgres"].startswith("17.12 ")
                    and manifest["pg_settings"] == ["128MB", "4MB", "on"], "unlocked lab")
        save(args.out/"manifest.json", manifest)
        for work, steps in groupby(progress.steps, lambda step: step["workload"]):
            settings = pg | dict(POSQL_SQL_PROFILE=manifest["mapping"][work])
            if work == "customers":
                lab.fixture(cid, 2501)
            elif work == "sales":
                g7_pg.fixture(cid, large=True)
            else:
                g7_pg.million_fixture(cid)
                manifest["million_environment"] = g7_pg.plan_environment(cid)
                manifest["verified_pages"] = {}
                for name in ("g7", "g8"):
                    with gateway(settings, tds | login, folder, binary=files[name], secure=True) as (_, env):
                        manifest["verified_pages"][name] = verify_million(env)
                save(args.out/"manifest.json", manifest)
            start = len(records)
            for step in steps:
                progress.update("setup", progress.warm+progress.duration)
                row = measure(observer, settings, tds | login, folder, files, step, progress)
                records.append(row)
                lab.atomic(args.out/"trials.jsonl", "".join(
                    json.dumps(r, allow_nan=False)+"\n" for r in records))
                progress.done += 1
                validate(args.mode, step, row)
                if step["calibration"] and len(records) == start+6:
                    require(calibrated(records[start:]), f"unstable G7/G7 {work}")
        require(digest == hashes(files), "binary changed during measurement")
        if args.mode == "perf":
            require(sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip() == revision
                    and not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT),
                    "source changed during measurement")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=PROFILES)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--g7", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, default=RELEASE/"posql-server")
    parser.add_argument("--workload", choices=WORKLOADS, help="one independent calibration and series")
    args = parser.parse_args()
    workloads = (args.workload,) if args.workload else WORKLOADS
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    args.out.mkdir(parents=True, exist_ok=False)
    progress = Progress(args.out, args.mode, workloads)
    records = []
    progress.update("setup", progress.warm+progress.duration)
    try:
        with redirect_stdout(sys.stderr):
            run(args, progress, records)
        result = evaluate(args.mode, records, workloads)
    except BaseException as exc:
        progress.update("interrupted" if isinstance(exc, KeyboardInterrupt) else "error")
        save(args.out/"result.json", dict(passed=False, error=type(exc).__name__, completed=len(records)))
        raise
    result["workloads"] = workloads
    result["complete_perf"] = args.mode == "perf" and workloads == WORKLOADS
    save(args.out/"result.json", result)
    progress.update("passed" if result["passed"] else "rejected")
    print(json.dumps(result, allow_nan=False))
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
