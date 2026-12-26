#!/usr/bin/env python3
"""Single-session lab diagnostics. Never aggregate these events into BENCH-94 samples."""
import argparse
import json
from pathlib import Path
import sys
import tempfile
import tomllib

import fixture93
import fixture94 as fx
import g91
import g92
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, docker, postgres

sys.path.insert(0, str(ROOT / "tests/performance"))
import lab

BENCH = ROOT / "docs/g9.4/bench.toml"
TEDIOUS = g91.TEDIOUS.with_name("g94.mjs")
GUARDS = g91.TEDIOUS.with_name("diagnose94.mjs")


def explain(cid, pg, code, item):
    sql = (fx.FIXTURES / (code[:3].lower() + ".sql")).read_text()
    kinds = "smallint,int" if code.startswith("R12") else "int"
    args = item["args"]
    require(all(type(x) is int for x in args), "expected integer inputs")
    arglist = ",".join(map(str, args))
    plans = {}
    # Native prepares initially use the default custom plan. Also show a
    # generic plan for the same SQL and values. Neither is the emitted SQL.
    for mode in ("force_custom_plan", "force_generic_plan"):
        raw = docker("exec", "-i", "-u", "postgres", "-e", "PGPASSWORD",
                     "-e", "PGSSLMODE=verify-full", cid, "sh", "-ec",
                     'export PGSSLROOTCERT="$PGDATA/reader94.pem"; '
                     'exec psql -XAtq -v ON_ERROR_STOP=1 -h 127.0.0.1 -U posql_reader -d postgres',
                     PGPASSWORD=pg["PGPASSWORD"], sql=f"""
            BEGIN READ ONLY;
            SET LOCAL search_path=pg_catalog,public;
            SET LOCAL plan_cache_mode={mode};
            SELECT current_user = 'posql_reader' AND ssl FROM pg_stat_ssl WHERE pid=pg_backend_pid();
            PREPARE reference({kinds}) AS {sql};
            EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) EXECUTE reference({arglist});
            COMMIT;
        """)
        tls, encoded = raw.split("\n", 1)
        require(tls == "t", "expected a verified TLS reader")
        report, = json.loads(encoded)
        plan = report["Plan"]
        require(plan["Actual Rows"] == len(item["rows"]) and plan["Actual Loops"] == 1,
                "wrong PG row count " + code)
        require("Shared Hit Blocks" in plan, "missing buffers")
        # Keep node counters, topology and timing without predicate text.
        def counters(node):
            return {k: v for k, v in node.items() if k == "Node Type" or type(v) in (int, float)} | {
                "Plans": [counters(child) for child in node.get("Plans", [])]
            }
        plans[mode] = {"plan": counters(plan), "planning_ms": report["Planning Time"],
                       "execution_ms": report["Execution Time"]}
    return plans


def events(text, profile):
    # The Rust logger emits only numeric fields in each diagnostic family.
    result = []
    for line in text.splitlines():
        pairs = dict(token.split("=", 1) for token in line.split() if "=" in token)
        if (("setup_us" in pairs) if profile == "setup" else (pairs.get("profile") == profile)):
            result.append({key: int(value) for key, value in pairs.items() if key != "profile"})
    return result


