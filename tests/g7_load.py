#!/usr/bin/env python3
"""REG-07 same-RPC and LOAD-07 sales measurements on disposable loopback PostgreSQL."""
import argparse
from contextlib import ExitStack, redirect_stdout
import json
import math
from pathlib import Path
import signal
import subprocess as sp
import sys
import tempfile
import time

import g5_load as lab
import g6_load
from g5_load import atomic, environment, exact, hashes, iso, metrics, require, save
from g7_lab import CRITERIA, G6, secure_pg
from g7_pg import fixture
from load import DOTNET, RELEASE, gateway, gateway_cpu_seconds, percentiles, rss_peak_kib, startup
from smoke import ROOT, monitor, postgres, running

ROWS = 2501
DIRECT = RELEASE / "examples/sales_load"
# Seconds warming up and measuring. Only the first three modes are scored.
PROFILES = {"calibrate": (15, 60), "compat": (15, 60), "sales": (15, 60),
            "quick": (1, 2), "probe": (1, 2)}
SCORED = ("calibrate", "compat", "sales")


def schedule(mode):
    """Keep A/A slots distinct, and alternate which path starts each pair."""
    if mode in ("calibrate", "compat", "quick"):
        paths = ("g6_a", "g6_b") if mode == "calibrate" else ("g6", "g7")
        for trial in range(1, 2 if mode == "quick" else 4):
            for path in paths if trial % 2 else paths[::-1]:
                yield dict(workload="customers", rows=256, clients=10, trial=trial, path=path)
    if mode in ("sales", "quick", "probe"):
        paths = ("g7",) if mode == "probe" else ("direct", "g7")
        for size in (256, 1000):
            for count in ((1,) if mode == "probe" else (1, 10)):
                for trial in range(1, 4 if mode == "sales" else 2):
                    for path in paths:
                        yield dict(workload="sales", rows=size, clients=count, trial=trial, path=path)
                    paths = paths[::-1]


class Progress(lab.Progress):
    def __init__(self, folder, mode):
        self.file = folder / "progress.json"
        self.mode = mode
        self.warm, self.duration = PROFILES[mode]
        self.steps = list(schedule(mode))
        self.start = time.monotonic()
        self.done = self.updated = 0


def kinds(step):
    if step["workload"] == "customers":
        return g6_load.kinds(step["rows"])
    pages = math.ceil(ROWS / step["rows"])
    return ["walk", "count", *(f"page{i}" for i in range(pages+1)),
            *(f"first{i}" for i in range(pages))]


def per_walk(step):
    # Every traversal ends with an empty page. K1 adds one request and one output row.
    count = int(step["workload"] == "sales")
    return math.ceil(ROWS / step["rows"]) + 1 + count, ROWS + count


def settled(port, step):
    deadline = time.monotonic() + 2
    requests, rows = per_walk(step)
    while True:
        data = metrics(port)
        require(data["posql_sessions_active"] == data["posql_max_sessions"] == step["clients"],
                "unexpected gateway session count")
        for event in ("queries_failed", "queries_rejected", "sessions_rejected", "login_failures",
                      "cancellations", "cancel_send_failures"):
            require(data[f"posql_{event}_total"] == 0, "unexpected gateway event " + event)
        if step["path"] == "g7":
            require(data["posql_session_commands_total"] == 0, "unexpected session command")
        total = data["posql_queries_started_total"]
        if (total > 0 and total % requests == 0
                and total == data["posql_query_duration_seconds_count"]
                and total*rows == data["posql_rows_total"]*requests):
            return data
        require(time.monotonic() < deadline, "incomplete counters")
        time.sleep(.01)


def tls_sessions(observer, count):
    """Return the exact reader backends so cleanup can check their locks independently."""
    result = observer("""
        SELECT string_agg(a.pid::text, ',' ORDER BY a.pid) FILTER (WHERE s.ssl)
        FROM pg_stat_activity a JOIN pg_stat_ssl s USING (pid)
        WHERE a.usename='posql_reader';
    """)
    pids = tuple(int(n) for n in result.split(",") if n)
    require(len(pids) == count and lab.sessions(observer) == count, "TLS session mismatch")
    return pids


