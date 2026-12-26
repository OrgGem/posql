#!/usr/bin/env python3
"""Additional SQLBatch/RPC semantic boundaries on disposable PostgreSQL."""
import argparse
from pathlib import Path
import tempfile

import fixture95 as fx
from g95 import g91, g92, g4, g7_lab, hashes, require, save
from smoke import admin, postgres

SCRIPT = g91.TEDIOUS.with_name("guards95.mjs")


def run(args):
    require(not args.out.exists(), "use a new evidence path")
    report = {"sha256": hashes(dict(gateway=args.binary, script=SCRIPT, catalog=fx.CATALOG))}
    with postgres() as (cid, pg), tempfile.TemporaryDirectory() as tmp:
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(fx.CATALOG))
        with g4.gateway(cert, pg, tds, login, binary=args.binary) as service:
            def check(mode):
                keys = ["queries_started_total", "queries_rejected_total", "queries_failed_total"]
                before = [service.metric(k) for k in keys]
                [result] = g92.execute(cid, service.client, ["node", SCRIPT, mode])
                delta = [service.metric(k) - v for k, v in zip(keys, before)]
                failure = int(mode == "cardinality")
                require(delta == [len(result["observed"]) + failure, len(result["rejected"]), failure],
                        f"wrong query accounting {mode} {delta}")
                service.get("/ready")
                report[mode] = dict(result, counters=delta)

            check("predicates")
            if args.stage >= 2:
                check("cardinality")
            if args.stage >= 3:
                check("cte")
            g4.connections(cid, 0, seconds=5)
    save(args.out, report)
    print("PASS G9.5 scoped boundaries and rejection before PG")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, default=g91.GATEWAY)
    cli.add_argument("--out", type=Path, required=True)
    cli.add_argument("--stage", type=int, choices=range(1,7), default=6)
    run(cli.parse_args())
