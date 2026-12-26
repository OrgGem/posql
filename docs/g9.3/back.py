#!/usr/bin/env python3
"""BACK-93. Run against a clean candidate and a pinned G9.2 binary in a disposable TLS lab."""
import argparse
import hashlib
import json
from pathlib import Path
import socket
import subprocess as sp
import sys
import tempfile

ROOT = Path.cwd()
sys.path.insert(0, str(ROOT / "tests/clients/orm"))
import g93 as lab
import reload as live
from g93 import admin, fx, g4, g7_lab, g91, g92, hashes, lab_env, postgres, require, save


def revision():
    require(not sp.check_output(["git", "status", "--porcelain"]), "dirty candidate")
    return sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip()


def snapshot(cid, database, size):
    # Include postmaster start, database and relation OIDs and all fixture data.
    observed = admin(cid, f"""\\connect {database}
        SELECT pg_postmaster_start_time(), oid FROM pg_database WHERE datname=current_database();
        SELECT 'public.customers'::regclass::oid,count(*),jsonb_agg(c ORDER BY customer_id) FROM public.customers c;
        SELECT 'public.regions'::regclass::oid,count(*),jsonb_agg(r ORDER BY region_id) FROM public.regions r;
        SELECT 'public.products'::regclass::oid,count(*),jsonb_agg(p ORDER BY product_id) FROM public.products p;
    """)
    counts = [int(line.split('|', 2)[1]) for line in observed.splitlines()[1:]]
    require(counts == [size, 2, 6], "unexpected fixture")
    return hashlib.sha256(observed.encode()).hexdigest()


def drained(cid):
    g4.connections(cid, 0, seconds=5)
    require(admin(cid, """
        SELECT count(*) FROM pg_stat_activity a LEFT JOIN pg_locks l USING(pid)
        WHERE a.usename IN ('posql_reader','posql_candidate');
    """) == "0", "gateway backend still present")


def drain(cid, service, database, size):
    expected = dict(labels=["Id"], rows=[[i] for i in range(1, size+1)])
    with live.session(service) as reader, g4.monitor(cid) as lock, g4.monitor(cid) as observe:
        g4.connections(cid, 1)
        require(lock(f"\\connect {database}\nBEGIN; LOCK TABLE public.customers IN ACCESS EXCLUSIVE MODE; SELECT 1;")
                == "1", "missing lock")
        try:
            reader.send("old")
            g4.eventually(lambda: observe(live.WAITING + ";") == "1", "no active read")
            service.process.terminate()
            g4.eventually(lambda: service.metric("draining") == 1, "drain not started")
            service.get("/ready", 503)
            try:
                with socket.create_connection((g4.HOST, int(service.client["POSQL_PORT"])), timeout=2):
                    raise RuntimeError("new connection accepted while draining")
            except ConnectionRefusedError:
                pass
        finally:
            require(lock("ROLLBACK; SELECT 1;") == "1", "lock release")
        reader.expect(expected)
        reader.expect("closed")
    require(service.process.wait(timeout=12) == 0 and "drain deadline reached" not in service.log.read_text(),
            "unclean G9.3 exit")
    drained(cid)


def historical(cid, client, size, results):
    first = size == 3
    cases = json.loads(g91.CASES.read_text()) if first else g92.inventory()["cases"]
    for mode in g92.CLIENTS:
        if first:
            cmd = ["node", g91.TEDIOUS, "current"] if mode == "tedious" else g91.dotnet(mode)
        else:
            cmd = (["node", g92.TEDIOUS, g92.CASES, "matrix"] if mode == "tedious"
                   else ["dotnet", g91.CLIENT, "g92", mode, g92.CASES])
        reads = g92.execute(cid, client, cmd)
        if first and mode == "tedious":
            extra = reads.pop()
            require(extra["code"] == "Regions" and extra["metadata"], "missing Regions")
        for row, case in zip(reads, cases, strict=True):
            keys = ["code", "args"] if first else ["id"]
            require(all(row[k] == case[k] for k in keys) and row["metadata"] and "error" not in row
                    and row["verifiedRows"] == len(case["rows"]), "old matrix mismatch")
        results[mode].extend(reads)


