#!/usr/bin/env python3
"""LIFE-98 and reload. Disposable TLS, relationship locks and final ROW limits."""
import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import subprocess as sp
import tempfile

import fixture95 as fx
import overlap92 as overlap
import reload
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, lab_env, monitor, postgres

CLIENT = reload.JS.with_name("life98.mjs")
CATALOG = fx.CATALOG.with_name("lab-v8.toml")
PREVIOUS = CATALOG.with_name("lab-v7.toml")


@contextmanager
def stream(service):
    with sp.Popen(["node", CLIENT], env=lab_env() | service.client, bufsize=0,
                  stdin=sp.PIPE, stdout=sp.PIPE) as worker:
        try:
            client = reload.Session(worker)
            client.expect("ready")
            yield client
            require(worker.wait(timeout=5) == 0, "client failed to exit")
        finally:
            if worker.poll() is None:
                worker.kill()


def boundaries(cid, service):
    # 32 fixed bytes per ROW and 46,207 UTF-16 units repeated eleven times.
    # Change only the number of non-NULL bits to straddle 1 MiB by one byte.
    admin(cid, """
        INSERT INTO public.customers(customer_id,customer_name)
        SELECT 2000+i, repeat('x',CASE WHEN i<=207 THEN 47 ELSE 46 END) FROM generate_series(1,1000) g(i);
        INSERT INTO public.orders SELECT 2000+i,2000+i,NULL FROM generate_series(1,1000) g(i);
    """)
    results = []
    for count in (21, 22, 23):
        admin(cid, f"UPDATE public.customers SET region_id=10 WHERE customer_id={2000+count};"
              if count > 21 else "UPDATE public.customers SET region_id=10 WHERE customer_id BETWEEN 2001 AND 2021;")
        with stream(service) as client:
            client.send(f"bytes{count}")
            results.append(client.receive())
        overlap.drained(cid)
    admin(cid, "DELETE FROM public.orders WHERE order_id>2000; DELETE FROM public.customers WHERE customer_id>2000;")
    return results


def cancelled(service, offset, action):
    cause = "attention" if action == "cancel" else "disconnect"
    marker = f"pg_cancel_sent=true cause={cause}"
    g4.eventually(lambda: marker in service.log.read_text()[offset:], f"missing {cause} cancellation")
    log = service.log.read_text()[offset:]
    require(log.count(marker) == 1, "multiple cancellations")
    if action == "cancel":
        require(marker + " write_pending=false" in log, "writer was not intact at ATTENTION")


def locked(cid, service, action):
    offset = service.log.stat().st_size
    with stream(service) as client, monitor(cid) as lock, monitor(cid) as observe:
        lock("BEGIN; LOCK TABLE public.orders IN ACCESS EXCLUSIVE MODE; SELECT 1;")
        try:
            waiting = """SELECT count(*) FROM pg_stat_activity a JOIN pg_locks l USING(pid)
                WHERE a.usename='posql_reader' AND NOT l.granted AND l.relation='public.orders'::regclass;"""
            client.send("lock")
            g4.eventually(lambda: observe(waiting) == "1", "missing child lock wait")
            if action != "timeout":
                client.send(action)
            result = client.receive()
            g4.eventually(lambda: observe(waiting) == "0", "child lock still pending", seconds=7)
        finally:
            lock("ROLLBACK; SELECT 1;")
    if action != "timeout":
        cancelled(service, offset, action)
    overlap.drained(cid)
    print("PASS lock", action, result, flush=True)
    return result


def running(cid, service, relay, path, docs, action):
    # Pause PG ciphertext after the first child while both locks are still held.
    offset = service.log.stat().st_size
    hold = relay.designate()
    with stream(service) as client:
        try:
            hold.armed.set()
            client.send("stream")
            client.expect("first")
            require(hold.blocked.wait(3), "PG response did not pause")
            overlap.in_flight(cid, True)
            if action == "resume":
                for candidate in (PREVIOUS.read_text(),
                                  docs.base.replace('column = "customer_name"', 'column = "missing"'),
                                  docs.base.replace('prefix = "ordinal"', 'prefix = "unknown"')):
                    reload.hup(service, path, candidate, "rejected", 1)
                reload.hup(service, path, docs.added, "published", 2)
                with reload.session(service) as fresh:
                    fresh.send("added")
                    fresh.expect(dict(labels=["SortKey"], rows=[[None], [2], [1]]))
                    fresh.send("stop")
                    fresh.expect("closed")
            elif action == "cancel":
                reload.hup(service, path, docs.renamed, "published", 3)
            elif action == "shutdown":
                service.process.terminate()
                g4.eventually(lambda: service.metric("draining") == 1, "SIGTERM did not drain")
            overlap.in_flight(cid, True)
            client.send("resume" if action == "shutdown" else action)
            if action in ("resume", "shutdown"):
                hold.release.set()
            result = client.receive()
        finally:
            hold.release.set()
    if action == "shutdown":
        require(service.process.wait(timeout=12) == 0, "unclean SIGTERM")
    if action in ("cancel", "disconnect"):
        cancelled(service, offset, action)
    overlap.drained(cid)
    print("PASS stream", action, result, flush=True)
    return result


