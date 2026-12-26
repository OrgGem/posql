#!/usr/bin/env python3
"""Additional SQLBatch/RPC semantic boundaries on disposable PostgreSQL."""
import argparse
from pathlib import Path
import tempfile

from g94 import fx, g91, g92, g4, g7_lab, hashes, require, save
from smoke import admin, postgres

SCRIPT = g91.TEDIOUS.with_name("guards94.mjs")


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
                failure = int(mode in ("SUM", "AVG"))
                require(delta == [len(result["observed"]) + failure, len(result["rejected"]), failure],
                        f"wrong query accounting {mode} {delta}")
                service.get("/ready")
                report[mode] = dict(result, counters=delta)

            check("standard")
            admin(cid, """
                UPDATE public.products SET label='same' WHERE product_id IN (1,2);
                UPDATE public.order_lines SET quantity=-line_no WHERE order_id=101;
                INSERT INTO public.payments
                SELECT i+108,CASE WHEN i<=20000 THEN 105 ELSE 106 END,
                       CASE WHEN i=1 THEN .01 WHEN i=20001 THEN -.01 ELSE 0 END
                FROM generate_series(1,40000) s(i);
            """)
            check("edges")
            admin(cid, """UPDATE public.order_lines SET quantity=
                         CASE WHEN line_no=1 THEN 2147483647 ELSE 1 END WHERE order_id=101""")
            check("SUM")
            check("AVG")
    save(args.out, report)
    print("PASS G9.4 relational boundaries and rejection before PG")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, default=g91.GATEWAY)
    cli.add_argument("--out", type=Path, required=True)
    run(cli.parse_args())
