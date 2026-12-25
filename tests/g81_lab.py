#!/usr/bin/env python3
"""G8.1 functional evidence. All resources are created on disposable loopback fixtures."""
import argparse
from contextlib import ExitStack, contextmanager
import fcntl
import os
from pathlib import Path
import secrets
import subprocess as sp
import tempfile
import time

import g4
import g6_lab
import g7_lab
import g7_pg
import g81_tokens
from g5_load import RELEASE, ROOT, fixture, hashes, metrics, require, save
from g8_lab import CRITERIA, G7, PROFILES, counts
from load import rss_peak_kib
from smoke import admin, lab_env, postgres

TLS_SOURCE = ROOT/"crates/posql-tds/src/tls.rs"


def tls_evidence(raw):
    """Only the four TLS 1.2 suites explicitly allowed by the TDS acceptor."""
    allowed = {f"posql_tls_ecdhe_{key}_aes{bits}_gcm_total"
               for key in ("rsa", "ecdsa") for bits in (128, 256)}
    counts = {k: int(v) for k, v in (line.split() for line in raw.splitlines()
                                    if line.startswith("posql_tls_ecdhe_"))}
    require("posql_tls_errors_total 0" in raw.splitlines(), "client TLS handshake error")
    require(counts.keys() == allowed and min(counts.values()) >= 0 and sum(counts.values()) > 0,
            "TLS policy counters unavailable")
    return dict(version="TLSv1.2", suites=counts, policy=hashes({"tls": TLS_SOURCE})["tls"])


def cleanup(cid):
    g4.connections(cid, 0, seconds=5)
    require(admin(cid, """
        SELECT count(*) FROM pg_locks JOIN pg_stat_activity USING (pid)
        WHERE usename IN ('posql_reader','posql_candidate')
    """) == "0", "test locks after cleanup")


def overflow(cid, service):
    results = []
    for mode in ("page-boundary", "page-implicit", "page-large-top", "page-no-top",
                 "page-overflow", "page-boundary"):
        before = g7_lab.counters(service)
        g4.probe(service.client, mode)
        cleanup(cid)
        delta = tuple(x-y for x, y in zip(g7_lab.counters(service), before))
        ok = mode == "page-boundary"
        checkpoint = 256 if mode in ("page-implicit", "page-large-top") else None
        # The gateway counts completed responses. The client additionally checks
        # all 1,000 rows preceding an error and verifies that the session closed.
        expected = (0, 9, 0, 0, 4001) if ok else (0, 2 if checkpoint else 1, 0, 1, checkpoint or 0)
        require(delta == expected, f"{mode} completed counters {delta}")
        results.append(dict(mode=mode, queries=delta[1], completed_rows=delta[4],
                            partial_rows=0 if ok else 1000, error=None if ok else 50002,
                            closed_by_gateway=not ok, previous=checkpoint, checkpoint=checkpoint))
    return results


@contextmanager
def paused_service(cid, pg, folder, cert, login, binary, sales):
    # Fill a private test pipe before launching our own writer. No load or
    # timing assumptions are needed to simulate a paused collector.
    env = lab_env() | pg | cert | login | dict(
        POSQL_MODE="staging", POSQL_BIND="127.0.0.1", POSQL_PORT="0",
        POSQL_HEALTH_PORT="0", POSQL_MAX_SESSIONS="2", POSQL_PROFILE="1",
        POSQL_DRAIN_SECONDS="3")
    log = folder/"paused.log"
    log.write_bytes(b"")
    with ExitStack() as stack:
        reader, writer = os.pipe()
        stack.callback(os.close, reader)
        stack.callback(os.close, writer)
        capacity = fcntl.fcntl(writer, fcntl.F_GETPIPE_SZ)
        require(os.write(writer, b" "*capacity) == capacity, "pipe fixture")
        proc = sp.Popen([binary], env=env, stdout=sp.PIPE, stderr=writer, text=True)
        stack.callback(proc.stdout.close)
        stack.callback(proc.wait)
        stack.callback(proc.kill)
        service = g4.Gateway(proc, log, login, folder/"ca.pem")
        service.get("/ready")
        if sales:
            g7_lab.client(service, "first256")
        else:
            g6_lab.client(service, "first256")
        cleanup(cid)
        counts(service, 0, 0)
        service.get("/live")
        service.get("/ready")
        state = metrics(service.health)
        require(state["posql_rows_total"] == 256, "missing full page")
        require(state["posql_log_written_total"] == 0 and state["posql_log_attempted_total"] >= 3
                and state["posql_log_queue_depth"] > 0, "expected pending events")
        require(state["posql_session_io_errors_total"] == 0, "clean SqlClient session counted as I/O error")
        yield service, reader, capacity, state["posql_rows_total"]


def drain_ms(proc):
    start = time.monotonic()
    proc.terminate()
    require(proc.wait(timeout=4) == 0, "drain exit")
    elapsed = (time.monotonic()-start)*1000
    require(0 < elapsed <= 3000, "drain deadline")
    return elapsed