def cleanup(observer, pids, port):
    closed = time.monotonic()
    pid_list = ",".join(map(str, pids))
    while (lab.sessions(observer) or (port and metrics(port)["posql_sessions_active"])
           or int(observer(f"SELECT count(*) FROM pg_locks WHERE pid IN ({pid_list});"))):
        require(time.monotonic() - closed < 5, "session or lock cleanup timed out")
        time.sleep(.05)
    elapsed = time.monotonic() - closed
    require(elapsed <= 5, "late cleanup")
    return elapsed


def diagnostics(log, total, n, requests):
    """One client. K1, J1 and the first J2 replace the single cached SELECT in turn."""
    log.seek(0)
    trace = [dict(item.split("=", 1) for item in line.split() if "=" in item)
             for line in log if "profile=pg " in line]
    require(len(trace) == total, "missing prepare diagnostics")
    trace = trace[-n*requests:]
    hits = [int(row["select_hit"]) for row in trace]
    require(hits == ([0, 0, 0] + [1]*(requests-3))*n, "unexpected SELECT reuse")
    return dict(select_prepares=hits.count(0), select_hits=hits.count(1),
                mean_prepare_us={name: sum(int(r["prepare_us"]) for r in trace[i::requests])/n
                                 for i, name in enumerate(("K1", "J1", "J2_first"))})


def measure(observer, pg, creds, folder, files, step, progress):
    count, size, path = step["clients"], step["rows"], step["path"]
    requests, rows = per_walk(step)
    args = list(map(str, (count, progress.warm, progress.duration, size)))
    require(lab.sessions(observer) == 0, "sessions at start")
    with ExitStack() as stack:
        port = server = log = None
        if path == "direct":
            cmd, env = [files["direct"], *args], pg
        else:
            limited = pg | dict(POSQL_MAX_SESSIONS=str(count))
            if path == "g7":
                limited["POSQL_SQL_PROFILE"] = "sales-v2"
            if progress.mode == "probe":
                log = stack.enter_context(tempfile.TemporaryFile(mode="w+"))
            binary = files["g7" if path == "g7" else "g6"]
            server, env = stack.enter_context(gateway(
                limited, creds, folder, binary=binary, profile=log, secure=True))
            health = server.stdout.readline().strip()
            require(health.startswith("PoSQL health on 127.0.0.1:"), "missing health port")
            port = int(health.rsplit(":", 1)[-1])
            workload = (["pages", "load", "g6"] if step["workload"] == "customers"
                        else ["sales", "load"])
            cmd = ["dotnet", files["client"], *workload, *args]
        start = time.monotonic()
        with running(cmd, env) as client:
            require(startup(client) == "READY", "client setup failed")
            setup = time.monotonic() - start
            pids = tls_sessions(observer, count)
            lab.send(client, "GO")
            require(lab.phase(client, observer, count, progress, "warmup", progress.warm) == "WARMED",
                    "warmup failed")
            if port:
                before = settled(port, step)
                if log:
                    lab.profile_boundary(port, before)
            # Direct costs refer to the standalone client, never to the PostgreSQL daemon.
            process = server or client
            cpu = gateway_cpu_seconds(process)
            lab.send(client, "MEASURE")
            result = lab.phase(client, observer, count, progress, "measure", progress.duration).split()
            cpu = gateway_cpu_seconds(process) - cpu
            rss = rss_peak_kib(process)
            require(len(result) == 2 and result[0] == "FINISHED", "measurement failed")
            elapsed = int(result[1])/1_000_000
            require(elapsed >= progress.duration, "short measurement")
            if port:
                after = settled(port, step)
                if log:
                    lab.profile_boundary(port, after)
            require(tls_sessions(observer, count) == pids, "backend changed")
            progress.update("saving")
            raw, _ = client.communicate("DUMP\n", timeout=30)
            require(client.returncode == 0, "verification failed")
        released = cleanup(observer, pids, port)
        stats = percentiles(raw, count, kinds(step))
        n = stats["walk"]["n"]
        if port:
            for name, expected in (("queries_started", n*requests), ("rows", n*rows)):
                key = f"posql_{name}_total"
                require(after[key] - before[key] == expected, "counter mismatch " + name)
            if log:
                stats.update(diagnostics(log, after["posql_queries_started_total"], n, requests))
        stats.update(step, elapsed_s=elapsed, setup_ms=setup*1000, cleanup_s=released,
                     peak_sessions=count, sessions_after=0, locks_after=0, errors=0, rejections=0,
                     requests=n*requests, verified_rows=n*rows, business_rows=n*ROWS,
                     walks_per_s=n/elapsed, rows_per_s=n*ROWS/elapsed, rss_kib=rss,
                     cpu_s=cpu, cpu_s_per_1k_rows=cpu*1000/(n*ROWS),
                     resource_process="posql-server" if server else "sales_load",
                     p99_diagnostic=n < 1000)
        return stats


