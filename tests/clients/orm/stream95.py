#!/usr/bin/env python3
"""STREAM-95 and LIVE-95. Real PG, Tedious, TLS, scoped limits and cancellation."""
import argparse
import json
from pathlib import Path
import re
import subprocess as sp
import tempfile
import time

import fixture95 as fx
import reload
import stream93
import stream94
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, lab_env, monitor, postgres

CHECKS = {
    # ROW count and bytes, including incomplete results that clients discard.
    "bytes": stream94.CHECKS["bytes"],
    "scalar": [(0, 0), (1000, 10000), (1000, 10000), (1000, 10000)],
    "cte": [(0, 0), (1000, 8000), (1000, 8000), (1000, 8000)],
    "late95": [(999, 9990)],
    "early95": [(0, 0)],
    "recover": stream94.CHECKS["recover"],
}


def fixture(cid):
    stream94.fixture(cid)
    admin(cid, fx.DDL.read_text())
    # Two rows per group, including all-NULL groups. A hidden LIMIT in the
    # source would be observable in the outer result. Order 1001 overflows.
    admin(cid, """
        INSERT INTO public.shipments
        SELECT 2*i+j, i, CASE WHEN i%2=1 AND j=1 THEN i END
        FROM generate_series(1,1001) g(i) CROSS JOIN generate_series(0,1) d(j);
        ANALYZE public.orders;
        ANALYZE public.order_lines;
    """)


def cancel_aggregate(cid, gateway, *, paged=False):
    # Observe real PG execution, avoiding injected delays and lock waits.
    admin(cid, """
        INSERT INTO public.shipments SELECT i,1,i FROM generate_series(10000,509999) g(i);
        ANALYZE public.shipments;
    """)
    with monitor(cid) as observe, reload.session(gateway) as client:
        active = """SELECT count(*) FROM pg_stat_activity WHERE usename='posql_reader'
                     AND backend_type='client backend' AND state='active' AND xact_start IS NOT NULL
                     AND query ILIKE '%shipments%' AND query ILIKE '%GROUP BY%'
                     AND wait_event_type IS DISTINCT FROM 'Lock';"""
        require(observe(active) == "0", "unexpected aggregate before test")
        client.send("pageGroup" if paged else "latest")
        deadline = time.monotonic() + 3
        while observe(active) != "1":
            require(time.monotonic() < deadline, "aggregate did not reach PG execution")
        client.send("cancel")
        response = client.receive()
        require(response.get("error") in {"ECANCEL", "ECONNRESET"} and not response["rows"],
                "aggregate completed or sent partial results before cancellation")
        client.expect("closed")
    g4.connections(cid, 1, seconds=7)
    require(gateway.metric("cancellations_total") == 1, "missing ATTENTION")
    g4.eventually(lambda: "pg_cancel_sent=true cause=attention" in gateway.log.read_text(),
                  "missing PG cancellation")
    print("PASS ATTENTION while PG executes GROUP BY", "page" if paged else "CTE")


