#!/usr/bin/env python3
"""Roll back the *gateway* on an unchanged PG, on both G9.4 datasets."""
import argparse
import hashlib
from pathlib import Path
import subprocess as sp
import sys
import tempfile

import g94
from g94 import fx, fixture93, g91, g4, g7_lab, hashes, require, save, previous
from smoke import admin, postgres, lab_env

# Reuse the previous milestone's real SIGTERM/lock/TDS reader and drain checks.
sys.path.append(str(g91.ROOT / "docs/g9.3"))
from back import drain, drained


def snapshot(cid, small):
    sql = "SELECT pg_postmaster_start_time(), oid FROM pg_database WHERE datname=current_database();"
    for table, keys in (("customers", "customer_id"), ("regions", "region_id"),
                        ("products", "product_id"), ("orders", "order_id"),
                        ("order_lines", "order_id,line_no"), ("payments", "payment_id")):
        sql += f"""SELECT 'public.{table}'::regclass::oid,count(*),jsonb_agg(t ORDER BY {keys})
                   FROM public.{table} t;"""
    text = admin(cid, sql)
    counts = [int(row.split("|", 2)[1]) for row in text.splitlines()[1:]]
    require(counts == ([3,2,6,0,0,0] if small else [9,2,6,6,7,8]), "incorrect database")
    return hashlib.sha256(text.encode()).hexdigest()


def run(args):
    require(not args.out.exists(), "use new output")
    files = dict(gateway=args.binary, baseline=args.baseline, v3=fixture93.CATALOG, v4=fx.CATALOG)
    report = dict(sha256=hashes(files), runs=[], revision=sp.check_output(
        ["git","rev-parse","HEAD"], text=True).strip())
    require(report["sha256"]["baseline"] == g94.RELEASE93, "wrong G9.3 release")
    for small in (True, False):
        with postgres() as (cid, pg), tempfile.TemporaryDirectory() as temp:
            pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(temp))
            fx.install(cid, small=small)
            pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(fx.CATALOG))
            start = snapshot(cid,small)
            size = 3 if small else 9
            with g4.gateway(cert, pg, tds, login, binary=args.binary) as service:
                service.get("/ready")
                drain(cid, service, pg["PGDATABASE"], size)
            after = snapshot(cid,small)
            settings = lab_env() | pg | tds | login | dict(POSQL_MODE="staging", POSQL_BIND=g4.HOST, POSQL_PORT="0")
            failed = sp.run([args.baseline], env=settings, timeout=12, capture_output=True)
            require(failed.returncode == 1 and not failed.stdout and b"Invalid catalog" in failed.stderr,
                    "G9.3 started on format 4")
            drained(cid)
            pg["POSQL_CATALOG_FILE"] = str(fixture93.CATALOG)
            with g4.gateway(cert, pg, tds, login, binary=args.baseline) as service:
                service.get("/ready")
                results = previous(cid,service.client | {"TZ":"UTC"},small)
                service.process.terminate()
                require(service.process.wait(timeout=12) == 0,"unclean baseline exit")
            drained(cid)
            end = snapshot(cid, small)
            require(start == after == end, "data, OID or database changed")
            reads = sum(map(len, results.values()))
            require(reads == (30 if small else 150), "missing rollback clients")
            report["runs"].append(dict(customers=size,snapshots=[start,after,end], rejected_format4=True,
                drained_rows=size, ready_while_draining=503, refused_new=True, sessions_after=0,
                reads=reads, clients=results))
    require(report["sha256"] == hashes(files), "binary changed during BACK-94")
    save(args.out,report)
    print("PASS BACK-94, two unchanged databases, 180 reads on G9.3")


if __name__ == "__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary",type=Path,default=g91.GATEWAY)
    cli.add_argument("--baseline",type=Path,required=True)
    cli.add_argument("--out",type=Path,required=True)
    run(cli.parse_args())
