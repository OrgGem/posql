#!/usr/bin/env python3
"""G6 functional checks and gateway recovery in a disposable, two-hop TLS lab."""
import argparse
from pathlib import Path
import secrets
import socket
import subprocess as sp
import tempfile
import time

import g4
import g6_pg
from g5_load import RELEASE, ROOT, fixture, hashes, require, save
from g6_load import G5, CRITERIA
from smoke import admin, lab_env, postgres, query_counters, running

CLIENT = [*g4.PROBE[:2], "pages"]


def client(service, *args):
    sp.run([*CLIENT, *args], env=lab_env() | service.client, timeout=150, check=True)


def check_pages(cid, old, new):
    fixture(cid, 2501)
    client(old, "baseline")
    client(new, "literal")
    client(new, "matrix")
    g4.probe(new.client, "page-check")
    rows = new.metric("rows_total")
    before, refused = query_counters(new.health)
    g4.probe(new.client, "page-reject")
    after, total = query_counters(new.health)
    # This probe intentionally includes one valid RPC on each side of the rejected group.
    require(after - before == 2 and total - refused == 22 and new.metric("rows_total") - rows == 3,
            "unexpected executor calls in REJ-06")
    print(f"PASS REJ-06 rejected={total-refused} only two controls executed")
    admin(cid, "UPDATE public.customers SET customer_name=repeat('🌊',26) WHERE customer_id=4;")
    g4.probe(new.client, "page-fault")
    for size in (0, 256, 512, 1001):
        fixture(cid, size)
        client(new, "boundary", str(size))
    for mode in ("page-overflow", "page-no-top"):
        g4.probe(new.client, mode)
    admin(cid, """
        TRUNCATE public.customers;
        INSERT INTO public.customers SELECT i, 'customer-' || i, i
        FROM unnest(ARRAY[-2147483648,-7,0,4,9,2147483647]::int[]) i;
    """)
    client(new, "sparse")
    fixture(cid, 7)
    admin(cid, "DELETE FROM public.customers WHERE customer_id IN (2,4,6);")
    with running([*CLIENT, "live"], new.client) as reader:
        require(reader.stdout.readline().strip() == "CHANGE", "first live page failed")
        g4.connections(cid, 1, candidate=1)
        admin(cid, """
            BEGIN;
            INSERT INTO public.customers VALUES (2,'Huế',2),(4,'customer-4',4);
            UPDATE public.customers SET customer_name='Đã đổi' WHERE customer_id=5;
            DELETE FROM public.customers WHERE customer_id=7;
            COMMIT;
        """)
        out, _ = reader.communicate("CONTINUE\n", timeout=20)
        require(reader.returncode == 0 and out.strip() == "PASS pages live", "stale second page")
    g4.connections(cid, 0)
    print("PASS LIVE-06 independent commits observed through SqlClient")
    return dict(rejected=total-refused, rejected_executed=0, sizes=[1, 16, 255, 256, 257, 1000],
                rows=2501, directions=["ASC", "DESC"], changed_size=True, reopened=True,
                concurrent=True, edge_keys=True, empty=True, partial_error=True, live=True)


def recover(cid, old, new):
    fixture(cid, 256)
    g4.probe(new.client, "read256")
    g4.connections(cid, 0)
    # No more TOP parameter commands after this point. Keep one existing session
    # during SIGTERM and measure restoration separately from client shutdown.
    with g4.held(new.client) as read:
        g4.connections(cid, 1, candidate=1)
        start = time.monotonic()
        new.process.terminate()
        g4.eventually(lambda: new.metric("draining") == 1, "no SIGTERM drain")
        new.get("/ready", 503)
        with socket.socket() as sock:
            sock.settimeout(1)
            require(sock.connect_ex((g4.HOST, int(new.client["POSQL_PORT"]))) != 0, "still accepting")
        refused = time.monotonic()
        read()
        before = old.metric("rows_total")
        g4.probe(old.client, "read256")
        verified = time.monotonic()
        require(old.metric("rows_total") - before == 256, "recovery sample count")
    require(new.process.wait(timeout=12) == 0, "drain failed")
    drained = time.monotonic()
    require(drained - start <= 10, "drain exceeded deadline")
    g4.connections(cid, 0)
    fixture(cid, 2501)
    queries, _ = query_counters(old.health)
    client(old, "literal")
    g4.connections(cid, 0)
    require(old.metric("rows_total") - before == 256 + 2501
            and query_counters(old.health)[0] - queries == 11, "wrong rollback walk")
    require(old.metric("sessions_active") == 0, "G5 still active")
    require(admin(cid, """SELECT count(*) FROM pg_locks l JOIN pg_stat_activity a USING (pid)
            WHERE a.usename IN ('posql_reader','posql_candidate');""") == "0", "locks remain")
    report = dict(refused_ms=1000*(refused-start), restored_ms=1000*(verified-start),
                  drained_ms=1000*(drained-start), pages=11, rows=2501, sessions_after=0)
    print("PASS BACK-06", report)
    return report


def run(base, candidate):
    files = dict(g5=base, g6=candidate, client=CLIENT[1])
    digest = hashes(files)
    require(digest["g5"] != digest["g6"], "expected different binaries")
    revision = sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    backend = g6_pg.run()
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        ca, first, second = folder/"pg", folder/"base", folder/"candidate"
        g4.identity(ca)
        original, current = g4.identity(first), g4.identity(second)
        g4.install_pg_certs(cid, ca, second)
        g4.tls_profile(cid, "good")
        secure = pg | dict(PGHOST=g4.HOST, POSQL_PG_CA=str(ca/"ca.pem"))
        password = secrets.token_hex(24)
        admin(cid, f"""
            CREATE ROLE posql_candidate LOGIN PASSWORD '{password}';
            GRANT USAGE ON SCHEMA public TO posql_candidate;
            GRANT SELECT ON public.customers TO posql_candidate;
        """)
        alternate = secure | dict(PGUSER="posql_candidate", PGPASSWORD=password)
        login = dict(POSQL_USER="lab", POSQL_PASSWORD=secrets.token_hex(24))
        with g4.gateway(first, secure, original, login, binary=base) as old, g4.gateway(
                second, alternate, current, login, binary=candidate) as new:
            old.get("/ready")
            new.get("/ready")
            pages = check_pages(cid, old, new)
            rollback = recover(cid, old, new)
    require(digest == hashes(files), "binaries changed")
    return dict(baseline=G5, revision=revision, criteria=CRITERIA, sha256=digest,
                pg=backend, pages=pages, rollback=rollback)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--g5", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, default=RELEASE/"posql-server")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    require(not args.out.exists(), "output exists")
    save(args.out, run(args.g5, args.candidate))
