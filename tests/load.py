#!/usr/bin/env python3
"""LOAD-01. A local comparison of two client paths, not an isolated proxy benchmark.

Run python3 tests/load.py > results.json for a short sample, or add --full for
the 60 s warmup + 300 s measurement profile. Human-readable output uses stderr.
"""
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager, redirect_stdout
from math import ceil
from pathlib import Path
import argparse
import json
import os
import secrets
import select
import subprocess as sp
import sys
import tempfile
import time

from smoke import ROOT, CLIENT, admin, certs, lab_env, monitor, postgres, running

RELEASE = Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")) / "release"
DOTNET = CLIENT / "bin/Release/net10.0/PoSQL.Smoke.dll"
LIMIT_MS = 10


def build():
    for command in (
        ["cargo", "build", "--release", "--locked", "--bin", "posql-server", "--example", "pg_load"],
        ["dotnet", "restore", "--locked-mode", CLIENT],
        ["dotnet", "build", "-c", "Release", "--no-restore", CLIENT],
    ):
        sp.run(command, check=True, cwd=ROOT, stdout=sys.stderr)


def startup(process):
    if not select.select([process.stdout], [], [], 30)[0]:
        raise TimeoutError("Process did not signal readiness")
    return process.stdout.readline().strip()


@contextmanager
def gateway(pg, credentials, directory, *, binary=None, profile=None, secure=False):
    # Discard per-query stderr logs to avoid perturbing throughput or filling a pipe.
    env = lab_env() | pg | credentials | {
        "POSQL_PORT": "0", "POSQL_MODE": "staging" if secure else "lab", "PGHOST": "127.0.0.1",
        "POSQL_BIND": "127.0.0.1",
    }
    if binary is not None:
        env["POSQL_HEALTH_PORT"] = "0"
    if profile is not None:
        env["POSQL_PROFILE"] = "1"
    with sp.Popen([binary or RELEASE / "posql-server"], text=True, stdout=sp.PIPE,
                  stderr=profile if profile is not None else sp.DEVNULL, env=env) as server:
        try:
            ready = startup(server)
            if not ready.startswith("PoSQL listening on 127.0.0.1:"):
                raise RuntimeError("Gateway did not start")
            client_env = {
                "POSQL_USER": credentials["POSQL_USER"],
                "POSQL_PASSWORD": credentials["POSQL_PASSWORD"],
                "POSQL_PORT": ready.rsplit(":", 1)[1],
                "SSL_CERT_FILE": str(directory / "ca.pem"),
            }
            yield server, client_env
        finally:
            server.terminate()


def sessions(observer):
    return int(observer("SELECT count(*) FROM pg_stat_activity WHERE usename = 'posql_reader';"))


def rss_peak_kib(server):
    # Linux records the actual high-water mark. Each trial has a fresh gateway.
    status = Path(f"/proc/{server.pid}/status").read_text()
    return int(next(line for line in status.splitlines() if line.startswith("VmHWM:")).split()[1])


