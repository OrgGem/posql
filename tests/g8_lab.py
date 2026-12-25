#!/usr/bin/env python3
"""G8 functional checks. All endpoints and credentials belong to the disposable lab."""
import argparse
from contextlib import contextmanager
from pathlib import Path
import secrets
import socket
import subprocess as sp
import tempfile
import time

import g4
import g6_lab
import g7_lab
import g7_pg
from g5_load import RELEASE, ROOT, fixture, hashes, metrics, require, save
from load import DOTNET
from smoke import admin, lab_env, postgres

G7 = "f31d5a7104647da5bb353f3414889f4907f4f028"
CRITERIA = "d601ffd30f1efee84bd48c2fef3efdb4b839f529"
PROFILES = ("customers-v1", "sales-v2")


def counts(service, preauth, sessions):
    def matches():
        data = metrics(service.health)
        return (data["posql_preauth_active"], data["posql_sessions_active"]) == (preauth, sessions)
    g4.eventually(matches, f"expected P={preauth}, S={sessions}")


@contextmanager
def pending(service):
    # One local connection before the first message. Never target an external endpoint.
    with socket.create_connection((g4.HOST, int(service.client["POSQL_PORT"])), timeout=5) as sock:
        yield sock


def closed(sock):
    try:
        require(sock.recv(1) == b"", "unexpected reply before PRELOGIN")
    except ConnectionResetError:
        pass


def snapshot(service):
    data = metrics(service.health)
    return {key: data[f"posql_{key}_total"] for key in (
        "preauth_rejected", "peer_limit_rejected", "cooldown_rejected", "peer_evictions",
        "prelogin_timeouts", "login_timeouts", "sessions_rejected", "login_failures",
        "preauth_reserved_rejected", "login_cooldown_rejected")}


def difference(service, start):
    return {k: v-start[k] for k, v in snapshot(service).items()}


def expect_delta(service, start, **expected):
    end = snapshot(service)
    delta = {key: end[key] - value for key, value in start.items() if end[key] != value}
    require(delta == expected, f"admission counters: {delta} vs {expected}")


def admission(cid, service):
    service.get("/ready")
    require(service.metric("max_preauth") == service.metric("max_sessions") == 2,
            "unexpected limits")
    start = snapshot(service)
    with pending(service):
        counts(service, 1, 0)
        g4.connections(cid, 0)
        service.get("/ready")
        with g4.held(service.client) as read:
            counts(service, 1, 1)
            service.get("/ready")
            with pending(service):
                counts(service, 2, 1)
                service.get("/ready", 503)
                service.get("/live")
                with pending(service) as refused:
                    closed(refused)
                g4.connections(cid, 1)
                read()
    counts(service, 0, 0)
    expect_delta(service, start, preauth_rejected=1)
    # An authenticated client at capacity must see 50002, not a transport failure.
    with g4.held(service.client) as first, g4.held(service.client) as second:
        counts(service, 0, 2)
        service.get("/ready", 503)
        g4.probe(service.client, "session-full")
        counts(service, 0, 2)
        g4.connections(cid, 2)
        first()
        second()
    counts(service, 0, 0)
    service.get("/ready")
    started = time.monotonic()
    with pending(service) as waiting:
        counts(service, 1, 0)
        closed(waiting)
    elapsed = time.monotonic() - started
    require(2.9 <= elapsed < 5, "unexpected first message deadline")
    counts(service, 0, 0)
    g4.connections(cid, 0)
    expect_delta(service, start, preauth_rejected=1, sessions_rejected=1, prelogin_timeouts=1)
    service.get("/ready")
    return dict(deadline_ms=elapsed*1000, counters=difference(service, start), at_capacity=50002)


def shared_ip(cid, service):
    start = snapshot(service)
    with pending(service):
        counts(service, 1, 0)
        with pending(service) as refused:
            closed(refused)
        service.get("/ready")  # global capacity remains even when one peer is at its limit
        g4.connections(cid, 0)
    counts(service, 0, 0)
    expect_delta(service, start, peer_limit_rejected=1)
    with g4.held(service.client) as read:
        # A single known-negative fixture, with a one-error threshold on this process.
        g4.probe(service.client | {"POSQL_PASSWORD": "invalid-lab-fixture"}, "auth")
        counts(service, 0, 1)
        with pending(service) as refused:
            closed(refused)
        read()
        service.get("/ready")
        g4.connections(cid, 1)
        expect_delta(service, start, peer_limit_rejected=1, login_failures=1, cooldown_rejected=1)
        g4.eventually(lambda: service.metric("peer_entries") == 0, "peer expiry", seconds=5)
        with g4.held(service.client) as second:
            counts(service, 0, 2)
            second()
    counts(service, 0, 0)
    g4.connections(cid, 0)
    return difference(service, start)


def sort_check(cid, service, client):
    admin(cid, """
        TRUNCATE public.customers;
        INSERT INTO public.customers VALUES (1,NULL,NULL),(2,NULL,2),(3,NULL,2),
            (4,NULL,-1),(5,NULL,NULL),(6,NULL,0);
    """)
    before = g7_lab.counters(service)
    sp.run(["dotnet", client, "g8", "sort"], env=lab_env() | service.client, check=True, timeout=20)
    g4.connections(cid, 0)
    delta = tuple(x-y for x, y in zip(g7_lab.counters(service), before))
    require(delta == (0, 4, 0, 0, 18), "SortKey counters")
    return delta


