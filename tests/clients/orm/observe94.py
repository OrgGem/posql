#!/usr/bin/env python3
"""META-94. Observe decoded RPC type information on a catalog-lab build only."""
import argparse
from pathlib import Path
import re
import subprocess as sp
import tempfile

import fixture93
import fixture94 as fx
import g92
import g94
from g91 import CLIENT, ROOT, g4, g7_lab, hashes, require, save
from g94 import TEDIOUS
from smoke import admin, postgres

TYPE = re.compile(r"^profile=rpc_type ordinal=(\d+) kind=(.+) token=(0x[0-9a-f]+) max_bytes=(\d+)$", re.M)


def observe(cid, gateway, mode, cases):
    # Run clients sequentially. No binding name, value, SQL or TLS bytes are
    # emitted in the gateway diagnostic. Client fixtures check @n and its value.
    cmd = (["node", TEDIOUS, fx.CASES, "matrix"] if mode == "tedious"
           else ["dotnet", CLIENT, "g94", mode, fx.CASES])
    offset = gateway.log.stat().st_size
    reads = g92.execute(cid, gateway.client, cmd)

    def events():
        return TYPE.findall(gateway.log.read_bytes()[offset:].decode())

    g4.eventually(lambda: len(events()) == len(cases), "unexpected number of RPC TYPE_INFO events")
    fields = {}
    for case, read, event in zip(cases, reads, events(), strict=True):
        require(read["id"] == case["id"] and read["metadata"] and read["verifiedRows"] == len(case["rows"]),
                "incomplete result")
        if mode != "tedious":
            params = read["command"]["types"]
            require(len(params) == 1 and params[0]["name"] == "@n" and params[0]["type"] == "Int",
                    "unexpected SqlClient parameter")
        require(event == ("1", "Int", "0x26", "4"), "unexpected ordinal, type, token or width")
        fields[case["id"]] = dict(ordinal=int(event[0]), kind=event[1], token=event[2], max_bytes=int(event[3]))
    print("PASS META-94", mode, len(fields), "single INTN(4) arguments")
    return fields


def sku_bounds(cid, gateway, folder):
    # Independent of the 144 RPC observations. Only the disposable fixture
    # owner changes the second order line, selecting the other signed boundary.
    admin(cid, "UPDATE public.order_lines SET product_id=5 WHERE order_id=101 AND line_no=2")
    item = dict(id="R15.SKU", args=[101], rows=[
        [101, 1, 1, 1, "-9223372036854775808", "0.00"],
        [101, 2, 1, 5, "9223372036854775807", "19.98"],
    ])
    data = fx.inventory() | dict(cases=[item])
    reads = g94.relational(cid, gateway.client, data, folder / "sku-bounds.json", False)
    checked = {}
    for mode in g92.CLIENTS:
        (read,) = reads[mode]
        require(read["id"] == item["id"] and read["metadata"] and read["verifiedRows"] == 2,
                "incomplete signed bigint boundary read")
        checked[mode] = dict(metadata=True, verifiedRows=2)
    require(gateway.metric("queries_started_total") == 3 and not TYPE.findall(gateway.log.read_text()),
            "SKU checks must run independently of TYPE_INFO observation")
    print("PASS R15 signed BIGINT bounds, 3 additional reads")
    return checked


def run(args):
    require(not args.out.exists(), "use a fresh report path")
    require(not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT), "dirty candidate")
    inputs = g92.FILES | dict(gateway=args.binary.resolve(), observer=Path(__file__), catalog94=fx.CATALOG,
                              fixture94=Path(fx.__file__), runner94=Path(g94.__file__), orders94=fx.DDL, cases94=fx.CASES,
                              products=fixture93.DDL, cases93=fixture93.CASES, tedious94=TEDIOUS)
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  format=4, build_feature="posql-server/catalog-lab", sha256=hashes(inputs), clients={})
    cases = fx.inventory()["cases"]
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(fx.CATALOG), POSQL_PROFILE="1")
        with g4.gateway(cert, pg, tds, login, binary=inputs["gateway"]) as gateway:
            gateway.get("/ready")
            for mode in g92.CLIENTS:
                report["clients"][mode] = observe(cid, gateway, mode, cases)
            require(gateway.metric("queries_started_total") == 144 and gateway.metric("queries_failed_total") == 0
                    and gateway.metric("queries_rejected_total") == 0, "unexpected execution counters")
            require(len(TYPE.findall(gateway.log.read_text())) == 144, "missing or duplicate arguments")
            gateway.get("/ready")
        g4.connections(cid, 0, seconds=5)
        pg["POSQL_PROFILE"] = "0"
        with g4.gateway(cert, pg, tds, login, binary=inputs["gateway"]) as separate:
            separate.get("/ready")
            report["additional_sku_bounds"] = sku_bounds(cid, separate, Path(tmp))
        g4.connections(cid, 0, seconds=5)
    require(report["sha256"] == hashes(inputs), "changed observer input")
    report.update(sessions_after=0, arguments=144)
    save(args.out, report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
