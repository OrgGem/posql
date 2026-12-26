#!/usr/bin/env python3
"""Capture only synthetic RPC type information from a separate catalog-lab build.

Run from the clean candidate checkout. No production addresses or raw packets.
"""
import argparse
from pathlib import Path
import re
import subprocess as sp
import sys
import tempfile

ROOT = Path.cwd()
sys.path.insert(0, str(ROOT / "tests/clients/orm"))
import g93 as lab
from g93 import CLIENT, TEDIOUS, fx, g4, g7_lab, g91, g92, hashes, postgres, require, save

EVENT = re.compile(r"^profile=rpc_type ordinal=(\d+) kind=(.+) token=(0x[0-9a-f]+) max_bytes=(\d+)$", re.M)
TYPES = {
    "BigInt": ("BigInt", "0x26", 8), "Bit": ("Bit", "0x68", 1),
    "Date": ("Date", "0x28", 3), "DateTime2": ("DateTime2(3)", "0x2a", 7),
    "UniqueIdentifier": ("Guid", "0x24", 16), "VarBinary": ("VarBinary(16)", "0xa5", 16),
    "Int": ("Int", "0x26", 4), "TinyInt": ("TinyInt", "0x26", 1),
    "SmallInt": ("SmallInt", "0x26", 2), "NVarChar": ("NVarCharN(80)", "0xe7", 160),
    "Real": ("Real", "0x6d", 4), "Float": ("Float", "0x6d", 8),
}


def expected(mode, key):
    if key == "Decimal":
        return ("Decimal { precision: 12, scale: 2 }", "0x6a", 9) if mode == "tedious" else (
                "Decimal { precision: 12, scale: 2 }", "0x6c", 17)
    return TYPES[key]


def run(args):
    require(not args.out.exists(), "use a fresh path")
    require(not sp.check_output(["git", "status", "--porcelain"]), "dirty candidate")
    inputs = dict(lab_binary=args.binary, observer=Path(__file__), sql_client=CLIENT, node_client=TEDIOUS,
                  runner=Path(lab.__file__), ddl=fx.DDL, cases=fx.CASES, catalog=fx.CATALOG)
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
                  build_feature="posql-server/catalog-lab", sha256=hashes(inputs), started_utc=lab.utc(),
                  columns=["kind", "token", "max_bytes"], clients={})
    data = fx.inventory()
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        g91.declare_schema(cid)
        fx.products(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(fx.CATALOG), POSQL_PROFILE="1")
        with g4.gateway(cert, pg, tds, login, binary=args.binary) as service:
            service.get("/ready")
            for mode in g92.CLIENTS:
                command = (["node", TEDIOUS, fx.CASES, "matrix"] if mode == "tedious"
                           else ["dotnet", CLIENT, "g93", mode, fx.CASES])
                start = service.log.stat().st_size
                rows = g92.execute(cid, service.client | {"TZ": "UTC"}, command)

                def events():
                    return EVENT.findall(service.log.read_bytes()[start:].decode())

                g4.eventually(lambda: len(events()) == 64, "RPC type events missing or duplicated")
                iterator = iter(events())
                calls = {}
                for row, case in zip(rows, data["cases"], strict=True):
                    name = case["id"]
                    require(name == row["id"] and row["metadata"] and row["verifiedRows"] == len(case["rows"]),
                            "incomplete read")
                    keys = lab.PARAMETERS[name[:3]]
                    if mode == "tedious":
                        keys = keys[::-1]
                    calls[name] = []
                    for ordinal, key in enumerate(keys, 1):
                        n, kind, token, width = next(iterator)
                        require(int(n) == ordinal and (kind, token, int(width)) == expected(mode, key), name)
                        calls[name].append([kind, token, int(width)])
                require(next(iterator, None) is None, "unexpected RPC arguments")
                report["clients"][mode] = calls
                print("PASS", mode, len(rows), "reads and 64 typed arguments")
            service.get("/ready")
        g4.connections(cid, 0, seconds=5)
    require(report["sha256"] == hashes(inputs), "changed input")
    report.update(sessions_after=0, finished_utc=lab.utc())
    save(args.out, report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