def verify_million(env):
    raw = sp.check_output(["dotnet", DOTNET, "g8", "million"], env=lab_env() | env,
                          text=True, timeout=60).splitlines()
    require(len(raw) == 5 and raw[-1] == "PASS g8 million", "missing page validation")
    result = {}
    for line in raw[:-1]:
        tag, label, size, digest = line.split()
        require(tag == "HASH" and label not in result and int(size) > 0
                and g7_pg.MILLION_SHA256.get(label) == digest, "wrong or duplicate M page")
        result[label] = digest
    require(result == g7_pg.MILLION_SHA256, "incomplete M")
    return result


def recover(cid, old, new, sales):
    reader = g7_lab.client if sales else g6_lab.client
    old.get("/ready")
    reader(old, "first256")
    g4.connections(cid, 0)
    with g4.held(new.client) as read, pending(new) as waiting:
        counts(new, 1, 1)
        g4.connections(cid, 1)
        start = time.monotonic()
        new.process.terminate()
        g4.eventually(lambda: new.metric("draining") == 1, "no drain")
        new.get("/ready", 503)
        new.get("/live")
        with socket.socket() as sock:
            sock.settimeout(1)
            require(sock.connect_ex((g4.HOST, int(new.client["POSQL_PORT"]))) != 0, "still listening")
        refused = time.monotonic()
        closed(waiting)
        counts(new, 0, 1)
        read()
        before = old.metric("rows_total")
        reader(old, "first256")
        verified = time.monotonic()
        require(verified - start <= 10 and old.metric("rows_total")-before == 256, "recovery deadline")
    require(new.process.wait(timeout=12) == 0, "drain exit")
    drained = time.monotonic()
    require(drained - start <= 10, "drain deadline")
    g4.connections(cid, 0)
    before = g7_lab.counters(old)
    reader(old, "restore")
    if not sales:
        g7_lab.client(old, "legacy")
    g4.connections(cid, 0, seconds=5)
    delta = tuple(x-y for x, y in zip(g7_lab.counters(old), before))
    require(delta == ((0, 12, 0, 0, 2502) if sales else (0, 11, 11, 0, 2501)), "G7 walk totals")
    require(old.metric("sessions_active") == 0 and admin(cid, """
        SELECT count(*) FROM pg_locks JOIN pg_stat_activity USING (pid)
        WHERE usename IN ('posql_reader','posql_candidate');
    """) == "0", "role cleanup")
    return dict(refused_ms=(refused-start)*1000, restored_ms=(verified-start)*1000,
                drained_ms=(drained-start)*1000, queries=delta[1], rejected=delta[2],
                verified_rows=delta[4], sessions_after=0, locks_after=0)


def run_profile(cid, pg, root, files, profile):
    sales = profile == "sales-v2"
    pg, path, cert, login = g7_lab.secure_pg(cid, pg, root)
    pg["POSQL_SQL_PROFILE"] = profile
    if sales:
        g7_pg.fixture(cid, large=True)
    else:
        fixture(cid, 2501)
    limited = pg | {"POSQL_MAX_PREAUTH": "2", "POSQL_MAX_PREAUTH_PER_IP": "1",
                    "POSQL_LOGIN_FAILURE_LIMIT": "1", "POSQL_LOGIN_COOLDOWN_SECONDS": "2"}
    with g4.gateway(path, limited, cert, login, binary=files["g8"]) as peer:
        result = dict(peer=shared_ip(cid, peer))
    private = secrets.token_hex(24)
    admin(cid, f"""
        CREATE ROLE posql_candidate LOGIN PASSWORD '{private}';
        GRANT USAGE ON SCHEMA public TO posql_candidate;
        GRANT SELECT ON ALL TABLES IN SCHEMA public TO posql_candidate;
    """)
    standby = pg | dict(PGUSER="posql_candidate", PGPASSWORD=private)
    with g4.gateway(path, pg | {"POSQL_MAX_PREAUTH": "2"}, cert, login, binary=files["g8"]) as new:
        result["admission"] = admission(cid, new)
        result["sort"] = sort_check(cid, new, files["client"])
        if "g7" not in files:
            print("PASS G8 quick admission and sorting", profile)
            return result
        if sales:
            g7_pg.million_fixture(cid)
            result["million"] = verify_million(new.client)
            g4.connections(cid, 0)
            g7_pg.fixture(cid, large=True)
        else:
            fixture(cid, 2501)
        backup = root/"backup"
        with g4.gateway(backup, standby, g4.identity(backup), login, binary=files["g7"]) as old:
            result["back"] = recover(cid, old, new, sales)
    print("PASS ADM-08 PEER-08 LIFE-08 DATA-08 BACK-08", profile, result["back"])
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    choice = parser.add_mutually_exclusive_group(required=True)
    choice.add_argument("--g7", type=Path)
    choice.add_argument("--quick", action="store_true", help="debug client, no M or rollback")
    parser.add_argument("--candidate", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    if args.quick:
        files = dict(g8=args.candidate or g4.BINARY, client=g4.PROBE[1])
        for profile in PROFILES:
            with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
                run_profile(cid, pg, Path(tmp), files, profile)
        return
    if not args.out:
        parser.error("--out is required for the full lab")
    args.out.mkdir(parents=True, exist_ok=False)
    files = dict(g7=args.g7.resolve(), g8=(args.candidate or RELEASE/"posql-server").resolve(), client=DOTNET, debug=g4.PROBE[1])
    digest = hashes(files)
    require(digest["g7"] != digest["g8"], "identical binaries")
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  baseline=G7, criteria=CRITERIA, sha256=digest, passed=False)
    save(args.out/"lab.json", report)
    for profile in PROFILES:
        with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
            report[profile] = run_profile(cid, pg, Path(tmp), files, profile)
            save(args.out/"lab.json", report)
    require(digest == hashes(files), "binary changed")
    report["passed"] = True
    save(args.out/"lab.json", report)


if __name__ == "__main__":
    main()
