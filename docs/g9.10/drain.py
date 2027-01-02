#!/usr/bin/env python3
"""ROLLBACK-910. Run from the candidate checkout, with both Release binaries already built."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import runpy
import subprocess as sp
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/clients/orm"))
import fixture95
import g910
import reload
from g91 import CLIENT, g4, g7_lab, hashes, require, save
from smoke import admin, postgres

SPEC = ROOT / "docs/g9.10"
PINNED = runpy.run_path(str(SPEC / "lab.py"))["GATEWAY"]
SOURCES = dict(
    check=Path(__file__), runner=Path(g910.__file__), worker=Path(g910.g98.__file__),
    session=Path(reload.__file__), drain_client=reload.JS, fixture=Path(fixture95.__file__),
    tedious=g910.TEDIOUS, dotnet_lock=g910.g91.FILES["dotnet_lock"], node_lock=g910.g91.FILES["node_lock"],
    v10=g910.CATALOG, v9=g910.g99.CATALOG, cases=SPEC/"cases.json", sql=SPEC/"tsql.json",
    flows=SPEC/"flows.json", commands=SPEC/"commands.jsonl", baseline=SPEC/"compiler-v9.jsonl",
)


def digest(value):
    return sha256(json.dumps(value, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def snapshot(cid):
    # Include the cluster, postmaster, database and relation identities, not only row counts.
    identity = admin(cid, """
        SELECT system_identifier, pg_postmaster_start_time(), current_database(),
               (SELECT oid FROM pg_database WHERE datname=current_database())
        FROM pg_control_system();
        SELECT oid, relname FROM pg_class WHERE relnamespace='public'::regnamespace
        AND relkind='r' ORDER BY relname;
    """)
    names = ("customers", "regions", "products", "orders", "order_lines", "payments", "shipments")
    statements = [f"SELECT jsonb_agg(t ORDER BY to_jsonb(t)) FROM public.{name} t;" for name in names]
    data = admin(cid, "\n".join(statements))
    require(len(data.splitlines()) == len(names), "missing fixture table")
    return dict(cluster=digest(identity), data=digest(data))


def summary(items):
    # The digest covers names, parameter values, metadata, all cells and the precise error number.
    return dict(sha256=digest(items), accepted=[x["id"] for x in items if "rows" in x],
                rejected=[x["id"] for x in items if "error" in x], rows=sum(len(x.get("rows", [])) for x in items))


def expected(version):
    v9 = {c["id"]: c["v9"]["compiled"] for c in
          map(json.loads, (SPEC/"compiler-v9.jsonl").read_text().splitlines())}
    cases = g910.inventory() | {c["id"]: c for c in json.loads((SPEC/"tsql.json").read_text())}

    def events(commands):
        for key, cmd in commands.items():
            if version == 10 or v9[key]:
                schema = g910.schema(key if key.startswith("T") else key[:3])
                yield dict(id=key, command=cmd, metadata=schema, rows=cases[key]["rows"])
            else:
                yield dict(id=key, command=cmd, error=50001)

    return dict(matrix={m: summary(list(events(g910.commands(m)))) for m in g910.MODES},
                sql={m: summary(list(events(g910.controls()))) for m in g910.DRIVERS},
                counters=[116, 0, 432] if version == 10 else [37, 79, 175])


def expected_f10(mode):
    # Order 106 now belongs to customer 5, so R75 must exclude [3,5] from ordinal 1.
    # Changing 101 as well makes the last projection differ from the original matrix.
    steps = [
        ("R77.02", [1, 2], [[104, 3], [106, 5]]),
        ("R75.02", [3, 5], [[1, None], [2, 10], [4, 10], [6, 20], [7, None], [8, 10], [9, None]]),
        ("R80.03", [1, 2, 4, 6, 7, 8, 9], [[101, 1, 2], [101, 2, 2], [102, 1, 2],
                                         [103, 1, 2], [103, 2, 2], [105, 1, 1]]),
    ]
    result = []
    commands = g910.commands(mode)
    for key, values, rows in steps:
        if mode == "linq":
            binds = [g910.bind("ids1", 3), g910.bind("ids2", 5)] if key == "R75.02" else [g910.bind("ids", values)]
            command = dict(sql=commands[key]["sql"], binds=binds)
        else:
            command = g910.independent(key, values)
        result.append(dict(id=key, command=command, metadata=g910.schema(key[:3]), rows=rows))
    return result


def change_f10(cid, service, folder, report):
    flow = next(f for f in json.loads((SPEC/"flows.json").read_text()) if f["id"] == "F10")
    # Only the disposable fixture admin writes, and only before the paired replay.
    admin(cid, "UPDATE public.orders SET customer_id=CASE order_id WHEN 101 THEN 2 ELSE 5 END WHERE order_id IN (101,106);")
    try:
        report["changed"] = snapshot(cid)
        report["f10"] = {}
        for mode in g910.MODES:
            items = g910.run_client(cid, service.client, mode, folder, flow=flow, service=service)
            require(g910.same(items, expected_f10(mode)), f"F10 did not follow changed data for {mode}")
            report["f10"][mode] = summary(items)
    finally:
        admin(cid, "UPDATE public.orders SET customer_id=CASE order_id WHEN 101 THEN 1 ELSE 4 END WHERE order_id IN (101,106);")
    report["restored"] = snapshot(cid)
    require(report["restored"] == report["initial"], "unrestored F10 data")


def replay(cid, service, folder, version):
    def counters():
        return [int(service.metric(k+"_total")) for k in ("queries_started", "queries_rejected", "rows")]

    before = counters()
    matrix = {m: g910.run_client(cid, service.client, m, folder, service=service) for m in g910.MODES}
    sql = {m: g910.run_sql(cid, service.client, m, folder, service) for m in g910.DRIVERS}
    stage = 6 if version == 10 else 0
    g910.verify_reads(matrix, stage)
    g910.verify_sql(sql, stage)
    service.get("/ready")
    result = dict(matrix={k: summary(v) for k, v in matrix.items()}, sql={k: summary(v) for k, v in sql.items()},
                  counters=[a-b for a, b in zip(counters(), before, strict=True)])
    require(g910.same(result, expected(version)), f"format {version} changed during replay")
    return result


def drain(cid, service):
    # Hold one extra read in PG. Send SIGTERM while it waits, then let it finish.
    with reload.session(service) as client:
        with reload.barrier(cid) as wait:
            client.send("old")
            wait(1)
            service.process.terminate()
            g4.eventually(lambda: service.metric("draining") == 1, "SIGTERM did not start drain")
        response = client.receive()
        client.expect("closed")
    require(service.process.wait(timeout=12) == 0, "unclean process exit")
    require("drain deadline reached" not in service.log.read_text(), "drain timeout")
    g4.connections(cid, 0, seconds=5)
    return dict(response=response, closed=True, exit=0, sessions_after=0)


def verify(report, revision, release_hash):
    require(re.fullmatch("[0-9a-f]{40}", revision) and report["revision"] == revision, "revision mismatch")
    require(re.fullmatch("[0-9a-f]{64}", release_hash) and release_hash != PINNED, "wrong Release hash")
    require(re.fullmatch("[0-9a-f]{64}", report["sha256"]["client"]), "missing client")
    require(report["sha256"] == hashes(SOURCES) | dict(client=report["sha256"]["client"], previous=PINNED,
                                                      release=release_hash), "changed inputs")
    require(report["postgres"] == "17.12", "wrong PG")
    initial = report["initial"]
    require(set(initial) == {"cluster", "data"} and all(re.fullmatch("[0-9a-f]{64}", s)
            for s in (*initial.values(), report["changed"]["data"])), "invalid snapshot")
    require(report["changed"]["cluster"] == initial["cluster"] and report["changed"]["data"] != initial["data"],
            "no independent change to F10")
    require(g910.same(report["f10"], {m: summary(expected_f10(m)) for m in g910.MODES}), "static or missing F10")
    require(initial == report["restored"] == report["before_v9"] == report["after_v9"], "PG or fixture changed")
    for version, entry in zip((10, 9), report["runs"], strict=True):
        require(entry["format"] == version and g910.same(entry["replay"], expected(version)), "incomplete replay")
        response = dict(labels=["Id"], rows=[[i] for i in range(1, 10)])
        require(g910.same(entry["drain"], dict(response=response, closed=True, exit=0, sessions_after=0)),
                "failed to drain an in-flight read")


def run(args):
    require(not args.out.exists() and not sp.check_output(["git", "status", "--porcelain"]), "need clean checkout and fresh output")
    files = SOURCES | dict(client=CLIENT, release=args.binary.resolve(), previous=args.previous.resolve())
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip(), sha256=hashes(files), runs=[])
    require(report["sha256"]["previous"] == PINNED and report["sha256"]["release"] != PINNED, "wrong binary pair")
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fixture95.install(cid)
        report["postgres"] = admin(cid, "SHOW server_version").split()[0]
        report["initial"] = snapshot(cid)
        for version, binary in ((10, files["release"]), (9, files["previous"])):
            settings = pg | dict(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(SOURCES[f"v{version}"]))
            with g4.gateway(cert, settings, tds, login, binary=binary) as service:
                service.get("/ready")
                if version == 10:
                    change_f10(cid, service, folder, report)
                result = replay(cid, service, folder, version)
                report["runs"].append(dict(format=version, replay=result, drain=drain(cid, service)))
            point = "before_v9" if version == 10 else "after_v9"
            report[point] = snapshot(cid)
            require(report[point] == report["initial"], "unexpected database change")
            print(f"v{version} replay and drain passed", flush=True)
    require(report["sha256"] == hashes(files), "binary or fixture drift")
    verify(report, report["revision"], report["sha256"]["release"])
    save(args.out, report)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path)
    cli.add_argument("--previous", type=Path)
    cli.add_argument("--out", type=Path)
    cli.add_argument("--verify", type=Path)
    cli.add_argument("--revision")
    cli.add_argument("--release-sha256")
    args = cli.parse_args()
    if args.verify:
        if not args.revision or not args.release_sha256:
            cli.error("--verify requires --revision and --release-sha256")
        verify(json.loads(args.verify.read_text()), args.revision, args.release_sha256)
    else:
        if not (args.binary and args.previous and args.out):
            cli.error("supply --binary, --previous and --out")
        run(args)
    print("PASS ROLLBACK-910, paired replay, in-flight drains and changed F10")
