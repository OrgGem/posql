#!/usr/bin/env python3
"""RPC-97. Full provider command, decoded arguments and typed PG slots over TLS."""
import argparse
from decimal import Decimal
import json
from pathlib import Path
import re
import subprocess as sp
import tempfile

import fixture95 as fx
import g92
from g91 import ROOT, g4, g7_lab, hashes, require, save
from observe94 import TYPE
from smoke import postgres

HERE = Path(__file__).resolve().parent
CASES = ROOT / "docs/g9.7/cases.json"
COMMANDS = CASES.with_name("commands.jsonl")
PLAN = re.compile(r"^profile=orm_plan index=(\d+) compiled=(true|false) matched=(true|false)$", re.M)
WIRE = re.compile(r"^session=(\d+) request=(\d+) profile=orm_wire index=(\d+) rpc=(true|false) "
                  r"nocount=(true|false) matched=(true|false)$", re.M)
DECL = re.compile(r"^profile=rpc_decl nometadata=(true|false) ordered=(true|false)$", re.M)
NAMES = dict(R44="prefix", R45="region", R46="cid", R47="cid", R48="pivot n",
             R49="minimum skip take", R50="n", R51="prefix skip take", R52="orderId price",
             R53="cid", R54="cid")


def parameters(case, ef):
    code = case["id"][:3]
    if ef is not None:
        require(ef["id"] == case["id"], "commands out of order")
        names = [b["name"] for b in ef["binds"]]
        values = [b["value"] for b in ef["binds"]]
    elif code == "R43":
        values = case["args"][0]
        names = [f"@ids{i+1}" for i in range(len(values))]
    else:
        names = ["@" + n for n in NAMES[code].split()]
        values = case["args"].copy()
        if code == "R48":
            values.reverse()
        if code in ("R44", "R51"):
            values[0] = re.sub(r"([\\%_\[])", r"\\\1", values[0]) + "%"
    if code == "R52":
        values[1] = {"cents": int(Decimal(values[1]) * 100)}
    return [[name, value] for name, value in zip(names, values, strict=True)]


def expected(mode, case, command):
    ef = mode == "linq"
    wire = parameters(case, command if ef else None)
    args = case["args"]
    code = case["id"][:3]
    pg = [value for _, value in wire]
    roles = []
    if code == "R43" and not pg:
        pg = [0, 1]
    if code in ("R44", "R51"):
        pg[0] = args[0]
        roles.append(["prefix", 1])
    if code == "R46":
        pg = [1, args[0], 1, 0]
        roles.append(["exists", 1, 3, 4])
    if code == "R48":
        pg = [0, args[1], 1, 2, args[0]]
    if code in ("R49", "R51"):
        roles.append(["page", 2, 2 if ef and args[1] == args[2] else 3])
    if code == "R50" and ef:
        pg = [1, args[0]]
        roles.append(["count", 1])
    if code == "R53":
        pg = [1, args[0]]
    if code == "R54":
        pg = [2, args[0]]
        roles.append(["top", 1])
    result = dict(rpc=bool(wire) or mode == "tedious", wire=wire, pg=pg, roles=roles)
    if ef:
        result["sql"] = command["sql"]
    else:
        from g97 import independent_sql
        result["sql"] = independent_sql(mode, case["id"])
    return result


def type_info(value, mode):
    if isinstance(value, str):
        return "NVarCharN(50)", "0xe7", "100"
    if isinstance(value, dict):
        return ("Decimal { precision: 12, scale: 2 }", "0x6a", "9") if mode == "tedious" else (
            "Decimal { precision: 12, scale: 2 }", "0x6c", "17")
    return "Int", "0x26", "4"


def fixtures():
    cases = json.loads(CASES.read_text())["cases"]
    commands = [json.loads(line) for line in COMMANDS.read_text().splitlines()]
    ids = [f"R{i}.{j:02}" for i in range(43, 55) for j in range(1, 5)]
    require(ids == [c["id"] for c in cases] == [c["id"] for c in commands], "ORM fixture inventory")
    oracle = {mode: [expected(mode, c, cmd) for c, cmd in zip(cases, commands, strict=True)]
              for mode in g92.CLIENTS}
    return cases, oracle


