#!/usr/bin/env python3
"""RPC-98. Compare synthetic wire input, resolved slots and delivered rows without logging values."""
import argparse
import json
from pathlib import Path
import re
import subprocess as sp
import tempfile

import fixture95 as fx
import g92
import g98
from g91 import ROOT, g4, g7_lab, hashes, require, save
from observe97 import WIRE, PLAN, TYPE, DECL
from smoke import postgres

HERE = Path(__file__).resolve().parent
SPEC = ROOT / "docs/g9.8"

ROWS = re.compile(r"^profile=orm_rows index=(\d+) rows=(\d+) matched=(true|false)$", re.M)
RPC_TYPE = ("Int", "0x26", "4")


def matrix(mode, cases):
    commands = [json.loads(s) for s in (SPEC / "commands.jsonl").read_text().splitlines()]
    manual = json.loads((HERE / "commands98.json").read_text())
    for case, command in zip(cases, commands, strict=True):
        key = case["id"]
        require(key == command["id"], "provider inventory")
        code = key[:3]
        wire = [[p["name"], p["value"]] for p in command["binds"]]
        sql = command["sql"] if mode == "linq" else manual[code]
        pg = case["args"].copy()
        roles = [["root", "slot", 1]]
        if code == "R57":
            roles = [["parent", "top", 1]]
        elif code == "R58":
            roles = [["parent", "page", 1, 2]]
        elif code == "R59":
            pg.reverse()
            roles = [["root", "slot", 2], ["filtered", "slot", 1]]
        elif code == "R61":
            roles = []  # Existing scoped plan, no new block.
        elif code == "R62":
            pg.insert(0, 1)
            roles = [["root", "slot", 2], ["first", "top", 1]]
        yield dict(id=key, sql=sql, rpc=True, wire=wire, pg=pg, roles=roles, rows=list(g98.LAB["flatten"](case)))


def controls():
    for item in g98.sql_cases():
        key = item["id"]
        wire = [["@" + n, v] for n, v in (item["params"] or [])]
        source = "slot" if wire else "literal"
        pg, roles = {
            "T98.01": ([2, 2], [["parent", "page", 1, 2]]),
            "T98.02": ([1], [["first", "top", 1]]),
            "T98.03": ([], []),
            "T98.04": ([1, 3, 9], [["parent", "page", 1, 2], ["filtered", source, 3]]),
            "T98.05": ([1], [["first", "top", 1]]),
            "T98.06": ([4], [["root", source, 1]])
        }[key[:6]]
        yield dict(id=key, sql=item["sql"], rpc=bool(wire), wire=wire, pg=pg, roles=roles, rows=item["rows"])


def fixtures(version):
    cases = g98.LAB["inventory"]()
    groups = {mode: list(matrix(mode, cases)) for mode in g92.CLIENTS}
    if version == 8:
        sql = list(controls())
        require([item["id"] for item in sql] == [f"T98.{i:02}" for i in range(1, 7)] +
                ["T98.01-rpc", "T98.04-rpc", "T98.06-rpc", "T98.02-asc", "T98.02-desc"], "T98 order")
        groups.update({"sql-" + mode: sql for mode in ("dapper", "tedious")})
    return groups


def expected_record(sid, mode, i, index, item, version):
    compiled = version == 8 or item["id"].startswith("R61.")
    return dict(id=item["id"], session=sid, request=i + 1 + int(mode == "tedious"), index=index,
                rpc=item["rpc"], rpc_nometadata=(mode != "tedious") if item["rpc"] else None,
                type_info=[list(RPC_TYPE) for _ in item["wire"]], matched=True, compiled=compiled,
                slots=len(item["pg"]) if compiled else None, roles=item["roles"] if compiled else None,
                rows=len(item["rows"]) if compiled else None)


def source_files(version):
    return dict(catalog98=fx.CATALOG.with_name(f"lab-v{version}.toml"), observer=Path(__file__),
                cases98=SPEC/"cases.json", commands98=SPEC/"commands.jsonl", tsql98=SPEC/"tsql.json",
                graph=SPEC/"lab.py", manual=HERE/"commands98.json", runner98=HERE/"g98.py",
                fixture95=Path(fx.__file__), shipments=fx.DDL, tedious98=HERE/"tedious/g98.mjs",
                dotnet_lock=g92.FILES["dotnet_lock"], node_lock=g92.FILES["node_lock"])


