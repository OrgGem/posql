#!/usr/bin/env python3
"""RPC-99. Compare TLS requests, typed slots by operand and exact result rows."""
import argparse
from datetime import date
import json
from pathlib import Path
import subprocess as sp
import tempfile

import fixture95 as fx
import g92
import g99
from g91 import ROOT, g4, g7_lab, hashes, require, save
from observe98 import DECL, PLAN, ROWS, TYPE, WIRE
from smoke import postgres

HERE = Path(__file__).resolve().parent
SPEC = ROOT / "docs/g9.9"
ZERO = dict(type=["decimal", 1, 1], value=dict(coefficient="0"))


def cells(rows, columns):
    def cell(value, column):
        _, kind, nullable, _, scale = column
        if value is None:
            require(nullable, "unexpected NULL in oracle")
            return None
        if kind == "date":
            return dict(days=date.fromisoformat(value).toordinal()-1)
        if kind == "decimal":
            require(len(value.split(".")[1]) == scale, "wrong scale in oracle")
            return dict(coefficient=str(int(value.replace(".", ""))))
        require(kind == "int" and type(value) is int, "wrong scalar in oracle")
        return value
    return [[cell(v, c) for v, c in zip(row, columns, strict=True)] for row in rows]


def matrix(mode):
    commands = g99.command_map()
    for key, case in g99.inventory().items():
        code = key[:3]
        ef = mode == "linq"
        sql = commands[key]["sql"] if ef else g99.independent_sql(mode, key)
        columns = g99.schema(code)
        n, = case["args"]
        pg, roles = [n], [["where.R", "slot", 1]]
        if code == "R63":  # Legacy plan without a read arena.
            roles = []
        elif code == "R68":  # Handwritten clients reverse the conjuncts.
            pg = [n, 5] if ef else [5, n]
            roles = [["where.L.R", "slot" if ef else "literal", 1],
                     ["where.R.R", "literal" if ef else "slot", 2]]
        elif code in ("R70", "R71"):
            pg = [ZERO, n]
            roles = [["out2.R" if code == "R70" else "out3.R", "zero", 1], ["where.R", "slot", 2]]
        elif code == "R72":
            roles = [["where.L.R" if ef else "where.R.R", "slot", 1]]
        yield dict(id=key, sql=sql, rpc=True, wire=[["@n", n]], pg=pg, roles=roles,
                   columns=columns, rows=cells(case["rows"], columns))


def controls():
    for case in g99.sql_cases():
        key = case["id"]
        idx = int(key[4:6])
        columns = g99.schema(key[:6])
        wire = [["@"+name, value] for name, value in case["params"] or []]
        source = "slot" if wire else "literal"
        pg = [[4], [29], [104], [103], [104], [106], [1], [ZERO, ZERO, 104]][idx-1]
        roles = [["where.L.R" if idx == 6 else "where.R", source, 1]]
        if idx == 8:
            roles = [["out3.L.R", "zero", 1], ["out3.R.R", "zero", 2], ["where.R", source, 3]]
        yield dict(id=key, sql=case["sql"], rpc=bool(wire), wire=wire, pg=pg, roles=roles,
                   columns=columns, rows=cells(case["rows"], columns))


def fixtures(version):
    require(version in (8, 9), "unknown RPC format")
    groups = {mode: list(matrix(mode)) for mode in g92.CLIENTS}
    if version == 9:
        for mode in ("dapper", "tedious"):
            groups["sql-" + mode] = list(controls())
    require([len(v) for v in groups.values()] == [40]*3 + [12]*2*(version-8), "wrong RPC inventory")
    return groups


def source_files(version):
    return dict(catalog=fx.CATALOG.with_name(f"lab-v{version}.toml"), observer=Path(__file__),
                cases=SPEC/"cases.json", commands=SPEC/"commands.jsonl", tsql=SPEC/"tsql.json",
                manual=HERE/"commands99.json", runner=Path(g99.__file__), fixture=Path(fx.__file__),
                tedious=HERE/"tedious/g99.mjs", dotnet_lock=g92.FILES["dotnet_lock"],
                node_lock=g92.FILES["node_lock"], events=HERE/"observe98.py")