def observe(cid, service, mode, folder, cases, oracle, offset):
    from g97 import run_client

    start = service.log.stat().st_size
    reads = run_client(cid, service.client, mode, folder, service=service)
    g4.connections(cid, 0, seconds=5)

    def events():
        log = service.log.read_bytes()[start:].decode()
        return [pattern.findall(log) for pattern in (WIRE, PLAN, DECL, TYPE)]

    params = sum(len(item["wire"]) for item in oracle)
    total_rpc = sum(item["rpc"] for item in oracle)
    counts = [len(cases), len(cases), total_rpc, params]
    g4.eventually(lambda: list(map(len, events())) == counts, f"missing {mode} RPC observations")
    wire, plan, decl, types = events()
    result = []
    for i, (case, read, item, before, after) in enumerate(zip(cases, reads, oracle, wire, plan, strict=True)):
        key = case["id"]
        sid, rid, index, rpc, nocount, matched = before
        require(read["id"] == key and int(index) == i + offset and after[0] == index, f"wrong request {key}")
        require(matched == "true" and (rpc == "true") == item["rpc"] and nocount == "false",
                f"{mode} wire differs from fixture at {key}")
        compiled = after[1] == "true"
        require(after[2] == "true" and compiled == ("error" not in read), f"{mode} PG mismatch at {key}")
        if not compiled:
            require(read["error"] == 50001, f"unexpected refusal at {key}")
        nometadata = None
        if item["rpc"]:
            nometadata = mode != "tedious"
            require(decl.pop(0) == (str(nometadata).lower(), "true"), f"incorrect declarations {key}")
        observed_types = []
        for j, (_, value) in enumerate(item["wire"], 1):
            event = types.pop(0)
            require(event == (str(j), *type_info(value, mode)), f"{mode} {key} bind {j}: {event}")
            observed_types.append(list(event[1:]))
        result.append(dict(id=key, session=int(sid), request=int(rid), index=int(index), rpc=item["rpc"],
                           rpc_nometadata=nometadata, type_info=observed_types, matched=True, compiled=compiled,
                           slots=len(item["pg"]) if compiled else None, roles=item["roles"] if compiled else None))
    require(not decl and not types, "extra RPC events")
    print(f"PASS {mode}: {len(result)} commands, {total_rpc} RPC, {params} typed arguments")
    return result


def verify(report):
    cases, oracle = fixtures()
    require(report["format"] in (6, 7) and set(report["clients"]) == set(oracle)
            and report["sessions_after"] == 0 and report["build_feature"] == "posql-server/catalog-lab",
            "RPC-97 incomplete manifest")
    baseline = {c["id"] for c in cases if c["id"][:3] in ("R45", "R47", "R52", "R53")}
    baseline.update(["R43.02", "R43.03"])
    sessions = set()
    for ordinal, mode in enumerate(g92.CLIENTS):
        items = report["clients"][mode]
        require(len(items) == 48, f"RPC-97 missing {mode} calls")
        sid = items[0]["session"]
        require(sid > 0 and sid not in sessions, f"RPC-97 invalid {mode} session")
        sessions.add(sid)
        for i, (item, case, arg) in enumerate(zip(items, cases, oracle[mode], strict=True)):
            key = case["id"]
            active = report["format"] == 7 or key in baseline or (
                mode != "linq" and (key == "R43.04" or key.startswith("R50.")))
            expected_info = [list(type_info(value, mode)) for _, value in arg["wire"]]
            require(item == dict(id=key, session=sid, request=i + 1 + int(mode == "tedious"),
                                 index=ordinal * 48 + i, rpc=arg["rpc"],
                                 rpc_nometadata=(mode != "tedious") if arg["rpc"] else None,
                                 type_info=expected_info, matched=True, compiled=active,
                                 slots=len(arg["pg"]) if active else None,
                                 roles=arg["roles"] if active else None), f"RPC-97 {mode} {key} failed")
    started = sum(item["compiled"] for client in report["clients"].values() for item in client)
    require(report["started"] == started and report["rejected"] == 144 - started, "PG counters differ")


def run(args):
    require(not args.out.exists(), "use a fresh output path")
    require(not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT), "dirty candidate")
    version = 6 if args.format6 else 7
    catalog = fx.CATALOG.with_name(f"lab-v{version}.toml")
    files = g92.FILES | dict(gateway=args.binary.resolve(), cases97=CASES, commands97=COMMANDS,
                            observer=Path(__file__), independent=HERE / "commands97.json", catalog97=catalog, runner97=HERE / "g97.py",
                            fixture95=Path(fx.__file__), shipments=fx.DDL, tedious97=HERE / "tedious/g97.mjs")
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  format=version, build_feature="posql-server/catalog-lab", sha256=hashes(files), clients={})
    cases, oracle = fixtures()
    flat = [item for rows in oracle.values() for item in rows]
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fx.install(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog), POSQL_PROFILE="1",
                  POSQL_LAB_ORM=json.dumps(flat, separators=(",", ":")))
        with g4.gateway(cert, pg, tds, login, binary=files["gateway"]) as service:
            service.get("/ready")
            for i, mode in enumerate(g92.CLIENTS):
                report["clients"][mode] = observe(cid, service, mode, folder, cases, oracle[mode], i * 48)
            report["started"] = int(service.metric("queries_started_total"))
            report["rejected"] = int(service.metric("queries_rejected_total"))
            require(service.metric("queries_failed_total") == 0, "unexpected PG errors")
            service.get("/ready")
        g4.connections(cid, 0, seconds=5)
    report["sessions_after"] = 0
    require(report["sha256"] == hashes(files), "changed observer inputs")
    verify(report)
    save(args.out, report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--format6", action="store_true")
    run(parser.parse_args())