def stream(cid, gateway, report, *, checks=CHECKS, page_client=None):
    with reload.session(gateway) as peer:
        def independent():
            # The same session must survive every other session's failure.
            g4.connections(cid, 1, seconds=7)
            peer.read("join")
            require(admin(cid, """
                SELECT count(*) FROM pg_stat_activity a
                WHERE a.usename='posql_reader' AND (a.xact_start IS NOT NULL OR EXISTS (
                    SELECT FROM pg_locks l WHERE l.pid=a.pid AND l.locktype='relation'));
            """) == "0", "transaction or relation lock survived a completed request")
            gateway.get("/ready")

        independent()
        for mode, expected in checks.items():
            if mode in ("late95", "early95"):
                order = 1000 if mode == "late95" else 1
                admin(cid, f"INSERT INTO public.order_lines VALUES ({order},2,10001,5,12.34)")
            client = page_client if mode == "page" else stream93.CLIENT
            raw = sp.check_output(["node", client, mode], env=lab_env() | gateway.client,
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
            independent()
            print("PASS STREAM", mode, expected)
        cancel_aggregate(cid, gateway, paged=page_client is not None)
        independent()
        peer.send("stop")
        peer.expect("closed")
    g4.connections(cid, 0, seconds=5)
    report["independent_join_reads"] = len(checks) + 2


def diagnostics(gateway, report):
    peer = report["independent_join_reads"]
    items = [r for result in report["clients"].values() for r in result["reports"]]
    success = [r for r in items if r["error"] is None]
    rows = peer * 3 + sum(item["rows"] for item in success)
    failed = len(items) - len(success)
    for key, count in [("queries_failed_total", failed), ("queries_started_total", peer + len(items) + 1),
                       ("queries_rejected_total", 0), ("rows_total", rows), ("sessions_active", 0)]:
        require(gateway.metric(key) == count, f"unexpected metric {key}")

    log = gateway.log.read_text()

    def records(pattern):
        for match in re.finditer(pattern, log, re.MULTILINE):
            yield {key: int(value) for key, value in re.findall(r"(\w+)=(\d+)", match[0])}

    setups = list(records(r"^session=\d+ setup_us=\d+ tds_tls_us=\d+$"))
    sessions = {s["session"] for s in setups}
    require(len(sessions) == len(setups) == len(report["clients"]) + 2 and
            all(0 < s["tds_tls_us"] <= s["setup_us"] for s in setups), "missing setup diagnostics")
    prefix = r"^session=\d+ request=\d+ "
    compile_times = {}
    for r in records(prefix + r"profile=compile decode_us=\d+ compile_us=\d+$"):
        key = r["session"], r["request"]
        require(key not in compile_times, "duplicate compile timing")
        compile_times[key] = r
    outputs = []
    for r in records(prefix + r"profile=tds rows=\d+ packets=\d+ bytes=\d+ first_us=\d+ total_us=\d+ "
                     r"encode_us=\d+ write_us=\d+ row_wait_us=\d+$"):
        key = r["session"], r["request"]
        require(r["session"] in sessions and key in compile_times, "uncorrelated TDS timing")
        require(0 < r["first_us"] <= r["total_us"] if r["rows"] else r["first_us"] == 0,
                "invalid first row timing")
        outputs.append(compile_times.pop(key) | r)
    failures = list(records(prefix + r"pg=error "))
    cancelled = list(records(prefix + r"pg_cancel_sent=true cause=attention "))
    require(len(failures) == failed and len(cancelled) == 1, "incomplete failure diagnostics")
    for r in failures + cancelled:
        key = r["session"], r["request"]
        require(key in compile_times, "failed request emitted success diagnostics")
        compile_times.pop(key)
    require(len(outputs) == peer + len(success) and sum(r["rows"] for r in outputs) == rows,
            "incomplete TDS diagnostics")
    report.update(sessions_after=0, expected_failures=failed, successful_reads=len(outputs), successful_rows=rows,
                  setups=setups, tds_diagnostics=outputs, failed_requests=failures,
                  attention=cancelled[0])
    report["cancelled_active_page" if report["format"] == 6 else "cancelled_active_cte"] = True


def run(args):
    require(not args.out.exists(), "choose a fresh report path")
    files = dict(gateway=args.binary.resolve(), catalog=fx.CATALOG, shipments=fx.DDL, runner=Path(__file__),
                 products=stream93.fx.DDL, orders=stream94.fx.DDL, fixture93=Path(stream93.__file__),
                 fixture94=Path(stream94.__file__), client=stream93.CLIENT, peer=reload.JS,
                 connection=stream93.CLIENT.with_name("connection92.mjs"),
                 lock=stream93.CLIENT.with_name("package-lock.json"), peer_runner=Path(reload.__file__))
    report = dict(sha256=hashes(files), format=5, clients={},
                  revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True, cwd=ROOT).strip(),
                  dirty=bool(sp.check_output(["git", "status", "--porcelain"], cwd=ROOT)))
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        fixture(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(fx.CATALOG), POSQL_PROFILE="1")
        with g4.gateway(cert, pg, tds, login, binary=files["gateway"]) as gateway:
            gateway.get("/ready")
            stream(cid, gateway, report)
            diagnostics(gateway, report)
        g4.connections(cid, 0, seconds=5)
    require(report["sha256"] == hashes(files), "inputs changed during stream check")
    save(args.out, report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    run(parser.parse_args())