def validate_row(mode, step, row):
    require(all(row.get(k) == v for k, v in step.items()), "missing, reordered or duplicate path")
    require(all(math.isfinite(value) for value in row.values() if isinstance(value, float)),
            "nonfinite measurement")
    require(row["peak_sessions"] == step["clients"] and row["sessions_after"] == row["locks_after"] == 0
            and row["errors"] == row["rejections"] == 0 and 0 <= row["cleanup_s"] <= 5,
            "session budget or failed query")
    elapsed = row["elapsed_s"]
    require(PROFILES[mode][1] <= elapsed < math.inf, "invalid duration")
    require(row["setup_ms"] >= 0 and row["rss_kib"] > 0 and row["cpu_s_per_1k_rows"] > 0,
            "invalid resource cost")
    keys = kinds(step)
    require({k for k in row if k in ("walk", "count") or k.startswith(("page", "first"))} == set(keys),
            "missing or extra latency series")
    n = row["walk"]["n"]
    require(type(n) is int and n >= (100 if mode in SCORED else 1), "insufficient samples")
    for key in keys:
        d = row[key]
        require(type(d["n"]) is int and d["n"] == n and
                0 <= d["p50_ms"] <= d["p95_ms"] <= d["p99_ms"] < math.inf and d["p95_ms"] > 0,
                "invalid distribution " + key)
    requests, rows = per_walk(step)
    require(row["requests"] == n*requests and row["verified_rows"] == n*rows and
            row["business_rows"] == n*ROWS, "wrong page counts")
    require(row["p99_diagnostic"] is (n < 1000) and
            math.isclose(row["cpu_s_per_1k_rows"], row["cpu_s"]*1000/(n*ROWS)),
            "invalid diagnostic or CPU accounting")
    require(math.isclose(row["walks_per_s"], n/elapsed)
            and math.isclose(row["rows_per_s"], n*ROWS/elapsed), "wrong throughput")
    if mode == "probe":
        require(row["select_prepares"] == 3*n and row["select_hits"] == (requests-3)*n,
                "wrong prepare counts")


def evaluate(mode, records):
    expected = list(schedule(mode))
    require(len(records) == len(expected), "incomplete schedule")
    groups = {}
    for step, row in zip(expected, records):
        validate_row(mode, step, row)
        groups.setdefault((step["workload"], step["rows"], step["clients"], step["trial"]),
                          {})[step["path"]] = row

    comparisons, violations, stable = [], [], 0
    for (workload, size, clients, trial), paths in groups.items():
        if mode == "probe":
            continue
        if mode == "calibrate":
            base, candidate = paths["g6_a"], paths["g6_b"]
        else:
            base, candidate = paths["direct" if workload == "sales" else "g6"], paths["g7"]
        p95 = exact(candidate["walk"]["p95_ms"])
        reference = exact(base["walk"]["p95_ms"])
        # Compare ratios by cross multiplication to keep exact boundary ties.
        numerator = exact(candidate["walk"]["n"])*exact(base["elapsed_s"])
        denominator = exact(base["walk"]["n"])*exact(candidate["elapsed_s"])
        comparison = dict(workload=workload, rows=size, clients=clients, trial=trial,
                          p95=float(p95/reference), delta_ms=float(p95-reference),
                          rate=float(numerator/denominator))
        comparisons.append(comparison)

        def gate(ok, label):
            if not ok:
                violations.append(f"{label} rows={size} clients={clients} trial={trial}")

        if mode == "calibrate":
            stable += exact(.95)*reference <= p95 <= exact(1.05)*reference
            gate(exact(.90)*reference <= p95 <= exact(1.10)*reference, "G6/G6 p95")
        if mode == "compat":
            gate(p95 <= exact(1.10)*reference, "REG-07 p95")
            gate(numerator >= exact(.90)*denominator, "REG-07 rate")
        if mode == "sales":
            budget = 10 * per_walk(candidate)[0]
            comparison["budget_ms"] = budget
            gate(p95-reference <= budget, "LOAD-07 p95")
            gate(numerator >= exact(.20)*denominator, "LOAD-07 rate")
    if mode == "calibrate" and stable < 2:
        violations.append("fewer than two stable pairs")
    return dict(mode=mode, scored=mode in SCORED, comparisons=comparisons, violations=violations,
                passed=not violations, stable_pairs=stable if mode == "calibrate" else None)