def profile(cid, service, folder, fmt, inputs):
    r12 = next(case for case in fixture93.inventory()["cases"] if case["id"] == "R12.02")
    sequence = []
    for code, case in inputs.items():
        sequence.append((code, case, 0))
        if code.startswith("R12"):
            sequence.append((code, r12, 1))
        sequence.append((code, case, 1))
    path = folder / f"client{fmt}.json"
    save(path, {"cases": [case for _, case, _ in sequence]})
    offset = service.log.stat().st_size
    reads = g92.execute(cid, service.client, ["node", TEDIOUS, path, "matrix"])
    count = len(sequence)
    require(len(reads) == count, "incomplete diagnostics")
    # PG and compiler events do not carry a request ID. Require one session,
    # strictly sequential RPCs and exactly one event per successful request.
    def logs():
        return service.log.read_bytes()[offset:].decode()
    g4.eventually(lambda: len(events(logs(), "tds")) >= count, "missing TDS profile")
    content = logs()
    setup, = events(content, "setup")
    pg, compiler, tds = (events(content, name) for name in ("pg", "compiler", "tds"))
    compile_times = {(e["session"], e["request"]): e for e in events(content, "compile")}
    require(len(pg) == len(compiler) == len(tds) == count, "missing or duplicate profile event")
    require({e["session"] for e in tds} == {setup["session"]}, "concurrent sessions in diagnostic")
    order = [e["request"] for e in tds]
    require(order == sorted(set(order)), "ambiguous request order")
    result = []
    for i, (code, case, hit) in enumerate(sequence):
        read = reads[i]
        require(read["id"] == case["id"] and read["metadata"] and
                read["verifiedRows"] == len(case["rows"]) == tds[i]["rows"] == pg[i]["rows"],
                "mismatched TDS and PG read")
        require(pg[i]["select_hit"] == hit, "incorrect statement reuse")
        wire = compile_times[(setup["session"], order[i])]
        result.append(dict(code=code, case=case["id"], pg=pg[i], compiler=compiler[i],
                           compile=wire, tds=tds[i]))
    guard, = g92.execute(cid, service.client, ["node", GUARDS])
    require(guard == dict(unselected=1, selected=50002, closed=True), "wrong CASE outcome")
    require(service.metric("queries_failed_total") == 1, "unexpected execution failure count")
    require(service.metric("queries_rejected_total") == 0, "unexpected compiler rejection")
    require(service.metric("queries_started_total") == count + 2, "missing execution")
    require(service.metric("rows_total") == 1 + sum(len(case["rows"]) for _, case, _ in sequence),
            "wrong row total")
    return dict(setup=setup, requests=result, overflow=guard, sessions_after=0)


def run(binary):
    bench = tomllib.loads(BENCH.read_text())
    cases = bench["cases"]
    scale = bench["orders"]["S"]
    require(len(cases) == 15 and scale == 1000, "unknown benchmark fixture")
    files = dict(binary=binary, runner=Path(__file__), bridge=Path(lab.__file__), bench=BENCH,
                 scale=fx.FIXTURES / "scale94.sql", client=TEDIOUS, guards=GUARDS,
                 catalog3=fixture93.CATALOG, catalog4=fx.CATALOG)
    references = {code: fx.FIXTURES / (code[:3].lower() + ".sql") for code in cases}
    evidence = dict(sha256=hashes(files | references), orders=scale, client="tedious", profile=True,
                    diagnostic_only=True, tls=True, sessions=1, native={}, gateway={})
    with tempfile.TemporaryDirectory() as temp, postgres() as (cid, pg):
        folder = Path(temp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fx.install(cid, orders=scale)
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PG 17.12")
        docker("exec", "-i", "-u", "postgres", cid, "sh", "-ec",
               'umask 077; cat > "$PGDATA/reader94.pem"', sql=Path(pg["POSQL_PG_CA"]).read_text())
        inputs = {3: {}, 4: {}}
        for code, options in cases.items():
            item = dict(n=None, code=code, orders=scale) | options
            case = json.loads(lab.expected(cid, folder, item).read_text())
            case["id"] = options.get("source", code)
            evidence["native"][code] = explain(cid, pg, code, case)
            inputs[options["format"]][code] = case
        g4.connections(cid, 0)
        for fmt, catalog in ((3, fixture93.CATALOG), (4, fx.CATALOG)):
            settings = pg | dict(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog),
                                 POSQL_PROFILE="1")
            with g4.gateway(cert, settings, tds, login, binary=binary) as service:
                evidence["gateway"][fmt] = profile(cid, service, folder, fmt, inputs[fmt])
            g4.connections(cid, 0)
    return evidence


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--binary", type=Path, default=g91.GATEWAY)
    args = parser.parse_args()
    require(not args.out.exists(), "choose a new diagnostics path")
    save(args.out, run(args.binary))
    print("PASS BENCH-94 diagnostics only, 15 native references (custom and generic), 32 RPCs, CASE guards")
