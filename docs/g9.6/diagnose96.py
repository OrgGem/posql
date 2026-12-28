#!/usr/bin/env python3
"""Isolated G9.6 diagnostics, one Tedious session per scale and catalog format.

Each statement runs twice in sequence. Timings overlap. Never add them or
use them as BENCH-96 samples. TDS first_us ends at the first server-side row
write and total_us includes finish/DONE. Neither is a client timestamp.
"""
import argparse
import json
from pathlib import Path
import sys
import tempfile
import tomllib

HERE = Path(__file__).resolve().parent
if not (HERE / "bench.toml").is_file():
    # Also support an untracked copy launched from the repository root.
    HERE = Path.cwd() / "docs/g9.6"
ROOT = HERE.parents[1]
sys.path[:0] = [str(HERE), str(ROOT / "tests/clients/orm")]
import check_scales as oracle
import diagnose94 as probe
import fixture95 as fixture
from g96 import digest
from g91 import g4, g7_lab, hashes, require, save
from smoke import admin, postgres

BENCH = HERE / "bench.toml"
SPEC = "4f6171a27aab2fb27f0c376e289f7649434b4d410996f078c04bd5f76f28cf17"
CATALOG = {5: fixture.CATALOG, 6: fixture.CATALOG.with_name("lab-v6.toml")}
CLIENT = probe.TEDIOUS.with_name("g96.mjs")
FIELDS = {
    "setup": "session setup_us tds_tls_us",
    "compile": "session request decode_us compile_us",
    "compiler": "parse_us resolve_us emit_us nodes sources slots",
    "tds": "session request rows packets bytes first_us total_us encode_us write_us row_wait_us",
    "pg": "rows total_us begin_us lock_us catalog_us prepare_us first_row_us stream_wait_us "
          "decode_us channel_wait_us read_us commit_us catalog_hit select_hit",
}


def counters(content, family):
    # ScopeStats includes one nonnumeric field on the single EXISTS shape.
    # Validate its type vector but never copy arbitrary text from the log.
    if family == "compiler":
        types = " slot_types=int4,int4,int4,int4"
        lines = []
        for line in content.splitlines():
            if line.startswith("profile=compiler "):
                require(line.endswith(types) == (" scopes=" in line), "unexpected scope types")
                lines.append(line.removesuffix(types))
        content = "\n".join(lines)
    events = probe.events(content, family)
    for event in events:
        fields = set(FIELDS[family].split())
        if family == "compiler" and "scopes" in event:
            fields.add("scopes")
        require(set(event) == fields and min(event.values()) >= 0, "invalid " + family + " event")
    return events


def summarize(content, sequence, reads):
    # Compiler and PG events have no request ID. Alignment requires a single
    # session and strictly sequential successful RPCs with no gaps or extras.
    setup, = counters(content, "setup")
    session = setup.pop("session")
    require(0 < setup["tds_tls_us"] <= setup["setup_us"], "missing TLS setup")
    decode = counters(content, "compile")
    by_request = {event["request"]: event for event in decode}
    require(len(by_request) == len(decode) and all(e["session"] == session for e in decode),
            "duplicate request or unexpected session")
    pg, compiler, tds = (counters(content, family) for family in ("pg", "compiler", "tds"))
    require(len(tds) == len(sequence) == len(reads) == len(pg) == len(compiler), "incomplete profiles")
    numbers = [e["request"] for e in tds]
    require(numbers == list(range(numbers[0], numbers[0] + len(sequence))) and
            all(e["session"] == session for e in tds), "interleaved TDS requests")
    requests = []
    for i, (code, case) in enumerate(sequence):
        read, backend, plan, wire = reads[i], pg[i], compiler[i], tds[i]
        n = len(case["rows"])
        require(read["id"] == case["id"] and read["metadata"] is True and
                read["verifiedRows"] == n == backend["rows"] == wire["rows"], "row count or metadata " + code)
        require(read["done"] == [["in", n, True], ["proc", None, False, 0]], "unexpected RPC DONE " + code)
        if not code.startswith("R16"):
            require(read["digest"] == digest(case["rows"]), "wrong row order " + code)
            require([v for _, v in read["binds"]] == case["args"], "wrong arguments " + code)
        require(plan["slots"] == len(case["args"]) + int(code == "R41") and
                plan.get("scopes", 0) == (2 if code == "R41" else 0), "wrong PG slots or scopes " + code)
        require(backend["select_hit"] == i % 2 and backend["catalog_hit"] == int(i > 0),
                "wrong statement cache behavior " + code)
        require(backend["first_row_us"] <= backend["total_us"] and wire["first_us"] <= wire["total_us"]
                and wire["packets"] and wire["bytes"], "incomplete delivery " + code)
        dec = by_request[wire["request"]]
        requests.append(dict(code=code, compile={k: dec[k] for k in ("decode_us", "compile_us")},
                             compiler=plan, pg=backend, tds={k: v for k, v in wire.items()
                                                            if k not in ("session", "request")},
                             done_inproc_rows=read["done"][0][1], doneproc_status=read["done"][1][3]))
    return dict(setup=setup, requests=requests, sessions_after=0)


