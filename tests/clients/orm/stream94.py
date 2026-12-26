#!/usr/bin/env python3
"""STREAM-94 and LIVE-94 aggregate cancellation over Tedious, TLS and real PG."""
import argparse
import json
from pathlib import Path
import re
import subprocess as sp
import tempfile
import time

import fixture94 as fx
import g91
import reload
import stream93
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, lab_env, monitor, postgres

CHECKS = {
    # Expected pairs of ROW count and payload bytes, including any incomplete result.
    "bytes": [(215, 1048575), (215, 1048576), (215, 1048576), (214, 1044962)],
    "join": [(0, 0), (1000, 13000), (1000, 13000), (1000, 13000)],
    "union": [(0, 0), (1000, 5996), (1000, 5996), (1000, 5996)],
    "early": [(0, 0)],
    "recover": [(1, 24)],
}


def fixture(cid):
    g91.declare_schema(cid)
    stream93.fixture(cid)
    admin(cid, fx.DDL.read_text())
    admin(cid, """
        INSERT INTO public.orders SELECT i, 1, nullif(i-1,0) FROM generate_series(1,1001) g(i);
        INSERT INTO public.order_lines SELECT i,1,10000+i,i,12.34 FROM generate_series(1,1001) g(i);
        INSERT INTO public.payments SELECT i,i,1.23 FROM generate_series(1,501) g(i);
    """)


def stream(cid, gateway, report):
    # This client remains usable while every other connection fails in turn.
    with reload.session(gateway) as peer:
        peer.read("join")
        for mode, expected in CHECKS.items():
            raw = sp.check_output(["node", stream93.CLIENT, mode], env=lab_env() | gateway.client,
                                  text=True, timeout=35)
            result = json.loads(raw)
            items = result["reports"]
            require(result["mode"] == mode and [(r["rows"], r["rowBytes"]) for r in items] == expected,
                    "unexpected stream length")
            errors = [None] * len(expected)
            if mode != "recover":
                errors[-1] = 50002
            require([r["error"] for r in items] == errors, "wrong error sequence")
            report["clients"][mode] = result
            g4.connections(cid, 1, seconds=5)
            peer.read("join")
            require(admin(cid, """
                SELECT count(*) FROM pg_stat_activity a
                WHERE a.usename='posql_reader' AND (a.xact_start IS NOT NULL OR EXISTS (
                    SELECT FROM pg_locks l WHERE l.pid=a.pid AND l.locktype='relation'));
            """) == "0", "transaction or relation lock survived a completed request")
            gateway.get("/ready")
            print("PASS STREAM-94", mode, expected)
        peer.send("stop")
        peer.expect("closed")
    g4.connections(cid, 0, seconds=5)
    report["independent_join_reads"] = len(CHECKS) + 1


def cancel_group(cid, gateway):
    # Allow enough PG execution time to observe the aggregate itself, without
    # injecting a sleep or cancelling an earlier catalog check or lock wait.
    admin(cid, """
        INSERT INTO public.payments SELECT i,NULL,12.34 FROM generate_series(10000,509999) g(i);
        ANALYZE public.payments;
    """)
    with monitor(cid) as observe, reload.session(gateway) as client:
        active = """SELECT count(*) FROM pg_stat_activity WHERE usename='posql_reader'
                     AND backend_type='client backend' AND state='active' AND xact_start IS NOT NULL
                     AND query ILIKE '%GROUP BY%' AND wait_event_type IS DISTINCT FROM 'Lock';"""
        require(observe(active) == "0", "unexpected query before test")
        client.send("group")
        deadline = time.monotonic() + 3
        while observe(active) != "1":
            require(time.monotonic() < deadline, "aggregate did not reach active PG execution")
        client.send("cancel")
        response = client.receive()
        require(response.get("error") in {"ECANCEL", "ECONNRESET"} and not response["rows"],
                "aggregate did not cancel before the first row")
        client.expect("closed")
    g4.connections(cid, 0, seconds=7)
    require(gateway.metric("cancellations_total") == 1, "missing ATTENTION")
    g4.eventually(lambda: "pg_cancel_sent=true cause=attention" in gateway.log.read_text(),
                  "missing PG cancellation")
    gateway.get("/ready")
    print("PASS LIVE-94 ATTENTION while PG executes GROUP BY")


