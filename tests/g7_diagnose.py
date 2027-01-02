#!/usr/bin/env python3
"""Unscored latency diagnostics for G7 latency overruns, on disposable PostgreSQL only."""
import argparse
from collections import Counter, defaultdict
from pathlib import Path
import subprocess as sp
import tempfile
import time

import g5_load
import g6_load
import g7_load
import g7_pg
from g5_lab import summarize
from g5_load import hashes, iso, require, save
from g7_lab import secure_pg
from load import DOTNET, RELEASE, gateway, percentiles, sessions, startup
from smoke import ROOT, monitor, postgres, running

# Keep the original driver, SQL and TLS settings for each workload.
CASES = (("reg", 1, 256), ("pages", 10, 1000), ("sales", 10, 1000),
         ("pages", 1, 256))
WARM, DURATION = 8, 15
CPU = Path("/sys/fs/cgroup/cpu.stat")
CPU_FIELDS = {"usage_usec", "nr_periods", "nr_throttled", "throttled_usec"}
TIMINGS = {
    "compile": {"decode_us", "compile_us"},
    "pg": {"total_us", "begin_us", "lock_us", "catalog_us", "prepare_us", "first_row_us",
           "stream_wait_us", "decode_us", "channel_wait_us", "read_us", "commit_us"},
    "tds": {"first_us", "total_us", "encode_us", "write_us", "row_wait_us"},
}


def cpu():
    if not CPU.is_file():
        return {}
    return {k: int(v) for k, v in map(str.split, CPU.read_text().splitlines()) if k in CPU_FIELDS}


