#!/usr/bin/env python3
"""BACK-96. Drain v6 and replay 420 reads + 16 CTE on the pinned v5 gateway and the unchanged seven-table PG."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess as sp
import tempfile

import back94
import back95
import fixture94
import fixture95 as fx
import g92
import g94
import g95
import g96
from back94 import drain, drained
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, lab_env, postgres

RELEASE95 = "33f469cddbcce3fa9c9e24ece900e3b89da334f90e4314ed2550d22a50bd2661"


def snapshot(cid, small):
    # Check startup, DB, OIDs and rows as in G9.5. Include PG role grants and physical column declarations.
    base = back95.snapshot(cid, small)
    descriptor = admin(cid, """SELECT n.nspname, c.relname, c.relowner, c.relacl, a.attnum, a.attname,
                         a.atttypid, a.atttypmod, a.attnotnull, a.attcollation, a.attacl
                       FROM pg_class c JOIN pg_namespace n ON c.relnamespace=n.oid
                       JOIN pg_attribute a ON a.attrelid=c.oid
                       WHERE n.nspname='public' AND c.relkind='r' AND a.attnum>0 AND NOT a.attisdropped
                       ORDER BY c.oid,a.attnum;
                       SELECT conrelid, conname, pg_get_constraintdef(oid), convalidated FROM pg_constraint
                       WHERE connamespace='public'::regnamespace ORDER BY conrelid, conname;
                       SELECT rolname, rolsuper, rolinherit, rolcreatedb, rolcreaterole FROM pg_roles
                       WHERE rolname='posql_reader';""")
    framed = json.dumps([base, descriptor], separators=(",", ":")).encode()
    return hashlib.sha256(framed).hexdigest()


def run(args):
    require(not args.out.exists(), "use a fresh report path")
    files = g92.FILES | dict(gateway=args.binary, old=args.old, v5=fx.CATALOG, v6=g96.CATALOG,
                             helpers95=Path(back95.__file__), runner96=Path(g96.__file__), tedious95=g95.TEDIOUS,
                             runner=Path(__file__), helpers=Path(back94.__file__), fixture95=Path(fx.__file__),
                             shipments=fx.DDL, tedious94=g94.TEDIOUS, orders=fixture94.DDL)
    report = dict(sha256=hashes(files), runs=[], revision=sp.check_output(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip())
    require(report["sha256"]["old"] == RELEASE95, "wrong G9.5 gateway")
    for small in (True, False):
        with postgres() as (cid, pg), tempfile.TemporaryDirectory() as temp:
            pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(temp))
            fx.install(cid, small=small)
            pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(g96.CATALOG))
            snapshots = [snapshot(cid, small)]
            size = 3 if small else 9
            with g4.gateway(cert, pg, tds, login, binary=args.binary) as service:
                service.get("/ready")
                drain(cid, service, pg["PGDATABASE"], size)
            snapshots.append(snapshot(cid, small))
            settings = lab_env() | pg | tds | login | dict(POSQL_MODE="staging", POSQL_BIND=g4.HOST, POSQL_PORT="0")
            failed = sp.run([args.old], env=settings, timeout=12, capture_output=True)
            require(failed.returncode == 1 and not failed.stdout and b"Invalid catalog" in failed.stderr,
                    "G9.5 failed to reject format 6 at startup")
            drained(cid)
            snapshots.append(snapshot(cid, small))
            pg["POSQL_CATALOG_FILE"] = str(fx.CATALOG)
            with g4.gateway(cert, pg, tds, login, binary=args.old) as service:
                service.get("/ready")
                client = service.client | {"TZ": "UTC"}
                results = {mode: [] for mode in g92.CLIENTS}
                cte = g96.previous(cid, client, small, Path(temp) / "inputs.json", results) or {}
                cte_count = sum(map(len, cte.values()))
                require(cte_count == (0 if small else 16), "incomplete CTE replay")
                service.get("/ready")
                service.process.terminate()
                require(service.process.wait(timeout=12) == 0, "unclean G9.5 shutdown")
            drained(cid)
            snapshots.append(snapshot(cid, small))
            require(len(set(snapshots)) == 1, "data, OID or database changed")
            count = sum(map(len, results.values()))
            require(count == (30 if small else 390), "incomplete rollback matrix")
            report["runs"].append(dict(customers=size, snapshots=snapshots, rejected_format6=True,
                                       drained_rows=size, ready_while_draining=503, refused_new=True,
                                       sessions_after=0, reads=count, clients=results, cte=cte, cte_reads=cte_count))
    require(report["sha256"] == hashes(files), "input changed during BACK-96")
    save(args.out, report)
    print("PASS BACK-96, two unchanged databases, 420 reads + 16 CTE on G9.5")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--old", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
