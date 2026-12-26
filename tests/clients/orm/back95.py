#!/usr/bin/env python3
"""BACK-95. Drain v5 and replay 324 reads on the pinned v4 gateway and the unchanged seven-table PG."""
import argparse
import hashlib
from pathlib import Path
import subprocess as sp
import tempfile

import back94
import fixture94
import fixture95 as fx
import g92
import g94
from back94 import drain, drained
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, lab_env, postgres

RELEASE94 = "0c4735c69e59d3be74302eb3c65b1b2a1ffc14ad0cc73ea13da325e4f16d3019"


def snapshot(cid, small):
    # Include postmaster start, database, OIDs and ordered contents of all seven tables.
    base = back94.snapshot(cid, small)
    extra = admin(cid, """SELECT 'public.shipments'::regclass::oid, count(*),
                          jsonb_agg(s ORDER BY shipment_id) FROM public.shipments s;""")
    require(int(extra.split("|", 2)[1]) == (0 if small else 5), "changed shipment count")
    return hashlib.sha256((base + extra).encode()).hexdigest()


def run(args):
    require(not args.out.exists(), "use a fresh report path")
    files = g92.FILES | dict(gateway=args.binary, old=args.old, v4=fixture94.CATALOG, v5=fx.CATALOG,
                             runner=Path(__file__), helpers=Path(back94.__file__), fixture95=Path(fx.__file__),
                             shipments=fx.DDL, tedious94=g94.TEDIOUS, orders=fixture94.DDL)
    report = dict(sha256=hashes(files), runs=[], revision=sp.check_output(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip())
    require(report["sha256"]["old"] == RELEASE94, "wrong G9.4 gateway")
    for small in (True, False):
        with postgres() as (cid, pg), tempfile.TemporaryDirectory() as temp:
            pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(temp))
            fx.install(cid, small=small)
            pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(fx.CATALOG))
            snapshots = [snapshot(cid, small)]
            size = 3 if small else 9
            with g4.gateway(cert, pg, tds, login, binary=args.binary) as service:
                service.get("/ready")
                drain(cid, service, pg["PGDATABASE"], size)
            snapshots.append(snapshot(cid, small))
            settings = lab_env() | pg | tds | login | dict(POSQL_MODE="staging", POSQL_BIND=g4.HOST, POSQL_PORT="0")
            failed = sp.run([args.old], env=settings, timeout=12, capture_output=True)
            require(failed.returncode == 1 and not failed.stdout and b"Invalid catalog" in failed.stderr,
                    "G9.4 failed to reject format 5 at startup")
            drained(cid)
            snapshots.append(snapshot(cid, small))
            pg["POSQL_CATALOG_FILE"] = str(fixture94.CATALOG)
            with g4.gateway(cert, pg, tds, login, binary=args.old) as service:
                service.get("/ready")
                client = service.client | {"TZ": "UTC"}
                results = g94.previous(cid, client, small)
                if not small:
                    reads = g94.relational(cid, client, fixture94.inventory(), Path(temp) / "orders.json", False)
                    for mode in g92.CLIENTS:
                        results[mode].extend(reads[mode])
                service.get("/ready")
                service.process.terminate()
                require(service.process.wait(timeout=12) == 0, "unclean G9.4 shutdown")
            drained(cid)
            snapshots.append(snapshot(cid, small))
            require(len(set(snapshots)) == 1, "data, OID or database changed")
            count = sum(map(len, results.values()))
            require(count == (30 if small else 294), "incomplete rollback matrix")
            report["runs"].append(dict(customers=size, snapshots=snapshots, rejected_format5=True,
                                       drained_rows=size, ready_while_draining=503, refused_new=True,
                                       sessions_after=0, reads=count, clients=results))
    require(report["sha256"] == hashes(files), "input changed during BACK-95")
    save(args.out, report)
    print("PASS BACK-95, two unchanged databases, 324 reads on G9.4")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--old", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
