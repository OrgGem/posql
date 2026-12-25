#!/usr/bin/env python3
"""G7 functional, session and recovery checks, only on loopback disposable PostgreSQL."""
import argparse
from pathlib import Path
import secrets
import socket
import subprocess as sp
import tempfile
import time

import g4
import g6_lab
import g7_pg
import g7_stall
from g4 import check, connections, eventually
from g5_load import RELEASE, ROOT, fixture, hashes, metrics, save
from load import startup
from smoke import admin, lab_env, monitor, postgres, running

G6 = "22b6e86a3d5fd38b75696ad086e4bab64a502e25"
CRITERIA = "7e0c527edb626ce1980fdfceba5b42456d813642"
SALES = [*g4.PROBE[:2], "sales"]


def secure_pg(cid, pg, folder):
    ca, cert = folder/"pg", folder/"tds"
    g4.identity(ca)
    tds = g4.identity(cert)
    g4.install_pg_certs(cid, ca, cert)
    g4.tls_profile(cid, "good")
    pg = pg | dict(PGHOST=g4.HOST, POSQL_PG_CA=str(ca/"ca.pem"))
    login = dict(POSQL_USER="lab", POSQL_PASSWORD=secrets.token_hex(24))
    return pg, cert, tds, login


def client(service, *args):
    sp.run([*SALES, *args], env=lab_env() | service.client, timeout=40, check=True)


def counters(service):
    data = metrics(service.health)
    return tuple(data["posql_" + name + "_total"] for name in (
        "session_commands", "queries_started", "queries_rejected", "queries_failed", "rows"))


def checked(cid, service, case, expected):
    before = counters(service)
    client(service, case)
    connections(cid, 0)
    delta = tuple(x - y for x, y in zip(counters(service), before))
    check(delta == expected, f"{case} counters {delta}, expected {expected}")
    return delta


def mutate(service, case, step, action):
    with running([*SALES, case], service.client) as reader:
        check(startup(reader) == step, "missing client barrier " + step)
        action()
        out, _ = reader.communicate("CONTINUE\n", timeout=15)
        check(reader.returncode == 0 and out.strip() == "PASS sales " + case, case)


def functional(cid, service):
    g7_pg.fixture(cid)
    service.get("/ready")
    sessions = checked(cid, service, "sessions", (8, 5, 1, 0, 9))
    # S3 is setup, outside the exact R01–R24 counter window.
    initial = counters(service)
    before = None

    def after_set():
        nonlocal before
        eventually(lambda: counters(service)[0] == initial[0] + 1, "SET not counted")
        before = counters(service)
        check(before[1:] == initial[1:], "SET executed a data query")

    mutate(service, "reject", "NOCOUNT_ON", after_set)
    connections(cid, 0)
    rejected = tuple(x - y for x, y in zip(counters(service), before))
    check(rejected == (0, 2, 24, 0, 4), f"REJ-07 unexpected counters {rejected}")
    print("PASS REJ-07 after S3, local=0, data=2, rejected=24, failed=0, rows=4")
    client(service, "small")
    # Different commits between two statements on one authenticated session.
    mutate(service, "change", "CHANGE", lambda: admin(cid, """
        BEGIN;
        UPDATE public.customers SET customer_name='Đã đổi' WHERE customer_id=2;
        INSERT INTO public.orders VALUES (21,2,true);
        DELETE FROM public.orders WHERE order_id=40;
        COMMIT;
    """))
    g7_pg.fixture(cid)

    def revoke():
        admin(cid, "REVOKE SELECT ON public.orders FROM posql_reader;")
        service.get("/live")
        service.get("/ready", 503)

    mutate(service, "denied", "REVOKE", revoke)
    admin(cid, "GRANT SELECT ON public.orders TO posql_reader;")
    service.get("/ready")
    for count, case in [(25, "unicode"), (26, "partial")]:
        admin(cid, f"UPDATE public.customers SET customer_name=repeat('🌊',{count}) WHERE customer_id=2;")
        client(service, case)
    g7_pg.fixture(cid)
    admin(cid, """
        UPDATE public.customers SET sort_key=CASE customer_id WHEN 1 THEN -7 ELSE 0 END;
        TRUNCATE public.orders;
        INSERT INTO public.orders VALUES (-2147483648,1,NULL),(-9,1,true),(0,1,false),(2147483647,2,true);
    """)
    client(service, "sparse")
    admin(cid, "DELETE FROM public.orders WHERE customer_id<>99;")
    client(service, "boundary", "0")
    admin(cid, "INSERT INTO public.orders VALUES (50,99,NULL);")
    client(service, "boundary", "0")
    for size in (256, 1001, 2501):
        g7_pg.fixture(cid, large=True)
        if size != 2501:
            admin(cid, f"DELETE FROM public.orders WHERE order_id>{size};")
            client(service, "boundary", str(size))
    # Two complete K1 + page series, including both empty terminal pages.
    large = checked(cid, service, "large", (0, 17, 0, 0, 5004))
    for mode in ("page-check", "page-reject"):
        g4.probe(service.client, mode)
    print("PASS SES-07 JOIN-07 TYPE-07 REJ-07 LIVE-07 session changes, ordered JOIN and zero-row guards")
    return dict(sessions=sessions, rejected=rejected, large=large,
                counter_order=["local", "data", "rejected", "failed", "rows"],
                boundaries=[0, 256, 1001, 2501], sparse=True, committed_changes=True,
                revoked_on_hot_session=True, unicode_limit=True, no_partial_checkpoint=True)