def verify(report):
    version = report["format"]
    groups = fixtures(version)
    digests = report["sha256"]
    require(digests == hashes(source_files(version)) | dict(gateway=digests["gateway"], client=digests["client"]),
            "changed RPC-99 inputs")
    require(set(report["clients"]) == set(groups) and report["build_feature"] == "posql-server/catalog-lab"
            and report["sessions_after"] == 0, "missing RPC-99 groups or sessions")
    sessions = set()
    index = started = rows = 0
    for group, commands in groups.items():
        results = report["clients"][group]
        tedious = group.endswith("tedious")
        sid = results[0]["session"]
        require(type(sid) is int and sid > 0 and sid not in sessions, f"bad {group} session")
        sessions.add(sid)
        for i, (item, actual) in enumerate(zip(commands, results, strict=True)):
            compiled = version == 9 or item["id"].startswith("R63.")
            expected = dict(id=item["id"], index=index, session=sid, request=i+1+int(tedious),
                            rpc=item["rpc"], nometadata=(not tedious) if item["rpc"] else None,
                            types=[["Int", "0x26", "4"]] * len(item["wire"]), matched=True,
                            roles=item["roles"] if compiled else None,
                            slots=len(item["pg"]) if compiled else None,
                            columns=item["columns"] if compiled else None,
                            rows=len(item["rows"]) if compiled else None, compiled=compiled)
            require(json.dumps(actual, sort_keys=True) == json.dumps(expected, sort_keys=True),
                    f"{group} {item['id']} RPC-99 mismatch")
            index += 1
            started += compiled
            rows += expected["rows"] or 0
    require((report["started"], report["rejected"], report["rows"]) == (started, index-started, rows),
            "RPC-99 executor metrics")


def observe(cid, service, folder, group, commands, base, *, runner=g99):
    mode = group.removeprefix("sql-")
    offset = service.log.stat().st_size
    run = runner.run_sql if group.startswith("sql-") else runner.run_client
    reads = run(cid, service.client, mode, folder, service=service)
    g4.connections(cid, 0, seconds=5)

    def events():
        log = service.log.read_bytes()[offset:].decode()
        return [p.findall(log) for p in (WIRE, PLAN, DECL, TYPE, ROWS)]

    counts = [len(commands), len(commands), sum(c["rpc"] for c in commands),
              sum(len(c["wire"]) for c in commands), sum("error" not in r for r in reads)]
    g4.eventually(lambda: list(map(len, events())) == counts, f"missing {group} events, expected {counts}")
    wire, plans, decls, types, batches = events()
    records = []
    for i, (item, read, before, plan) in enumerate(zip(commands, reads, wire, plans, strict=True)):
        sid, rid, index, rpc, nocount, matched = before
        key = item["id"]
        require(key == read["id"] and index == plan[0] and int(index) == base+i, f"{group} ordering")
        require(matched == "true" and nocount == "false", f"{group} {key} wire")
        compiled = plan[1] == "true"
        require(compiled == ("error" not in read) and plan[2] == "true", f"{group} {key} schema/slot roles")
        rows = option = None
        if compiled:
            rowid, count, matched = batches.pop(0)
            require(rowid == index and matched == "true", f"{group} {key} streamed values")
            require(cells(read["rows"], item["columns"]) == item["rows"], f"{group} {key} driver values")
            rows = int(count)
        else:
            require(read["error"] == 50001, f"{group} {key} rejection")
        if rpc == "true":
            flag, ordered = decls.pop(0)
            require(ordered == "true", f"{group} {key} declaration order")
            option = flag == "true"
        info = []
        for j in range(len(item["wire"])):
            order, *details = types.pop(0)
            require(int(order) == j+1, f"{group} {key} bind position")
            info.append(details)
        records.append(dict(id=key, index=int(index), session=int(sid), request=int(rid), rpc=rpc == "true",
                            nometadata=option, types=info, matched=True, compiled=compiled, rows=rows,
                            slots=len(item["pg"]) if compiled else None, roles=item["roles"] if compiled else None,
                            columns=item["columns"] if compiled else None))
    require(not decls and not types and not batches, f"{group} excess events")
    print(group, len(records), "commands,", counts[-1], "compiled,", sum(r["rows"] or 0 for r in records), "rows")
    return records


def run(args):
    require(not args.out.exists() and not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT),
            "need fresh output and clean candidate")
    version = 8 if args.format8 else 9
    files = source_files(version) | dict(gateway=args.binary.resolve(), client=g92.FILES["client"])
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  format=version, build_feature="posql-server/catalog-lab", sha256=hashes(files), clients={})
    groups = fixtures(version)
    oracle = [item for commands in groups.values() for item in commands]
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fx.install(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(files["catalog"]), POSQL_PROFILE="1",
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
            require(service.metric("queries_failed_total") == 0, "RPC execution errors")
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
    parser.add_argument("--format8", action="store_true")
    run(parser.parse_args())