def gateway_cpu_seconds(server):
    # Linux process fields 14 and 15, with comm (which may include spaces) removed.
    fields = Path(f"/proc/{server.pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def percentiles(stdout, count, kinds=("small", "large")):
    samples = {k: [] for k in kinds}
    workers = dict.fromkeys(kinds, 0)
    for index, line in enumerate(stdout.splitlines()):
        kind, *us = line.split()
        if not us:
            raise ValueError("No measured queries for a worker")
        values = list(map(int, us))
        if kind != kinds[index % len(kinds)] or min(values) < 0:
            raise ValueError("Invalid latency measurements")
        if kind == kinds[0]:
            pairs = len(values)
        if len(values) != pairs:
            raise ValueError("Unpaired samples for a worker")
        if kind == "tail" and any(a + b != c for a, b, c in zip(
                samples["first"][-pairs:], values, samples["large"][-pairs:])):
            raise ValueError("Invalid first row or tail")
        samples[kind].extend(values)
        workers[kind] += 1
    result = {}
    for kind, values in samples.items():
        if workers[kind] != count:
            raise ValueError("Missing worker measurements")
        values.sort()
        # Nearest-rank percentiles across all workers of this trial.
        result[kind] = {
            "n": len(values),
            "p50_ms": values[ceil(len(values) * .50) - 1] / 1000,
            "p95_ms": values[ceil(len(values) * .95) - 1] / 1000,
            "p99_ms": values[ceil(len(values) * .99) - 1] / 1000,
        }
    return result


def measure(observer, command, env, args, count, server=None):
    if sessions(observer):
        raise RuntimeError("Unexpected sessions before starting trial")
    start = time.monotonic()
    with running(command + [str(count), str(args.warmup), str(args.duration)], env) as client:
        if startup(client) != "READY":
            raise RuntimeError("Client did not open connections")
        setup_ms = round(1000 * (time.monotonic() - start), 2)
        peak = sessions(observer)
        if peak != count:
            raise RuntimeError(f"Expected {count} sessions, got {peak}")
        if server:
            initial_cpu = gateway_cpu_seconds(server)
        with ThreadPoolExecutor(max_workers=1) as pool:
            finish = pool.submit(client.communicate, "GO\n", args.warmup + args.duration + 30)
            while not finish.done():
                try:
                    finish.result(timeout=1)
                except TimeoutError:
                    peak = max(peak, sessions(observer))
                    if server:
                        rss_peak_kib(server)  # Also assert the gateway remains live.
            stdout, _ = finish.result()
        if client.returncode:
            raise RuntimeError("Load client failed response verification")
    deadline = time.monotonic() + 5
    while sessions(observer):
        if time.monotonic() >= deadline:
            raise RuntimeError("PostgreSQL sessions not released after trial")
        time.sleep(.1)
    if peak > count:
        raise RuntimeError("Exceeded session budget")
    stats = percentiles(stdout, count)
    n = sum(stat["n"] for stat in stats.values())
    # Clients finish the in-flight pair after the time window. Throughput
    # based on the requested window is an estimate, especially on short runs.
    return dict(stats, setup_ms=setup_ms, peak_sessions=peak, sessions_after=0,
                approx_queries_per_s=round(n / args.duration, 2),
                gateway_cpu_s_with_warmup=round(gateway_cpu_seconds(server) - initial_cpu, 3)
                if server else None,
                gateway_peak_rss_kib=rss_peak_kib(server) if server else None)


def benchmark(args, report):
    build()
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg), monitor(cid) as observer:
        folder = Path(tmp)
        credentials = certs(folder) | dict(POSQL_USER="lab", POSQL_PASSWORD=secrets.token_hex(24))
        admin(cid, """
          INSERT INTO public.customers
          SELECT id, 'customer-' || id, id FROM generate_series(4, 256) AS id;
          ANALYZE public.customers;
        """)
        for count in (1, 5, 10):
            for trial in range(1, args.trials + 1):
                result = dict(clients=count, trial=trial)
                report["trials"].append(result)
                # Alternate the first path to reduce systematic order bias.
                for path in (["direct", "gateway"] if trial % 2 else ["gateway", "direct"]):
                    if path == "direct":
                        stats = measure(observer, [RELEASE / "examples/pg_load"], pg, args, count)
                    else:
                        with gateway(pg, credentials, folder) as (server, login):
                            stats = measure(observer, ["dotnet", DOTNET, "load"], login, args, count, server)
                    result[path] = stats
                    print(f"{count:2} clients trial {trial} {path:7} setup {stats['setup_ms']} ms "
                          f"peak sessions {stats['peak_sessions']} RSS {stats['gateway_peak_rss_kib']} KiB",
                          flush=True)
                    for kind in ("small", "large"):
                        lat = stats[kind]
                        print(f"  {kind} n={lat['n']} p50/p95/p99={lat['p50_ms']}/{lat['p95_ms']}/{lat['p99_ms']} ms")
                overhead = result["gateway"]["small"]["p95_ms"] - result["direct"]["small"]["p95_ms"]
                result["small_p95_delta_ms"] = round(overhead, 3)
                if result["small_p95_delta_ms"] > LIMIT_MS:
                    report["over_limit"] += 1
                print(f"  small p95 delta {overhead:+.3f} ms", flush=True)


def positive(value):
    n = int(value)
    if n < 1:
        raise argparse.ArgumentTypeError("Expected a positive integer")
    return n


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--warmup", type=positive, default=1)
    parser.add_argument("--duration", type=positive, default=4)
    parser.add_argument("--trials", type=positive, default=3)
    parser.add_argument("--full", action="store_true", help="Override with 60s + 300s, 3 trials")
    args = parser.parse_args()
    if args.full:
        args.warmup, args.duration, args.trials = 60, 300, 3
    report = dict(warmup_s=args.warmup, duration_s=args.duration, trials_per_level=args.trials,
                  small_p95_delta_limit_ms=LIMIT_MS, over_limit=0, errors=0, trials=[])
    try:
        with redirect_stdout(sys.stderr):
            benchmark(args, report)
    except Exception as exc:
        report["errors"] += 1  # Abort on the first setup, cleanup or validation error.
        print(f"Aborting trial ({exc})", file=sys.stderr)
    report["passed"] = not (report["errors"] or report["over_limit"])
    print(json.dumps(report, indent=2))
    print("PASS LOAD-01" if report["passed"] else "FAIL LOAD-01", file=sys.stderr)
    sys.exit(0 if report["passed"] else 1)
