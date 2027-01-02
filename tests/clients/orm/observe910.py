#!/usr/bin/env python3
"""RPC-910. Probe the TDS decoder, compiler slots and flushed rows without logging values."""
import argparse
import json
from pathlib import Path
import subprocess as sp
import tempfile

import fixture95 as fx
import g92
import g910
import observe99
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import postgres

HERE = Path(__file__).resolve().parent
SPEC = ROOT / "docs/g9.10"
SQL = {"T910.01": list(range(1, 33)), "T910.02": list(range(4, 21)),
       "T910.03": [10, {"int": None}], "T910.04": [20, {"int": None}]}
ARRAY = {"R76": "where", "R77": "where.arg", "R78": "where", "R79": "where.L.arg",
         "R80": "where", "T910.05": "where.arg", "T910.06": "where", "T910.09": "where"}


def oracle(key, command, rows):
    code = key[:3] if key.startswith("R") else key
    wire = []
    for param in command["binds"]:
        value = param["value"]
        if param["type"] == "NVarChar":
            require(param["size"] == 4000 and isinstance(value, str), "wrong array bind")
            value = dict(units=4000, value=value)
        else:
            require(param["type"] == "Int" and type(value) is int, "wrong expanded bind")
        wire.append([param["name"], value])

    # Slot numbering follows the AST even when the data arguments have the same value.
    pg = SQL.get(key, [arg[1] for arg in wire])
    roles = []
    collection = True
    if key == "R73.01":
        pg = [0, 1]
        roles = [["where.L", "literal", 1], ["where.R", "literal", 2]]
        collection = False
    elif key in ("R75.03", "T910.01", "T910.02"):
        root = "where" if key == "T910.01" else "where.arg"
        roles = [[f"{root}.{i}", "slot" if wire else "literal", i] for i in range(1, len(pg)+1)]
    elif code in ARRAY:
        roles = [[ARRAY[code], "list", 1]]
    elif key in ("T910.07", "T910.08"):
        pg = [1, *pg]
        roles = [["where" if key == "T910.07" else "where.arg", "exists-list", 1, 2]]
    elif key == "T910.10":
        roles = [["where.L", "list", 1], ["where.R.arg", "list", 2]]
    else:
        require(code in ("R73","R74","R75","T910.03","T910.04"), "unexpected legacy query")
        collection = False

    columns = g910.schema(code)
    return dict(id=key, sql=command["sql"], rpc=bool(wire), wire=wire, pg=pg, roles=roles,
                collection=collection, columns=columns, rows=observe99.cells(rows, columns))


def fixtures():
    cases = g910.inventory()
    groups = {mode: [oracle(k, c, cases[k]["rows"]) for k, c in g910.commands(mode).items()]
              for mode in g92.CLIENTS}
    sql = g910.controls()
    for mode in ("dapper", "tedious"):
        groups["sql-"+mode] = [oracle(c["id"], sql[c["id"]], c["rows"])
                               for c in json.loads((SPEC/"tsql.json").read_text())]
    require([len(v) for v in groups.values()] == [32,32,32,10,10], "wrong RPC inventory")
    return groups


def source_files(version):
    return dict(catalog=fx.CATALOG.with_name(f"lab-v{version}.toml"), observer=Path(__file__),
                cases=SPEC/"cases.json", commands=SPEC/"commands.jsonl", tsql=SPEC/"tsql.json",
                capture=Path(observe99.__file__), runner=Path(g910.__file__), fixture=Path(fx.__file__),
                tedious=g910.TEDIOUS, dotnet_lock=g92.FILES["dotnet_lock"],
                node_lock=g92.FILES["node_lock"], events=HERE/"observe98.py")


def verify(report):
    version = report["format"]
    require(version in (9, 10), "unknown RPC format")
    groups = fixtures()
    digests = report["sha256"]
    require(digests == hashes(source_files(version)) | dict(gateway=digests["gateway"], client=digests["client"]),
            "changed RPC-910 inputs")
    require(set(report["clients"]) == set(groups) and report["build_feature"] == "posql-server/catalog-lab"
            and report["sessions_after"] == 0, "missing RPC-910 groups or sessions")
    sessions = set()
    index = started = rows = 0
    for group, commands in groups.items():
        results = report["clients"][group]
        tedious = group.endswith("tedious")
        sid = results[0]["session"]
        require(type(sid) is int and sid > 0 and sid not in sessions, f"bad {group} session")
        sessions.add(sid)
        for i, (item, actual) in enumerate(zip(commands, results, strict=True)):
            compiled = version == 10 or not item["collection"]
            expected = dict(id=item["id"], index=index, session=sid, request=i+1+int(tedious),
                            rpc=item["rpc"], nometadata=(not tedious) if item["rpc"] else None,
                            types=[["Int", "0x26", "4"] if type(v) is int else ["NVarCharN(4000)", "0xe7", "8000"]
                                   for _, v in item["wire"]],
                            matched=True, roles=item["roles"] if compiled else None,
                            slots=len(item["pg"]) if compiled else None,
                            columns=item["columns"] if compiled else None,
                            rows=len(item["rows"]) if compiled else None, compiled=compiled)
            require(g910.same(actual,expected), f"{group} {item['id']} RPC-910 mismatch")
            index += 1
            started += compiled
            rows += expected["rows"] or 0
    require((report["started"], report["rejected"], report["rows"]) == (started, index-started, rows),
            "RPC-910 executor metrics")


def run(args):
    require(not args.out.exists() and not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT),
            "need fresh output and clean candidate")
    version = 9 if args.format9 else 10
    files = source_files(version) | dict(gateway=args.binary.resolve(), client=g92.FILES["client"])
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  format=version, build_feature="posql-server/catalog-lab", sha256=hashes(files), clients={})
    groups = fixtures()
    oracle_rows = [item for commands in groups.values() for item in commands]
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fx.install(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(files["catalog"]), POSQL_PROFILE="1",
                  POSQL_LAB_ORM=json.dumps(oracle_rows, separators=(",", ":")))
        with g4.gateway(cert, pg, tds, login, binary=files["gateway"]) as service:
            service.get("/ready")
            base = 0
            for group, commands in groups.items():
                report["clients"][group] = observe99.observe(cid, service, folder, group, commands, base, runner=g910)
                base += len(commands)
            report["started"] = int(service.metric("queries_started_total"))
            report["rejected"] = int(service.metric("queries_rejected_total"))
            report["rows"] = int(service.metric("rows_total"))
            require(service.metric("queries_failed_total") == service.metric("log_dropped_total") == 0,
                    "RPC-910 execution or observer errors")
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
    parser.add_argument("--format9", action="store_true")
    run(parser.parse_args())