def diagnostics(gateway, report):
    completed = report["independent_join_reads"] + sum(len(items) for items in CHECKS.values()) - 4
    rows = 3 * report["independent_join_reads"] + sum(
        item["rows"] for result in report["clients"].values() for item in result["reports"] if item["error"] is None)
    for key, count in [("queries_failed_total", 4), ("queries_started_total", completed + 4 + 1),
                       ("queries_rejected_total", 0), ("rows_total", rows), ("sessions_active", 0)]:
        require(gateway.metric(key) == count, f"unexpected metric {key}")
    log = gateway.log.read_text()
    # Correlate only keyed events. PG events lack session IDs and cannot be
    # assigned by position in this multi-session test.
    def records(pattern):
        for match in re.finditer(pattern, log, re.MULTILINE):
            yield {key: int(value) for key, value in re.findall(r"(\w+)=(\d+)", match[0])}

    setups = list(records(r"^session=\d+ setup_us=\d+ tds_tls_us=\d+$"))
    sessions = {s["session"] for s in setups}
    require(len(sessions) == len(setups) == len(CHECKS) + 2 and
            all(0 < s["tds_tls_us"] <= s["setup_us"] for s in setups), "missing TLS setup diagnostics")
    request = r"^session=\d+ request=\d+ "
    compile_times = {(r["session"], r["request"]): r
                     for r in records(request + r"profile=compile decode_us=\d+ compile_us=\d+$")}
    require(len(compile_times) >= completed + 5, "missing decode or compile diagnostics")
    outputs = []
    for r in records(request + r"profile=tds rows=\d+ packets=\d+ bytes=\d+ first_us=\d+ total_us=\d+ "
                     r"encode_us=\d+ write_us=\d+ row_wait_us=\d+$"):
        key = (r["session"], r["request"])
        require(r["session"] in sessions and key in compile_times, "uncorrelated or duplicate TDS event")
        require(r["first_us"] == 0 if r["rows"] == 0 else 0 < r["first_us"] <= r["total_us"],
                "wrong first row timing")
        outputs.append(compile_times.pop(key) | r)
    require(len(outputs) == completed and sum(r["rows"] for r in outputs) == rows, "missing TDS diagnostics")
    report.update(sessions_after=0, expected_failures=4, successful_reads=completed, successful_rows=rows,
                  setups=setups, tds_diagnostics=outputs, cancelled_active_group=True)


def run(args):
    require(not args.out.exists(), "choose a fresh report path")
    files = dict(gateway=args.binary.resolve(), catalog=fx.CATALOG, ddl=fx.DDL, runner=Path(__file__),
                 products=stream93.fx.DDL, fixture=Path(stream93.__file__), client=stream93.CLIENT,
                 connection=stream93.CLIENT.with_name("connection92.mjs"), peer=reload.JS,
                 lock=stream93.CLIENT.with_name("package-lock.json"), peer_runner=Path(reload.__file__))
    report = dict(sha256=hashes(files), format=4, clients={},
                  revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True, cwd=ROOT).strip(),
                  dirty=bool(sp.check_output(["git", "status", "--porcelain"], cwd=ROOT)))
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        fixture(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(fx.CATALOG), POSQL_PROFILE="1")
        with g4.gateway(cert, pg, tds, login, binary=files["gateway"]) as gateway:
            gateway.get("/ready")
            stream(cid, gateway, report)
            cancel_group(cid, gateway)
            diagnostics(gateway, report)
        g4.connections(cid, 0, seconds=5)
    require(report["sha256"] == hashes(files), "inputs changed during stream check")
    save(args.out, report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--binary", type=Path, default=g91.GATEWAY)
    run(parser.parse_args())
