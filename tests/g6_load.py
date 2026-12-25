#!/usr/bin/env python3
"""Paired REG-06 and LOAD-06 on one disposable PostgreSQL. Never pool trials."""
import argparse
from contextlib import redirect_stdout
from decimal import Decimal
import json
import math
from pathlib import Path
import secrets
import signal
import subprocess as sp
import sys
import tempfile
import time

import g5_load as lab
from g5_load import PG, atomic, environment, exact, fixture, hashes, iso, metrics, require, save
from load import (DOTNET, RELEASE, gateway, gateway_cpu_seconds, percentiles, rss_peak_kib,
                  sessions, startup)
from smoke import ROOT, certs, monitor, postgres, running

G5 = "316658d64fc55ce024c7e118ed583d2226f46cd1"
CRITERIA = "14f35f40ef40eead74587e075cf4c401c0c87ccc"
ROWS = 2501
ORDER = (("direct", "g5", "g6"), ("g6", "direct", "g5"), ("g5", "g6", "direct"))
# Warmup, measured seconds, clients, page sizes, repetitions
PROFILES = {
    "calibrate": (15, 60, (10,), (256,), 3),
    "reg": (60, 300, (1, 5, 10), (256,), 3),
    "pages": (15, 60, (1, 10), (256, 1000), 3),
    "quick": (1, 3, (1, 5, 10), (256,), 1),
    "probe": (1, 2, (1,), (256, 1000), 1),
}
LONG = ("reg", "pages")


def schedule(mode):
    _, _, clients, sizes, repeats = PROFILES[mode]
    pair = 0
    for size in sizes:
        for count in clients:
            for trial in range(1, repeats+1):
                routes = ORDER[trial-1] if mode in ("reg", "quick") else (
                    ("g6", "g5") if pair % 2 else ("g5", "g6"))
                pair += 1
                for path in routes:
                    yield dict(rows=size, clients=count, trial=trial, path=path)


class Progress(lab.Progress):
    def __init__(self, folder, mode):
        self.file = folder/"progress.json"
        self.mode = mode
        self.warm, self.duration = PROFILES[mode][:2]
        self.steps = list(schedule(mode))
        self.start = time.monotonic()
        self.done = self.updated = 0


def kinds(size):
    result = ["walk"]
    for i in range(math.ceil(ROWS / size)):
        result.extend((f"page{i}", f"first{i}"))
    return [*result, f"page{math.ceil(ROWS / size)}"]


def page_counters(port, count, pages):
    deadline = time.monotonic() + 2
    while True:
        data = metrics(port)
        require(data["posql_sessions_active"] == data["posql_max_sessions"] == count,
                "unexpected page session budget")
        requests = data["posql_queries_started_total"]
        if (requests > 0 and requests % pages == 0
                and requests == data["posql_query_duration_seconds_count"]
                and requests * ROWS == data["posql_rows_total"] * pages):
            return data
        require(time.monotonic() < deadline, "incomplete page counters")
        time.sleep(.01)