def paused_writer(cid, pg, folder, cert, login, binary, sales):
    args = cid, pg, folder, cert, login, binary, sales
    with paused_service(*args) as (service, reader, capacity, rows):
        log = service.log
        paused = dict(rows=rows, clean_session_io_errors=service.metric("session_io_errors_total"))

        def collect():
            # Nonblocking after resume. Include records produced by the
            # independent reader after the cancellation was acknowledged.
            with log.open("ab") as sink:
                while True:
                    try:
                        data = os.read(reader, 65536)
                    except BlockingIOError:
                        return
                    if not data:
                        return
                    sink.write(data)

        def resume():
            service.get("/live")
            state = metrics(service.health)
            paused.update(depth=state["posql_log_queue_depth"], peak=state["posql_log_queue_peak"],
                          rss_kib=rss_peak_kib(service.process),
                          cancellations=state["posql_cancellations_total"])
            require(paused["cancellations"] == 1, "cancel did not finish while paused")
            require(paused["rss_kib"] > 0, "missing RSS")
            require(0 < paused["depth"] <= paused["peak"] <= 1024, "queue bound")
            require(state["posql_log_written_total"] == 0, "writer was not paused")
            require(len(os.read(reader, capacity)) == capacity, "pipe fixture missing")
            os.set_blocking(reader, False)

            def drain():
                collect()
                return b"pg_cancel_sent=true cause=attention" in log.read_bytes()

            g4.eventually(drain, "cancel event not delivered after resume")

        g4.check_cancel(cid, service, "good", resume_log=resume)
        cleanup(cid)
        counts(service, 0, 0)

        def recovered():
            collect()
            state = metrics(service.health)
            paused.update(depth_after=state["posql_log_queue_depth"],
                          **{key: state[f"posql_log_{key}_total"]
                             for key in ("attempted", "written", "errors", "dropped")})
            require(paused["errors"] == paused["dropped"] == 0, "lost events during short pause")
            return paused["attempted"] == paused["written"] and paused["depth_after"] == 0

        g4.eventually(recovered, "writer recovery")
        collect()
        content = log.read_text()
        require(len(content.splitlines()) == paused["written"], "incomplete log after resume")
        for stage in ("compile", "pg", "tds"):
            require(f"profile={stage} " in content, f"missing {stage} after resume")
        g4.check_gateway_log(content)
        paused["drained_ms"] = drain_ms(service.process)
    # A separate process must also drain when the collector never resumes.
    with paused_service(*args) as (service, _, _, _):
        paused["paused_shutdown_ms"] = drain_ms(service.process)
    cleanup(cid)
    return paused


def restored_tokens(cid, pg, root, login, files):
    private = secrets.token_hex(24)
    admin(cid, f"""
        CREATE ROLE posql_candidate LOGIN PASSWORD '{private}';
        GRANT USAGE ON SCHEMA public TO posql_candidate;
        GRANT SELECT ON ALL TABLES IN SCHEMA public TO posql_candidate;
    """)
    standby = pg | dict(PGUSER="posql_candidate", PGPASSWORD=private)
    new, old = root/"candidate", root/"baseline"
    with g4.gateway(new, pg, g4.identity(new), login, binary=files["g8"]) as current, \
            g4.gateway(old, standby, g4.identity(old), login, binary=files["g7"]) as restored:
        current.get("/ready")
        restored.get("/ready")
        before = g7_lab.counters(restored)
        with g4.held(current.client) as read:
            start = time.monotonic()
            current.process.terminate()
            g4.eventually(lambda: current.metric("draining") == 1, "no drain")
            current.get("/ready", 503)
            read()
            observations = g81_tokens.recover(restored, start)
        require(current.process.wait(timeout=10) == 0, "G8.1 drain exit")
        elapsed = (time.monotonic()-start)*1000
        require(elapsed <= 10_000, "G8.1 drain deadline")
        cleanup(cid)
        delta = tuple(x-y for x, y in zip(g7_lab.counters(restored), before))
        require(delta == (2, 3, 0, 0, 768), "unexpected NOCOUNT replay")
        return dict(observations=observations, baseline=G7, drained_ms=elapsed,
                    queries=3, sets=2, sessions_after=0, locks_after=0, sha256=hashes(files))


def run(root, files):
    revision = sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    digest = hashes(files)
    require(digest["g7"] != digest["g8"], "identical binaries")
    for part in ("functional", "plans", "back"):
        (root/part).mkdir(parents=True, exist_ok=True)
    reports = {"functional/log.json": {}, "functional/tls.json": {}, "plans/overflow-client.json": {}}
    for profile in PROFILES:
        with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
            folder = Path(tmp)
            pg, path, cert, login = g7_lab.secure_pg(cid, pg, folder)
            pg["POSQL_SQL_PROFILE"] = profile
            sales = profile == "sales-v2"
            if sales:
                g7_pg.fixture(cid, large=True)
            else:
                fixture(cid, 2501)
            with g4.gateway(path, pg, cert, login, binary=files["g8"]) as service:
                reports["plans/overflow-client.json"][profile] = overflow(cid, service)
                reports["functional/tls.json"][profile] = tls_evidence(service.get("/metrics"))
                service.get("/ready")
            reports["functional/log.json"][profile] = paused_writer(
                cid, pg, path, cert, login, files["g8"], sales)
            if sales:
                save(root/"back/nocount.json", restored_tokens(cid, pg, folder, login, files))
            cleanup(cid)
            print("PASS G8.1 LIMIT-81 LOG-81 TLS-81", profile, flush=True)
    require(hashes(files) == digest, "changed binaries")
    for name, profiles in reports.items():
        save(root/name, dict(revision=revision, criteria=CRITERIA, sha256=digest, profiles=profiles))
    print("PASS BACK-08 restored G7 J1 DONEINPROC count 256, 0, 256")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--g7", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, default=RELEASE/"posql-server")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    run(args.out, dict(g7=args.g7.resolve(), g8=args.candidate.resolve()))