def cancel(cid, service, *, disconnect=False, no_count=False, bad_ca=False):
    action = "disconnect" if disconnect else "attention"
    mode = "sales-cancel" + ("-fail" if bad_ca else "-on" if no_count else "")
    offset = service.log.stat().st_size
    with g4.held(service.client, pages=True) as read, monitor(cid) as observer:
        with running([*g4.PROBE, mode], service.client) as victim:
            check(startup(victim) == "READY_FOR_LOCK", "missing Orders lock barrier")
            connections(cid, 2)
            if bad_ca:
                g4.tls_profile(cid, "badca")
            check(observer("BEGIN; LOCK TABLE ONLY public.orders IN ACCESS EXCLUSIVE MODE; SELECT 1;")
                  == "1", "cannot lock Orders")
            g4.send(victim, "CONTINUE")
            check(startup(victim) == "READY_FOR_BLOCKED", "missing query barrier")
            eventually(lambda: observer("""
                SELECT count(*) FROM pg_locks a JOIN pg_locks b USING(pid)
                WHERE a.relation='public.customers'::regclass AND a.mode='AccessShareLock'
                  AND a.granted AND b.relation='public.orders'::regclass
                  AND b.mode='AccessShareLock' AND NOT b.granted
                  AND pg_backend_pid()=ANY(pg_blocking_pids(a.pid));
            """) == "1", "Orders not blocked after locking Customers", seconds=2)
            read()
            start = time.monotonic()
            if disconnect:
                victim.kill()
                victim.wait(timeout=2)
            else:
                g4.send(victim, "CONTINUE")
                check(startup(victim) == "READY_FOR_CANCELLED", "missing cancellation barrier")
            connections(cid, 1, seconds=7 if bad_ca else 3)
            check(observer("""
                SELECT count(*) FROM pg_locks WHERE pid <> pg_backend_pid()
                AND relation IN ('public.customers'::regclass,'public.orders'::regclass)
                AND mode='AccessShareLock';
            """) == "0", "victim still holds a lock")
            elapsed = time.monotonic() - start
            check(elapsed <= 7 if bad_ca else elapsed < 3, "cancel deadline")
            check(observer("ROLLBACK; SELECT 1;") == "1", "rollback lock")
            if not disconnect:
                g4.send(victim, "CONTINUE")
                check(victim.wait(timeout=5) == 0, "SqlClient cancel")
            expected = f"pg_cancel_sent={str(not bad_ca).lower()} cause={action}"
            eventually(lambda: expected in service.log.read_text()[offset:], "unexpected PG cancel channel")
        read()
    connections(cid, 0)
    if bad_ca:
        service.get("/ready", 503)
        service.get("/live")
        g4.probe(service.client, "login-fail")
        g4.tls_profile(cid, "good")
        service.get("/ready")
    print(f"PASS CAN-07 Orders lock, {action}, NOCOUNT={no_count}, bad_ca={bad_ca}, {elapsed:.3f}s")
    return dict(action=action, no_count=no_count, bad_ca=bad_ca, cleanup_ms=1000*elapsed)