def measure_pages(observer, pg, creds, folder, binaries, step, progress):
    path, size, count = step["path"], step["rows"], step["clients"]
    pages = math.ceil(ROWS / size) + 1
    require(sessions(observer) == 0, "sessions at start")
    limited = pg | dict(POSQL_MAX_SESSIONS=str(count))
    args = list(map(str, (count, progress.warm, progress.duration, size)))
    # Count actual prepares only during a single-client diagnostic, outside scoring.
    with tempfile.TemporaryFile(mode="w+") as log, gateway(
            limited, creds, folder, binary=binaries[path],
            profile=log if progress.mode == "probe" else None) as (server, env):
        health = server.stdout.readline().strip()
        require(health.startswith("PoSQL health on 127.0.0.1:"), "missing health port")
        port = int(health.rsplit(":", 1)[-1])
        start = time.monotonic()
        with running(["dotnet", DOTNET, "pages", "load", path, *args], env) as client:
            require(startup(client) == "READY" and sessions(observer) == count, "page setup failed")
            setup = time.monotonic() - start
            lab.send(client, "GO")
            require(lab.phase(client, observer, count, progress, "warmup", progress.warm) == "WARMED",
                    "warmup failed")
            before = page_counters(port, count, pages)
            if progress.mode == "probe":
                lab.profile_boundary(port, before)
            cpu = gateway_cpu_seconds(server)
            lab.send(client, "MEASURE")
            result = lab.phase(client, observer, count, progress, "measure", progress.duration).split()
            cpu = gateway_cpu_seconds(server) - cpu
            require(len(result) == 2 and result[0] == "FINISHED", "page measurement failed")
            elapsed = int(result[1])/1_000_000
            after = page_counters(port, count, pages)
            if progress.mode == "probe":
                lab.profile_boundary(port, after)
            require(elapsed >= progress.duration and sessions(observer) == count, "short page run")
            progress.update("saving")
            raw, _ = client.communicate("DUMP\n", timeout=30)
            require(client.returncode == 0, "page client failed")
        closed = time.monotonic()
        while sessions(observer) or metrics(port)["posql_sessions_active"]:
            require(time.monotonic()-closed < 5, "page cleanup timeout")
            time.sleep(.05)
        cleanup = time.monotonic()-closed
        stats = percentiles(raw, count, kinds(size))
        n = stats["walk"]["n"]
        for key, expected in (("queries_started", n*pages), ("rows", n*ROWS)):
            name = "posql_" + key + "_total"
            require(after[name] - before[name] == expected, "page counter " + key)
        for key in ("queries_failed", "queries_rejected", "sessions_rejected", "login_failures",
                    "cancellations", "cancel_send_failures"):
            require(after[f"posql_{key}_total"] == 0, "unexpected gateway event " + key)
        stats.update(step, peak_sessions=count, sessions_after=0, setup_ms=1000*setup, cleanup_s=cleanup,
                     elapsed_s=elapsed, requests=n*pages, verified_rows=n*ROWS, walks_per_s=n/elapsed,
                     rows_per_s=n*ROWS/elapsed, rss_kib=rss_peak_kib(server),
                     cpu_s=cpu, cpu_s_per_1k_rows=cpu*1000/(n*ROWS))
        if progress.mode == "probe":
            log.seek(0)
            hits = [int(line.split("select_hit=")[-1]) for line in log if "profile=pg " in line]
            require(len(hits) == after["posql_queries_started_total"], "missing diagnostic samples")
            measured = hits[-n*pages:]
            require(measured == ([0, 0]+[1]*(pages-2))*n, "unexpected prepared statement reuse")
            stats.update(select_prepares=measured.count(0), select_hits=measured.count(1))
        return stats


def evaluate(mode, records):
    expected = list(schedule(mode))
    require(len(records) == len(expected), "incomplete schedule")
    pages = mode in ("pages", "probe")
    groups = {}
    for step, row in zip(expected, records):
        require(all(row[k] == v for k, v in step.items()), "missing, reordered or duplicate path")
        require(row["peak_sessions"] == row["clients"] and row["sessions_after"] == 0
                and 0 <= row["cleanup_s"] <= 5, "session budget")
        require(PROFILES[mode][1] <= row["elapsed_s"] < math.inf, "short measurement")
        keys = kinds(row["rows"]) if pages else (
            ["small", "large"] if row["path"] == "direct" else ["small", "large", "first", "tail"])
        n = row[keys[0]]["n"]
        require(type(n) is int and n >= {"reg": 10000, "pages": 100}.get(mode, 1), "insufficient samples")
        for key in keys:
            lat = row[key]
            require(lat["n"] == n and 0 <= lat["p50_ms"] <= lat["p95_ms"] <= lat["p99_ms"] < math.inf
                    and (key == "tail" or lat["p95_ms"] > 0), "invalid distribution " + key)
        if pages:
            require(row["requests"] == n*(math.ceil(ROWS / row["rows"])+1)
                    and row["verified_rows"] == n*ROWS, "wrong page counts")
        rate = "walks_per_s" if pages else "large_qps"
        require(math.isclose(row[rate], n/row["elapsed_s"]), "wrong throughput")
        groups.setdefault((row["rows"], row["clients"], row["trial"]), {})[row["path"]] = row

    ratios, violations, stable = [], [], 0
    for (size, count, trial), paths in groups.items():
        left, right = paths["g5"], paths["g6"]

        def ratio(key, metric=None):
            a, b = left[key], right[key]
            if metric:
                a, b = a[metric], b[metric]
            require(0 < a < math.inf and 0 < b < math.inf, "invalid " + key)
            return exact(b)/exact(a)

        def gate(ok, label):
            if not ok:
                violations.append(f"{label} rows={size} clients={count} trial={trial}")

        field = "walk" if pages else "large"
        p95 = ratio(field, "p95_ms")
        # Compare counts and measured windows directly, including exact boundary ties.
        rate = ((exact(right[field]["n"]) * exact(left["elapsed_s"])) /
                (exact(left[field]["n"]) * exact(right["elapsed_s"])))
        row = dict(rows=size, clients=count, trial=trial, p95=p95, p99=ratio(field, "p99_ms"),
                   rate=rate, rss=ratio("rss_kib"), cpu=ratio("cpu_s_per_1k_rows"))
        if mode == "calibrate":
            stable += exact(.95) <= p95 <= exact(1.05)
            gate(exact(.90) <= p95 <= exact(1.10), "A/A p95")
        if mode in ("reg", "quick"):
            delta = exact(right["small"]["p95_ms"]) - exact(paths["direct"]["small"]["p95_ms"])
            row.update(first=ratio("first", "p95_ms"), small_delta_ms=delta)
            if mode == "reg":
                gate(p95 <= exact(1.05), "REG-06 p95")
                gate(rate >= exact(.95), "REG-06 rate")
                gate(delta <= 10, "LOAD-01")
                for key in ("first", "p99", "rss", "cpu"):
                    gate(row[key] <= exact(1.10), "REG-06 " + key)
        if mode == "pages":
            gate(p95 <= exact(1.10), "LOAD-06 p95")
            gate(rate >= exact(.90), "LOAD-06 rate")
        ratios.append({k: float(v) if isinstance(v, Decimal) else v for k, v in row.items()})
    if mode == "calibrate" and stable < 2:
        violations.append("fewer than two stable pairs")
    return dict(mode=mode, comparisons=ratios, violations=violations, passed=not violations,
                stable_pairs=stable if mode == "calibrate" else None)