def traces(dump, kinds, events, workers, cardinalities):
    """Per-worker p50/p95 walks, with a direct stage join only on single-session paths."""
    lines = dump.splitlines()
    result = []
    for worker in range(workers):
        samples = {k: list(map(int, line.split()[1:])) for k, line in zip(
            kinds, lines[worker*len(kinds):(worker+1)*len(kinds)], strict=True)}
        order = sorted(range(len(samples["walk"])), key=samples["walk"].__getitem__)
        for rank in (50, 95):
            i = order[(len(order)*rank-1)//100]
            item = dict(worker=worker+1, walk=i+1, percentile=rank,
                        client_us={key: values[i] for key, values in samples.items()})
            if workers == 1:
                n = len(cardinalities)
                item["requests"] = []
                for offset, rows in enumerate(cardinalities):
                    stages = {stage: batch[i*n+offset] for stage, batch in events.items()}
                    require(stages["pg"]["rows"] == stages["tds"]["rows"] == rows,
                            "wrong single-session stage order")
                    item["requests"].append(stages)
            result.append(item)
    return result


def profile(lines, expected, events=None, *, reuse=None):
    """No cross-session pairing. Group independently by stage and cardinality."""
    groups = defaultdict(list)
    for line in lines:
        if "profile=" not in line:
            continue
        fields = dict(word.split("=", 1) for word in line.split())
        stage = fields.pop("profile")
        require(stage in TIMINGS, "unknown stage")
        # Never retain a session identifier, SQL or arbitrary log fields.
        rows = None if stage == "compile" else int(fields["rows"])
        timings = {k: int(v) for k, v in fields.items() if k in TIMINGS[stage]}
        require(timings.keys() == TIMINGS[stage] and min(timings.values()) >= 0, "invalid timing")
        if stage == "pg" and reuse is not None:
            hit = fields.get("select_hit")
            require(hit in ("0", "1"), "missing or invalid statement reuse")
            reuse[rows]["hits" if hit == "1" else "prepares"] += 1
        if events is not None:
            if stage == "tds":
                timings.update(packets=int(fields["packets"]), bytes=int(fields["bytes"]))
            events[stage].append(dict(rows=rows, **timings))
        groups[stage, rows].append(timings)
    for stage in ("pg", "tds", "compile"):
        counts = {n: len(batch) for (name, n), batch in groups.items() if name == stage}
        require(counts == ({None: sum(expected.values())} if stage == "compile" else expected),
                "incomplete stage " + stage)
    return {stage if rows is None else f"{stage}_{rows}": summarize(batch)
            for (stage, rows), batch in groups.items()}


def shape(case, count, size):
    if case == "reg":
        return ["load"], ["small", "large", "first", "tail"], [1, size]
    # Walk all 2,501 keys, including the terminal empty page.
    pages, tail = divmod(g6_load.ROWS, size)
    cardinalities = [size] * pages + ([tail] if tail else []) + [0]
    if case == "pages":
        return ["pages", "load", "g6"], g6_load.kinds(size), cardinalities
    require(case == "sales", "unknown workload")
    return ["sales", "load"], g7_load.kinds(dict(workload=case, clients=count, rows=size)), [
        1, *cardinalities]


def measure(observer, pg, credentials, folder, binary, config, *, perf=False,
            warmup=WARM, duration=DURATION, reuse=None):
    case, count, size = config
    args, kinds, cardinalities = shape(case, count, size)
    command = ["dotnet", DOTNET, *args, *map(str, (count, warmup, duration, size))]
    if case == "reg":
        command.append("names")
    settings = pg | dict(POSQL_MAX_SESSIONS=str(count))
    if case == "sales":
        settings["POSQL_SQL_PROFILE"] = "sales-v2"
    require(sessions(observer) == 0, "sessions before setup")
    with tempfile.TemporaryFile(mode="w+") as log, gateway(
            settings, credentials, folder, binary=binary, profile=log,
            secure=perf or case == "sales") as (server, env):
        health = server.stdout.readline().strip()
        require(health.startswith("PoSQL health on 127.0.0.1:"), "missing health port")
        port = int(health.rsplit(":", 1)[-1])
        started = time.monotonic()
        with running(command, env) as client:
            require(startup(client) == "READY", "client startup")
            setup_ms = (time.monotonic()-started)*1000
            g5_load.send(client, "GO")
            require(startup(client) == "WARMED", "warmup")
            require(sessions(observer) == count, "wrong number of backends")
            # DONE can reach the client just before the final profile line
            # and row counters. Wait for the recording boundary before seeking.
            if case == "reg":
                before = g5_load.settled(port, count, size)
            elif case == "pages":
                before = g6_load.page_counters(port, count, len(cardinalities))
            else:
                before = g7_load.settled(port, dict(path="g7", clients=count,
                                                   workload=case, rows=size))
            g5_load.profile_boundary(port, before)
            offset = log.seek(0, 2)
            start = cpu()
            client_start = g5_load.gateway_cpu_seconds(client)
            gateway_start = g5_load.gateway_cpu_seconds(server)
            g5_load.send(client, "MEASURE")
            finish = startup(client).split()
            gateway_cpu = g5_load.gateway_cpu_seconds(server)-gateway_start
            end = cpu()
            client_cpu = g5_load.gateway_cpu_seconds(client) - client_start
            require(len(finish) == 2 and finish[0] == "FINISHED" and int(finish[1]) >= duration*1_000_000,
                    "incomplete diagnostic window")
            dump, _ = client.communicate("DUMP\n", timeout=30)
            require(client.returncode == 0, "client verification failed")
        deadline = time.monotonic() + 5
        while sessions(observer) or g5_load.metrics(port)["posql_sessions_active"]:
            require(time.monotonic() < deadline, "session leak")
            time.sleep(.05)
        after = g5_load.metrics(port)
        g5_load.profile_boundary(port, after)
        samples = percentiles(dump, count, kinds)
        n = samples["large" if case == "reg" else "walk"]["n"]
        require(n > 0, "empty diagnostic window")
        for key, expected in (("queries_started", len(cardinalities)*n),
                              ("rows", sum(cardinalities)*n), ("queries_failed", 0),
                              ("queries_rejected", 0), ("session_commands", 0)):
            metric = f"posql_{key}_total"
            require(after[metric] - before[metric] == expected, "unexpected " + key)
        log.seek(offset)
        events = defaultdict(list) if perf else None
        timings = profile(log, {k: v*n for k, v in Counter(cardinalities).items()}, events, reuse=reuse)
        examples = traces(dump, kinds, events, count, cardinalities) if perf else []
    delta = {k: end[k]-start[k] for k in start}
    require(all(v >= 0 for v in delta.values()), "cgroup counters reset")
    return dict(case=case, clients=count, rows=size, n=n, elapsed_us=int(finish[1]),
                cgroup=delta, stages=timings, client=samples, sessions_after=0, client_cpu_s=client_cpu,
                gateway_cpu_s=gateway_cpu, setup_ms=setup_ms, traces=examples)


def run(output, baseline, candidate, *, perf=False):
    files = dict(baseline=baseline.resolve(), candidate=candidate.resolve(), client=DOTNET)
    digest = hashes(files)
    require(digest["baseline"] != digest["candidate"], "expected distinct gateways")
    report = dict(scored=False, started_utc=iso(), sha256=digest, warmup_s=WARM,
                  duration_s=DURATION, revision=sp.check_output(
                      ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(), trials=[])
    cases = (("pages", 1, 1000), ("sales", 1, 256), ("sales", 10, 256)) if perf else CASES
    report["verified_pg_tls"] = perf
    with tempfile.TemporaryDirectory() as tmp, postgres(parallel_lab=perf) as (cid, pg), monitor(cid) as observer:
        secure, folder, tds, login = secure_pg(cid, pg, Path(tmp))
        for i, config in enumerate(cases):
            case = config[0]
            if case == "sales":
                g7_pg.fixture(cid, large=True)
            else:
                g5_load.fixture(cid, 256 if case == "reg" else g6_load.ROWS)
            for name in (("candidate", "baseline") if i % 2 else ("baseline", "candidate")):
                trial = measure(observer, secure if perf or case == "sales" else pg,
                                tds | login, folder, files[name], config, perf=perf)
                report["trials"].append(dict(gateway=name, **trial))
                print(f"diagnostic {case} clients={config[1]} rows={config[2]} {name} n={trial['n']}", flush=True)
    require(hashes(files) == digest, "binary changed")
    save(output, report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, required=True, help="previous G7 release")
    parser.add_argument("--candidate", type=Path, default=RELEASE/"posql-server")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--g81", action="store_true", help="three PERF-08 cases with TLS on both hops")
    args = parser.parse_args()
    require(not args.out.exists(), "output exists")
    run(args.out, args.baseline, args.candidate, perf=args.g81)