def verify(report):
    version = report["format"]
    require(version in (7, 8), "unexpected RPC-98 version")
    digests = report["sha256"]
    require(digests == hashes(source_files(version)) | dict(gateway=digests["gateway"], client=digests["client"]),
            "RPC-98 changed source inputs")
    groups = fixtures(version)
    require(set(report["clients"]) == set(groups)
            and report["sessions_after"] == 0 and report["build_feature"] == "posql-server/catalog-lab",
            "RPC-98 incomplete manifest")
    index = started = rows = 0
    sessions = set()
    for group, commands in groups.items():
        mode = group.removeprefix("sql-")
        results = report["clients"][group]
        sid = results[0]["session"]
        require(type(sid) is int and sid > 0 and sid not in sessions, f"reused {group} session")
        sessions.add(sid)
        for i, (record, item) in enumerate(zip(results, commands, strict=True)):
            expected = expected_record(sid, mode, i, index, item, version)
            require(json.dumps(record, sort_keys=True) == json.dumps(expected, sort_keys=True),
                    f"RPC-98 {group} {item['id']} incorrect wire, slots or rows")
            started += int(record["compiled"])
            rows += record["rows"] or 0
            index += 1
    require((report["started"], report["rejected"], report["rows"]) == (started, index-started, rows),
            "executor counters differ")


def observe(cid, service, folder, group, commands, base):
    mode = group.removeprefix("sql-")
    offset = service.log.stat().st_size
    if group.startswith("sql-"):
        reads = g98.run_sql(cid, service.client, mode, folder)
    else:
        reads = g98.run_client(cid, service.client, mode, folder, service=service)
    g4.connections(cid, 0, seconds=5)

    def events():
        log = service.log.read_bytes()[offset:].decode()
        return [pattern.findall(log) for pattern in (WIRE, PLAN, DECL, TYPE, ROWS)]

    counts = [len(commands), len(commands), sum(c["rpc"] for c in commands),
              sum(len(c["wire"]) for c in commands), sum("error" not in r for r in reads)]
    g4.eventually(lambda: list(map(len, events())) == counts, f"missing {group} events, expected {counts}")
    wire, plan, declarations, types, batches = events()
    result = []
    for i, (read, item, before, after) in enumerate(zip(reads, commands, wire, plan, strict=True)):
        key = item["id"]
        sid, rid, index, rpc, nocount, matched = before
        require(read["id"] == key and int(index) == base + i and index == after[0], f"{group} order {key}")
        require(matched == "true" and nocount == "false", f"{group} wire {key}")
        compiled = after[1] == "true"
        require(after[2] == "true" and compiled == ("error" not in read), f"{group} PG slots {key}")
        rows = nometadata = None
        if compiled:
            stream, count, matched = batches.pop(0)
            require(stream == index and matched == "true", f"{group} streamed values {key}")
            rows = int(count)
        else:
            require(read["error"] == 50001, f"{group} refusal {key}")
        if rpc == "true":
            option, ordered = declarations.pop(0)
            require(ordered == "true", f"{group} declarations {key}")
            nometadata = option == "true"
        details = []
        for j in range(len(item["wire"])):
            ordinal, *info = types.pop(0)
            require(int(ordinal) == j + 1, f"{group} bind position {key}")
            details.append(info)
        result.append(dict(id=key, session=int(sid), request=int(rid), index=int(index), rpc=rpc == "true",
                           rpc_nometadata=nometadata, type_info=details, matched=True, compiled=compiled,
                           slots=len(item["pg"]) if compiled else None,
                           roles=item["roles"] if compiled else None, rows=rows))
    require(not declarations and not batches and not types, "extra driver events")
    print(group, len(result), "commands,", counts[-1], "compiled,", sum(r["rows"] or 0 for r in result), "rows")
    return result


def run(args):
    require(not args.out.exists(), "use a fresh output path")
    require(not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT), "dirty candidate")
    version = 7 if args.format7 else 8
    catalog = fx.CATALOG.with_name(f"lab-v{version}.toml")
    files = source_files(version) | dict(gateway=args.binary.resolve(), client=g92.FILES["client"])
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  format=version, build_feature="posql-server/catalog-lab", sha256=hashes(files), clients={})
    groups = fixtures(version)
    oracle = [item for group in groups.values() for item in group]
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fx.install(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog), POSQL_PROFILE="1",
                  POSQL_LAB_ORM=json.dumps(oracle, separators=(",", ":")))
        with g4.gateway(cert, pg, tds, login, binary=files["gateway"]) as service:
            service.get("/ready")
            base = 0
            for group, commands in groups.items():
                report["clients"][group] = observe(cid, service, folder, group, commands, base)
                base += len(commands)
            report["started"] = int(service.metric("queries_started_total"))
            report["rejected"] = int(service.metric("queries_rejected_total"))
            report["rows"] = int(service.metric("rows_total"))
            require(service.metric("queries_failed_total") == 0, "unexpected execution errors")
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
    parser.add_argument("--format7", action="store_true")
    run(parser.parse_args())