def rollback(cid, pg, cert, tds, login, baseline, size, results):
    db = pg["PGDATABASE"]
    start = snapshot(cid, db, size)
    with g4.gateway(cert, pg, tds, login, binary=g91.GATEWAY) as current:
        current.get("/ready")
        reads = g92.execute(cid, current.client | {"TZ": "UTC"}, ["node", lab.TEDIOUS, fx.CASES, "matrix"])
        for row, case in zip(reads, fx.inventory()["cases"], strict=True):
            require(row["id"] == case["id"] and row["metadata"] and row["verifiedRows"] == len(case["rows"]),
                    "products read failed")
        drain(cid, current, db, size)
    after_stop = snapshot(cid, db, size)
    settings = lab_env() | pg | tds | login | dict(POSQL_MODE="staging", POSQL_BIND=g4.HOST, POSQL_PORT="0")
    failed = sp.run([baseline], env=settings, timeout=12, capture_output=True)
    require(failed.returncode == 1 and not failed.stdout and b"Invalid catalog" in failed.stderr,
            "G9.2 did not reject format 3 before listen")
    drained(cid)
    previous = pg | dict(POSQL_CATALOG_FILE=str(g92.CATALOG))
    with g4.gateway(cert, previous, tds, login, binary=baseline) as old:
        old.get("/ready")
        historical(cid, old.client, size, results)
        old.get("/ready")
        old.process.terminate()
        require(old.process.wait(timeout=12) == 0, "unclean G9.2 exit")
    drained(cid)
    end = snapshot(cid, db, size)
    require(start == after_stop == end, "fixture or database changed")
    count = 30 if size == 3 else 54
    print("PASS BACK-93", size, "Customers, SIGTERM, format 3 rejected, format 2", count, "reads")
    return dict(customers=size, products=6, product_reads=len(reads), ready93=200, draining_ready=503,
                refused_new=True, drained_rows=size, client_closed=True, exit93=0, sessions_after_stop=0,
                rejected_format3=True, rejection="Invalid catalog", ready92=200, variants=count, exit92=0,
                snapshots=[start, after_stop, end], sessions_after=0)


def run(args):
    require(not args.out.exists(), "use a fresh report path")
    inputs = g92.FILES | dict(observer=Path(__file__), fixture=Path(fx.__file__), products=fx.DDL,
                              catalog93=fx.CATALOG, cases93=fx.CASES, tedious93=lab.TEDIOUS,
                              harness93=Path(lab.__file__), reload=Path(live.__file__), session=live.JS)
    require(hashes({"old": args.baseline})["old"] == lab.G92_HASH, "expected pinned G9.2 gateway")
    report = dict(revision=revision(), dirty=False, started_utc=lab.utc(), sha256=hashes(inputs),
                  baseline_sha256=lab.G92_HASH, clients={mode: [] for mode in g92.CLIENTS}, runs=[], tls=True)
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        report["postgres"] = admin(cid, "SHOW server_version")
        g91.declare_schema(cid)
        fx.products(cid)
        # R01–03 need 3 customers. R04–06 need 9. Prepare both before the first TDS connection.
        admin(cid, "CREATE DATABASE fixture3 TEMPLATE postgres")
        g92.extend_fixture(cid, g92.inventory())
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(fx.CATALOG), POSQL_PROFILE="1")
        for db, size in [("fixture3", 3), ("postgres", 9)]:
            result = rollback(cid, pg | dict(PGDATABASE=db), cert, tds, login, args.baseline, size, report["clients"])
            report["runs"].append(result)
    require(all(len(rows) == 28 for rows in report["clients"].values()), "incomplete matrix")
    require(revision() == report["revision"] and hashes(inputs) == report["sha256"]
            and hashes({"old": args.baseline})["old"] == lab.G92_HASH, "changed input")
    report.update(variants=84, rejected_format3=True, sessions_after=0, finished_utc=lab.utc())
    save(args.out, report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
