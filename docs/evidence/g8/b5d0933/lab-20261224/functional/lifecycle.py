"""Extra G8 lab evidence only. Linux, disposable loopback fixtures, same Release."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path
import argparse
import os
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, "tests")
import g4
import g7_lab
import g7_pg
import g8_lab
from g5_load import RELEASE, hashes, require, save
from smoke import monitor, postgres

REVISION = "b5d09333349d1d09e833607ef3f2cfa738d90a37"
SERVER = RELEASE / "posql-server"


def socket_fds(service):
    """All socket descriptors owned by this lab process, including its listeners."""
    n = 0
    for entry in Path("/proc", str(service.process.pid), "fd").iterdir():
        try:
            n += os.readlink(entry).startswith("socket:[")
        except FileNotFoundError:
            pass
    return n


def snapshot(service, query, p, s, blocked, idle):
    g8_lab.counts(service, p, s)
    sql = """
        SELECT count(*) FILTER (WHERE application_name='posql-poc'),
               count(*) FILTER (WHERE application_name='posql-probe' AND wait_event_type='Lock'),
               count(*), count(*) FILTER (WHERE ssl)
        FROM pg_stat_activity JOIN pg_stat_ssl USING(pid)
        WHERE usename='posql_reader';
    """
    expected = f"{s}|{blocked}|{s+blocked}|{s+blocked}"
    g4.eventually(lambda: query(sql) == expected, "wrong number or type of PG sessions")
    # TDS P + S, PG S + one probe, and one HTTP socket while blocked.
    fds = idle + p + 2*s + 2*blocked
    g4.eventually(lambda: socket_fds(service) == fds, "lab socket count did not settle")
    return dict(p=p, s=s, pg_clients=s, pg_probes=blocked, pg_tls=s+blocked,
                http_active=blocked, socket_fds=fds)


def slow_probe(service, query, cid, idle, samples):
    with ThreadPoolExecutor(max_workers=1) as pool, monitor(cid) as owner:
        require(owner("BEGIN; LOCK public.customers IN ACCESS EXCLUSIVE MODE; SELECT 1;") == "1", "lock")
        start = time.monotonic()
        response = pool.submit(service.get, "/ready", 503)
        try:
            samples["probe_busy"] = snapshot(service, query, 0, 1, 1, idle)
            service.get("/ready", 503)
            require(not response.done(), "expected a second request while first probe was blocked")
            response.result(timeout=5)
            waited = (time.monotonic()-start)*1000
            require(2900 <= waited <= 4500, "probe deadline")
        finally:
            require(owner("ROLLBACK; SELECT 1;") == "1", "unlock")
    service.get("/ready")
    samples["recovered"] = snapshot(service, query, 0, 1, 0, idle)
    return waited


def run(cid, env, folder, profile):
    pg, path, cert, login = g7_lab.secure_pg(cid, env, folder)
    if profile == "sales-v2":
        g7_pg.fixture(cid)
    pg.update(POSQL_SQL_PROFILE=profile, POSQL_MAX_PREAUTH="2", POSQL_MAX_PREAUTH_PER_IP="2",
              POSQL_PRELOGIN_SECONDS="9")
    samples = {}
    with g4.gateway(path, pg, cert, login, binary=SERVER) as service, monitor(cid) as query:
        service.get("/ready")
        g4.connections(cid, 0)
        idle = socket_fds(service)
        require(idle >= 2, "listener sockets")
        samples["idle"] = snapshot(service, query, 0, 0, 0, idle)
        with g4.held(service.client) as read:
            waited = slow_probe(service, query, cid, idle, samples)
            read()
            with g4.held(service.client) as other, ExitStack() as holding:
                other()
                samples["sessions_full"] = snapshot(service, query, 0, 2, 0, idle)
                first, second = [holding.enter_context(g8_lab.pending(service)) for _ in range(2)]
                samples["both_full"] = snapshot(service, query, 2, 2, 0, idle)
                service.get("/ready", 503)
                service.get("/live")
                t0 = time.monotonic()
                service.process.terminate()
                g4.eventually(lambda: service.metric("draining") == 1, "drain did not start")
                service.get("/ready", 503)
                g8_lab.closed(first)
                g8_lab.closed(second)
                g8_lab.counts(service, 0, 2)
                read()
                other()
                g4.connections(cid, 2)
                require(service.process.wait(timeout=12) == 0, "forced drain failed")
                elapsed = (time.monotonic()-t0)*1000
                require(9900 <= elapsed < 11500, "drain deadline")
                log = service.log.read_text()
                require("draining sessions=4" in log and "drain deadline reached remaining=2" in log,
                        "incorrect number of tasks during shutdown")
                g4.connections(cid, 0, seconds=5)
                require(query("SELECT count(*) FROM pg_locks JOIN pg_stat_activity USING(pid) "
                              "WHERE usename='posql_reader';") == "0", "locks after drain")
                cleanup = (time.monotonic()-t0)*1000-elapsed
    return dict(samples=samples, prelogin_seconds=9, probe_deadline_ms=waited, probe_busy_status=503,
                probe_recovered_status=200, tasks_on_sigterm=4, tasks_at_deadline=2,
                forced_exit_ms=elapsed, cleanup_ms=cleanup, sessions_after=0, locks_after=0)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    require(revision == REVISION, "use the measured candidate")
    report = dict(revision=revision, sha256=hashes(dict(g8=SERVER, debug=g4.PROBE[1])),
                  max_preauth=2, max_sessions=2, max_per_ip=2, drain_seconds=10)
    for profile in g8_lab.PROFILES:
        with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
            report[profile] = run(cid, pg, Path(tmp), profile)
            print("PASS", profile, "slow probe, socket accounting, forced drain")
    save(args.out, report)


if __name__ == "__main__":
    main()