def source_files():
    return dict(catalog=CATALOG, previous=PREVIOUS, client=CLIENT, script=Path(__file__),
                connection=CLIENT.with_name("connection92.mjs"), node_lock=CLIENT.with_name("package-lock.json"),
                relay=Path(overlap.__file__), reload=Path(reload.__file__), session=reload.JS, fixture=Path(fx.__file__))


def verify(report):
    digests = report["sha256"]
    require(digests == hashes(source_files()) | dict(gateway=digests["gateway"]), "LIFE-98 changed source inputs")
    require(set(report["stream"]) == {"resume", "cancel", "disconnect", "shutdown"}
            and set(report["locks"]) == {"cancel", "disconnect", "timeout"}, "LIFE-98 wrong action set")
    require(report["format"] == 8 and report["sessions_after"] == 0
            and report["rejected_reloads"] == 3 and report["published_reloads"] == 2, "LIFE-98 reload")
    success = [["in", 1000, True], ["proc", None, False, 0]]
    failure = [["proc", None, False, None]]

    def completed(result, count, size, error=False):
        expected = dict(metadata=True, rows=count, rowBytes=size, callback=50002 if error else "ok",
                        done=failure if error else success, errors=[50002] if error else [])
        require(result == expected, f"bad result or final status {result}")

    below, exact, above = report["bytes"]
    completed(below, 1000, 1048575)
    completed(exact, 1000, 1048576)
    completed(above, 999, 1048577 - (32 + 22*46), True)
    completed(report["late"], 1000, 214000, True)
    completed(report["stream"]["resume"], 1000, 214000)
    completed(report["stream"]["shutdown"], 1000, 214000)
    for group in ("locks", "stream"):
        response = report[group]["cancel"]
        ack = response["attention"]
        require(ack["done"] == [["DONE", 32, 0, 0]]
                and (ack["rows"] == 0 if group == "locks" else response["rows"] <= ack["rows"] < 1000),
                "missing or duplicate DONE_ATTN")
        require(response["callback"] in ("ECANCEL", "ECONNRESET")
                and report[group]["disconnect"]["callback"] == "ECLOSE", "missing driver cancellation")
    for action in ("cancel", "disconnect", "timeout"):
        result = report["locks"][action]
        require(result["rows"] == result["rowBytes"] == 0 and not result["metadata"]
                and result["callback"] != "ok", "lock wait sent a result")
        if action == "timeout":
            require(result["callback"] == 50002 and result["done"] == failure and result["errors"] == [50002],
                    "PG timeout missing 50002")
            continue
        require(not result["done"] and not result["errors"], "lock cancellation protocol")
        partial = report["stream"][action]
        require(partial["metadata"] and 1 <= partial["rows"] < 1000 and not partial["done"]
                and partial["rowBytes"] == partial["rows"] * 214 and partial["callback"] != "ok"
                and not partial["errors"], "partial group reported success")


def run(args):
    require(not args.out.exists(), "choose a fresh output path")
    require(not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT), "dirty candidate")
    inputs = source_files() | dict(gateway=args.binary.resolve())
    report = dict(format=8, revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT,
                                                    text=True).strip(), sha256=hashes(inputs))
    docs = reload.Documents.read(CATALOG)
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg), overlap.proxy(pg["PGPORT"]) as relay:
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fx.install(cid, small=True)
        admin(cid, """
            UPDATE public.customers SET customer_name=repeat('x',50) WHERE customer_id=1;
            INSERT INTO public.orders SELECT i,1,NULL FROM generate_series(1,1001) g(i);
        """)
        path = folder / "catalog.toml"
        reload.replace(path, docs.base)
        pg.update(PGPORT=str(relay.server_address[1]), POSQL_SQL_PROFILE="catalog-v1",
                  POSQL_CATALOG_FILE=str(path), POSQL_CATALOG_RELOAD="1")
        with g4.gateway(cert, pg, tds, login, binary=inputs["gateway"]) as service:
            service.get("/ready")
            report["bytes"] = boundaries(cid, service)
            report["locks"] = {act: locked(cid, service, act) for act in ("cancel", "disconnect", "timeout")}
            with stream(service) as client:
                client.send("late")
                report["late"] = client.receive()
            overlap.drained(cid)
            report["stream"] = {act: running(cid, service, relay, path, docs, act)
                                for act in ("resume", "cancel", "disconnect")}
            report["published_reloads"] = int(service.metric("catalog_reload_published_total"))
            report["rejected_reloads"] = int(service.metric("catalog_reload_rejected_total"))
            report["stream"]["shutdown"] = running(cid, service, relay, path, docs, "shutdown")
    report["sessions_after"] = 0
    require(report["sha256"] == hashes(inputs), "changed LIFE-98 inputs")
    verify(report)
    save(args.out, report)
    print("PASS LIFE-98, 1000/1001 children, 1 MiB ±1, v8 reload")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