def control(folder, manifest):
    def read(filename):
        return json.loads((folder/filename).read_text())

    calibration = read("manifest.json")
    require(calibration["mode"] == "calibrate" and calibration["schedule"] == list(schedule("calibrate"))
            and (calibration["warmup_s"], calibration["duration_s"]) == PROFILES["calibrate"][:2],
            "wrong calibration")
    for field in ("revision", "baseline", "criteria", "image", "postgres", "pg_settings", "profile",
                  "cpu", "cpu_max", "memory_max", "kernel", "rustc", "dotnet_sdk", "mapping", "tls"):
        require(calibration[field] == manifest[field], "control mismatch " + field)
    require(not calibration["dirty"] and not manifest["dirty"], "dirty source")
    require(calibration["sha256"] == manifest["sha256"] | dict(g6=manifest["sha256"]["g5"]),
            "control binary mismatch")
    rows = [json.loads(line) for line in (folder/"trials.jsonl").read_text().splitlines()]
    report = evaluate("calibrate", rows)
    progress = read("progress.json")
    require(report == read("result.json") and progress["completed"] == progress["total"] == 6
            and report["passed"] and progress["phase"] == "passed", "incomplete or unstable calibration")
    return dict(started_utc=calibration["started_utc"], stable_pairs=report["stable_pairs"])


def run(args, progress, records):
    binaries = dict(g5=args.g5.resolve(), g6=args.candidate.resolve())
    if args.mode == "calibrate":
        binaries["g6"] = binaries["g5"]
    files = dict(binaries, direct=PG, client=DOTNET)
    digest = hashes(files)
    require(args.mode == "calibrate" or digest["g5"] != digest["g6"], "identical binaries")
    revision = sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    paged = args.mode in ("probe", "pages")
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg), monitor(cid) as observer:
        folder = Path(tmp)
        creds = certs(folder) | dict(POSQL_USER="lab", POSQL_PASSWORD=secrets.token_hex(24))
        manifest = dict(
            started_utc=iso(), mode=args.mode, revision=revision, baseline=G5, criteria=CRITERIA,
            sha256=digest, **environment(cid), warmup_s=progress.warm, duration_s=progress.duration,
            schedule=progress.steps, tls="TDS 1.2, PostgreSQL loopback NoTls", mapping="customers-v1",
            max_sessions="clients", profile=args.mode == "probe", fixture_rows=ROWS if paged else 256,
            workload=("G5 literal SQLBatch then RPC, G6 parameter RPC, ascending to empty"
                      if paged else "G5 alternating single and 256 rows"))
        if args.mode in LONG:
            manifest["control"] = control(args.calibration, manifest)
        save(args.out/"manifest.json", manifest)
        fixture(cid, manifest["fixture_rows"])
        measure = measure_pages if paged else lab.measure
        for step in progress.steps:
            progress.update("setup", progress.warm+progress.duration)
            stats = measure(observer, pg, creds, folder, binaries, step, progress)
            records.append(stats)
            atomic(args.out/"trials.jsonl", "".join(
                json.dumps(row, allow_nan=False) + "\n" for row in records))
            progress.done += 1
            dist = stats["walk" if paged else "large"]
            print(f"{progress.done}/{len(progress.steps)} {step['path']} n={dist['n']} "
                  f"p95={dist['p95_ms']} ms", file=sys.stderr, flush=True)
        require(digest == hashes(files), "binary changed during run")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=PROFILES)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--g5", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, default=RELEASE/"posql-server")
    parser.add_argument("--calibration", type=Path, help="completed G5/G5 series for reg and pages")
    args = parser.parse_args()
    if args.mode in LONG and not args.calibration:
        parser.error("long profiles require --calibration")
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