def observe(cid, service, folder, fmt, inputs):
    sequence = [(code, case) for code, case in inputs.items() for _ in range(2)]
    path = folder / f"rpc{fmt}.json"
    save(path, dict(cases=[case for _, case in sequence]))
    service.get("/ready")
    offset = service.log.stat().st_size
    reads = probe.g92.execute(cid, service.client | {"TZ": "UTC"}, ["node", CLIENT, path, "matrix"])

    def logs():
        return service.log.read_bytes()[offset:].decode()

    g4.eventually(lambda: len(probe.events(logs(), "tds")) >= len(sequence), "missing TDS diagnostic")
    result = summarize(logs(), sequence, reads)
    expected = dict(queries_started=len(sequence), queries_failed=0, queries_rejected=0,
                    rows=sum(len(case["rows"]) for _, case in sequence))
    for key, value in expected.items():
        require(service.metric(key + "_total") == value, "wrong metric " + key)
    service.get("/ready")
    return result


def references(cid, folder, schedule, scale, stage, fmt):
    orders = oracle.SCALES[scale]
    args, rows = oracle.arguments(orders), oracle.expected(orders)
    require(schedule["cases"].keys() == args.keys() == rows.keys(), "incomplete fixture")
    inputs = {}
    for code, spec in schedule["cases"].items():
        if spec["format"] != fmt or spec["stage"] > stage:
            continue
        values = spec["args"] if "args" in spec else spec["by_scale"][scale]
        require(values == args[code] and spec["rows"] == len(rows[code]), "wrong workload " + code)
        item = dict(code=code, orders=orders, n=None, args=values, rows=spec["rows"])
        # The bridge compares independent PG SQL with the closed-form answer.
        case = json.loads(probe.lab.expected(cid, folder, item).read_text())
        require(case == dict(id=code[:3], args=values, rows=rows[code]), "wrong reference " + code)
        inputs[code] = case
    return inputs


def run(binary, stage, scales, formats):
    schedule = tomllib.loads(BENCH.read_text())
    require(schedule["orders"] == oracle.SCALES, "unexpected scales")
    files = dict(binary=binary, observer=Path(__file__), probe=Path(probe.__file__),
                 bridge=Path(probe.lab.__file__), oracle=Path(oracle.__file__),
                 fixture=Path(fixture.__file__), scale=oracle.SCALE_SQL, client=CLIENT,
                 worker=probe.TEDIOUS, connection=CLIENT.with_name("connection92.mjs"),
                 bench=BENCH, workload=ROOT / "tests/performance/workloads/g96.toml")
    files.update({f"catalog{fmt}": CATALOG[fmt] for fmt in formats})
    files.update({key: fixture.FIXTURES / (key[:3].lower() + ".sql") for key in schedule["cases"]})
    stamps = hashes(files)
    require(stamps["bench"] == stamps["workload"] == SPEC and stamps["scale"] == oracle.SCALE_HASH,
            "changed BENCH-96 inputs")
    result = dict(sha256=stamps, diagnostic_only=True, profile=True, client="tedious", tls=True,
                  stage=stage, sessions_per_format=1, scales={})
    for scale in scales:
        orders = oracle.SCALES[scale]
        gateway = {}
        with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
            folder = Path(tmp)
            pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
            require(admin(cid, "SHOW server_version_num") == "170012", "expected PG 17.12")
            fixture.install(cid, orders=orders)
            for fmt in formats:
                inputs = references(cid, folder, schedule, scale, stage, fmt)
                settings = pg | dict(POSQL_SQL_PROFILE="catalog-v1", POSQL_PROFILE="1",
                                     POSQL_CATALOG_FILE=str(CATALOG[fmt]))
                g4.connections(cid, 0)
                with g4.gateway(cert, settings, tds, login, binary=binary) as service:
                    gateway[fmt] = observe(cid, service, folder, fmt, inputs)
                g4.connections(cid, 0)
                print("PASS diagnostic only", scale, "v" + str(fmt), 2 * len(inputs), "RPCs", flush=True)
        result["scales"][scale] = dict(orders=orders, gateway=gateway)
    require(stamps == hashes(files), "diagnostic inputs changed")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--stage", type=int, choices=range(7), default=6, help="restrict to available operations")
    parser.add_argument("--scale", choices=oracle.SCALES, help="default: all three scales")
    parser.add_argument("--format", type=int, choices=CATALOG, help="default: both catalog formats")
    args = parser.parse_args()
    require(not args.out.exists(), "choose a fresh diagnostic path")
    save(args.out, run(args.binary.resolve(), args.stage, [args.scale] if args.scale else oracle.SCALES,
                       [args.format] if args.format else CATALOG))