def control(folder, manifest):
    def read(name):
        return json.loads((folder/name).read_text())

    calibration = read("manifest.json")
    require(calibration["mode"] == "calibrate" and calibration["schedule"] == list(schedule("calibrate"))
            and (calibration["warmup_s"], calibration["duration_s"]) == PROFILES["calibrate"],
            "wrong calibration")
    for key in ("revision", "baseline", "criteria", "sha256", "image", "postgres", "pg_settings",
                "cpu", "cpu_count", "cpu_max", "memory_max", "kernel", "rustc", "dotnet_sdk",
                "sqlclient", "tls", "fixture", "mapping", "profile", "max_sessions"):
        require(calibration[key] == manifest[key], "calibration mismatch " + key)
    require(manifest["baseline"] == G6 and manifest["criteria"] == CRITERIA, "unexpected version")
    require(not calibration["dirty"] and not manifest["dirty"] and not manifest["profile"],
            "unlocked calibration")
    records = [json.loads(line) for line in (folder/"trials.jsonl").read_text().splitlines()]
    report = evaluate("calibrate", records)
    progress = read("progress.json")
    require(report["passed"] and report == read("result.json") and progress["phase"] == "passed"
            and progress["completed"] == progress["total"] == 6, "incomplete or unstable calibration")
    return dict(started_utc=calibration["started_utc"], stable_pairs=report["stable_pairs"])


def run(args, progress, records):
    files = dict(g6=args.g6.resolve(), g7=args.candidate.resolve(), direct=DIRECT, client=DOTNET)
    digest = hashes(files)
    require(digest["g6"] != digest["g7"], "identical binaries")
    revision = sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg), monitor(cid) as observer:
        pg, folder, tds, login = secure_pg(cid, pg, Path(tmp))
        fixture(cid, large=True)
        manifest = dict(started_utc=iso(), mode=args.mode, revision=revision, baseline=G6,
                        criteria=CRITERIA, sha256=digest, **environment(cid),
                        warmup_s=progress.warm, duration_s=progress.duration, schedule=progress.steps,
                        tls="TDS TLS and verified PostgreSQL TLS on loopback", fixture="L",
                        mapping=dict(g6="customers-v1", g6_a="customers-v1", g6_b="customers-v1",
                                     g7="sales-v2", direct="independent PostgreSQL"),
                        profile=args.mode == "probe", max_sessions="clients")
        if args.mode in SCORED:
            require(not manifest["dirty"], "scored series requires clean source")
        if args.mode in ("compat", "sales"):
            manifest["control"] = control(args.calibration, manifest)
        save(args.out/"manifest.json", manifest)
        for step in progress.steps:
            progress.update("setup", progress.warm + progress.duration)
            stats = measure(observer, pg, tds | login, folder, files, step, progress)
            records.append(stats)
            atomic(args.out/"trials.jsonl", "".join(
                json.dumps(row, allow_nan=False)+"\n" for row in records))
            progress.done += 1
            print(f"{progress.done}/{len(progress.steps)} {step['path']} n={stats['walk']['n']} "
                  f"p95={stats['walk']['p95_ms']} ms", file=sys.stderr, flush=True)
        require(digest == hashes(files), "binary changed during run")
        if args.mode in SCORED:
            require(sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip() == revision
                    and not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT),
                    "source changed during run")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=PROFILES)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--g6", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, default=RELEASE/"posql-server")
    parser.add_argument("--calibration", type=Path, help="completed G6/G6 series for compat and sales")
    args = parser.parse_args()
    if args.mode in ("compat", "sales") and args.calibration is None:
        parser.error("compat and sales require --calibration")
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    args.out.mkdir(parents=True, exist_ok=False)
    progress = Progress(args.out, args.mode)
    records = []
    progress.update("setup", progress.warm+progress.duration)
    try:
        with redirect_stdout(sys.stderr):
            run(args, progress, records)
        report = evaluate(args.mode, records)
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