def recover(cid, old, new):
    # Stop issuing sales commands. The standby uses its own Customers-only role.
    fixture(cid, 256)
    old.get("/ready")
    g4.probe(old.client, "read256")
    connections(cid, 0)
    with g4.held(new.client) as read:
        connections(cid, 1)
        start = time.monotonic()
        new.process.terminate()
        eventually(lambda: new.metric("draining") == 1, "no SIGTERM drain")
        new.get("/ready", 503)
        with socket.socket() as sock:
            sock.settimeout(1)
            check(sock.connect_ex((g4.HOST, int(new.client["POSQL_PORT"]))) != 0, "still accepting")
        refused = time.monotonic()
        read()
        before = old.metric("rows_total")
        g4.probe(old.client, "read256")
        verified = time.monotonic()
        check(verified - start <= 10 and old.metric("rows_total") - before == 256,
              "recovery deadline or row count")
    check(new.process.wait(timeout=12) == 0, "drain failed")
    drained = time.monotonic()
    check(drained - start <= 10, "drain exceeded deadline")
    connections(cid, 0)
    fixture(cid, 2501)
    queries = old.metric("queries_started_total")
    g6_lab.client(old, "restore")
    check(old.metric("rows_total") - before == 256 + 2501
          and old.metric("queries_started_total") - queries == 11, "wrong G6 RPC walk")
    rejected = old.metric("queries_rejected_total")
    client(old, "legacy")
    check(old.metric("queries_rejected_total") - rejected == 11
          and old.metric("queries_started_total") - queries == 11, "unexpected G6 sales execution")
    connections(cid, 0, seconds=5)
    check(old.metric("sessions_active") == 0 and admin(cid, """
        SELECT count(*) FROM pg_locks JOIN pg_stat_activity USING(pid)
        WHERE usename IN ('posql_reader','posql_candidate');
    """) == "0", "sessions or locks remain")
    result = dict(refused_ms=1000*(refused-start), restored_ms=1000*(verified-start),
                  drained_ms=1000*(drained-start), pages=11, rows=2501,
                  rejected=11, sessions_after=0, locks_after=0)
    print("PASS BACK-07", result)
    return result


def verify_profiles(cid, pg, folder, login, binary):
    for invalid in ("", "sales", "SALES-V2"):
        failed = sp.run([binary], env=lab_env() | dict(POSQL_SQL_PROFILE=invalid),
                        capture_output=True, text=True, timeout=5)
        check(failed.returncode != 0 and "POSQL_SQL_PROFILE" in failed.stderr, "profile validation")
    for name in ("default", "customers-v1"):
        path = folder / name
        config = {} if name == "default" else dict(POSQL_SQL_PROFILE=name)
        with g4.gateway(path, pg | config, g4.identity(path), login, binary=binary) as service:
            service.get("/ready")
            g4.probe(service.client, "replay")
            checked(cid, service, "legacy", (0, 0, 11, 0, 0))
    print("PASS COMPAT-07 implicit/explicit customers-v1, no Orders, unknown profile refused")


def run(base, candidate):
    files = dict(g7=candidate, client=SALES[1])
    if base:
        files["g6"] = base
    digest = hashes(files)
    check(digest.get("g6") != digest["g7"], "expected different binaries")
    revision = sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    result = dict(revision=revision, criteria=CRITERIA, sha256=digest, quick=not base)
    if base:
        result.update(baseline=G6, pg=g7_pg.run())
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = secure_pg(cid, pg, folder)
        verify_profiles(cid, pg, folder, login, candidate)
        result.update(legacy_profiles=2, legacy_rejected_each=11, invalid_profiles=3)
        sales = pg | dict(POSQL_SQL_PROFILE="sales-v2")
        with g4.gateway(cert, sales, tds, login, binary=candidate) as new:
            new.get("/live")
            new.get("/ready", 503)
            result["sqlclient"] = functional(cid, new)
            with g4.held(new.client) as first, g4.held(new.client) as second:
                connections(cid, 2)
                new.get("/ready", 503)
                rejected = new.metric("sessions_rejected_total")
                g4.probe(new.client, "capacity")
                check(new.metric("sessions_rejected_total") > rejected, "missing capacity rejection")
                first()
                second()
            connections(cid, 0)
            new.get("/ready")
            result.update(missing_orders_503=True, capacity=2)
            if base:
                result["cancel"] = [cancel(cid, new, disconnect=lost, no_count=flag)
                                    for flag in (False, True) for lost in (False, True)]
                result["cancel"].append(cancel(cid, new, bad_ca=True))
                result["stall_ms"] = g7_stall.run(cid, pg, new)
                password = secrets.token_hex(24)
                admin(cid, f"""
                    CREATE ROLE posql_candidate LOGIN PASSWORD '{password}';
                    GRANT USAGE ON SCHEMA public TO posql_candidate;
                    GRANT SELECT ON public.customers TO posql_candidate;
                """)
                standby = pg | dict(PGUSER="posql_candidate", PGPASSWORD=password)
                path = folder/"standby"
                with g4.gateway(path, standby, g4.identity(path), login, binary=base) as old:
                    result["rollback"] = recover(cid, old, new)
    check(digest == hashes(files), "binary changed during functional checks")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    choice = parser.add_mutually_exclusive_group(required=True)
    choice.add_argument("--g6", type=Path)
    choice.add_argument("--quick", action="store_true", help="profile and SqlClient smoke checks only")
    parser.add_argument("--candidate", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    if args.g6 and not args.out:
        parser.error("--out is required for a full run")
    check(not args.out or not args.out.exists(), "output exists")
    data = run(args.g6, args.candidate or (g4.BINARY if args.quick else RELEASE/"posql-server"))
    if args.out:
        save(args.out, data)
