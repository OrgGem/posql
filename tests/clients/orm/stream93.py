#!/usr/bin/env python3
"""STREAM-93. Real Tedious/TLS and PG, isolated synthetic rows only."""
import argparse
import json
from pathlib import Path
import subprocess as sp
import tempfile

import g91
import fixture93 as fx
import reload
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, lab_env, postgres

CLIENT = g91.TEDIOUS.with_name("stream93.mjs")


def fixture(cid):
    fx.products(cid)
    # Rows 1..214 cost 4883 bytes each. Select exactly one of three tails.
    # In a tail ROW, fixed overhead + 30 NVARCHAR(59) values cost 3607 bytes,
    # plus 6, 7 or 8 bytes of Tag data. The total is 1 MiB - 1, exact or + 1.
    admin(cid, """
      INSERT INTO public.products(product_id,sku,tier,price,updated_at,ratio,tag,label)
      SELECT 10000+i,9007199254740992+i,i%256,12.34,'2024-02-29',1.25,
        decode(repeat('ab', CASE WHEN i BETWEEN 215 AND 217 THEN i-209 ELSE 16 END),'hex'),
        CASE WHEN i BETWEEN 215 AND 217 THEN repeat('x',59) ELSE repeat('😀',40) END
      FROM generate_series(1,1001) AS g(i)
    """)
    require(admin(cid, "SELECT count(*) FROM public.products WHERE product_id > 10000") == "1001",
            "expected 1001 additional synthetic rows")


def run(args):
    require(not args.out.exists(), "choose a fresh report path")
    files = dict(gateway=args.binary.resolve(), catalog=args.catalog.resolve(), cases=fx.CASES,
                 ddl=fx.DDL, fixture=Path(fx.__file__), runner=Path(__file__), client=CLIENT,
                 connection=CLIENT.with_name("connection92.mjs"), lock=CLIENT.with_name("package-lock.json"),
                 peer=reload.JS, peer_runner=Path(reload.__file__))
    report = dict(sha256=hashes(files), format=3, clients={},
                  revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True, cwd=ROOT).strip(),
                  dirty=bool(sp.check_output(["git", "status", "--porcelain"], cwd=ROOT)))
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        g91.declare_schema(cid)
        fixture(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(files["catalog"]))
        with g4.gateway(cert, pg, tds, login, binary=files["gateway"]) as gateway:
            gateway.get("/ready")
            # A different authenticated session stays open during every failure.
            with reload.session(gateway) as peer:
                peer.read("join")
                for mode, row_counts in [("bytes", [215, 215, 215, 214]), ("rows", [1000, 1000, 1000]),
                                         ("early", [0]), ("recover", [1])]:
                    raw = sp.check_output(["node", CLIENT, mode], env=lab_env() | gateway.client,
                                          text=True, timeout=35)
                    result = json.loads(raw)
                    require(result["mode"] == mode and [item["rows"] for item in result["reports"]] == row_counts,
                            "incomplete stream checks")
                    expected = [None] * len(row_counts)
                    if mode != "recover":
                        expected[-1] = 50002
                    require([item["error"] for item in result["reports"]] == expected, "wrong error sequence")
                    report["clients"][mode] = result
                    g4.connections(cid, 1, seconds=5)
                    peer.read("join")
                    gateway.get("/ready")
                    print("PASS STREAM-93", mode, row_counts)
                peer.send("stop")
                peer.expect("closed")
                report["independent_join_reads"] = 5
            require(gateway.metric("queries_failed_total") == 3, "wrong failed query count")
            require(gateway.metric("queries_started_total") == 14, "wrong attempted query count")
        g4.connections(cid, 0, seconds=5)
    require(report["sha256"] == hashes(files), "inputs changed during stream check")
    report.update(sessions_after=0, expected_failures=3)
    save(args.out, report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--binary", type=Path, default=g91.GATEWAY)
    parser.add_argument("--catalog", type=Path, default=fx.CATALOG)
    run(parser.parse_args())
