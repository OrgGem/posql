#!/usr/bin/env python3
"""LIFE-97 / TEXT-97. Disposable loopback TLS, real Tedious and controlled PG transactions."""
import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import subprocess as sp
import tempfile

import fixture95 as fx
import overlap92 as overlap
import reload
import stream93
import stream95
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, lab_env, postgres

CLIENT = reload.JS.with_name("life97.mjs")
CATALOG = fx.CATALOG.with_name("lab-v7.toml")
PREVIOUS = CATALOG.with_name("lab-v6.toml")
TEXT = [
    ("exact", 2), ("wildcard", None), ("space", 1), ("lower", 1), ("decomposed", 1),
    ("special", 1), ("slash", 1), ("units50", 1), ("units51", None), ("wrong-width", None),
    ("no-pattern", None), ("unescaped", None), ("bracket", None), ("dangling", None),
    ("missing-escape", None), ("no-policy", None), ("shared-equality", None),
    ("repeated-pattern", 1), ("recover", 2)
]


def fixture(cid):
    stream95.fixture(cid)
    admin(cid, """
        UPDATE public.customers SET customer_name='Huế ' WHERE customer_id=1;
        INSERT INTO public.customers(customer_id,customer_name) VALUES
          (4,'%_[sale'),(5,chr(92)||'sale'),(6,repeat('😀',24)||'x'),(7,NULL),
          (8,'Hue'||chr(770)||chr(769)),(9,'huế');
    """)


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


def text(service, mode):
    before = service.metric("queries_started_total")
    rejected = service.metric("queries_rejected_total")
    checks = json.loads(sp.check_output(["node", CLIENT, mode], env=lab_env() | service.client,
                                        text=True, timeout=25))
    count = sum(r["status"] == 0 for r in checks)
    require(service.metric("queries_started_total") == before + count and
            service.metric("queries_rejected_total") == rejected + len(checks) - count,
            "prefix refusal reached PostgreSQL")
    return checks


def cancelled(service, offset, action):
    cause = "attention" if action == "cancel" else "disconnect"
    marker = f"pg_cancel_sent=true cause={cause}"
    g4.eventually(lambda: marker in service.log.read_text()[offset:], f"missing {cause} cancellation")


def locked(cid, service, action):
    offset = service.log.stat().st_size
    with stream(service) as client, reload.barrier(cid) as wait:
        client.send("lock")
        wait(1)
        if action != "timeout":
            client.send(action)
        result = client.receive()
        wait(0)
    if action != "timeout":
        cancelled(service, offset, action)
    overlap.drained(cid)
    print("PASS lock", action, result, flush=True)
    return result


def running(cid, service, relay, path, docs, action):
    # Intercept no plaintext. Pause the PG-to-gateway ciphertext only after
    # the first TDS row can be read, then check both relation locks and TLS.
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
                                  docs.base.replace('prefix = "ordinal"', 'prefix = "unknown"'),
                                  docs.base.replace(', prefix = "ordinal"', "")):
                    reload.hup(service, path, candidate, "rejected", 1)
                reload.hup(service, path, docs.added, "published", 2)
                with reload.session(service) as fresh:
                    fresh.send("added")
                    fresh.expect(dict(labels=["SortKey"], rows=[[None], [2], [1]] + [[None]] * 6))
                    fresh.send("stop")
                    fresh.expect("closed")
            elif action == "cancel":
                reload.hup(service, path, docs.renamed, "published", 3)
            else:
                service.process.terminate()
                g4.eventually(lambda: service.metric("draining") == 1, "SIGTERM did not drain")
            overlap.in_flight(cid, True)
            client.send(action)
            if action == "resume":
                hold.release.set()
            result = client.receive()
        finally:
            hold.release.set()
    if action == "disconnect":
        require(service.process.wait(timeout=12) == 0, "unclean SIGTERM")
    if action != "resume":
        cancelled(service, offset, action)
    overlap.drained(cid)
    print("PASS stream", action, result, flush=True)
    return result


def verify(report):
    require(report["format"] == 7 and report["sessions_after"] == 0
            and report["rejected_reloads"] == 3 and report["published_reloads"] == 2, "LIFE-97 reload")
    require(report["text"] == [dict(test=name, status=50001 if n is None else 0, rows=n or 0)
                               for name, n in TEXT], "TEXT-97 result or recovery")
    require(report["legacy"] == [dict(test="v6-refusal", status=50001, rows=0),
                                 dict(test="v6-equality", status=0, rows=2)], "v6 rollback failed")
    require([(r["rows"], r["rowBytes"], r["error"]) for r in report["bytes"]["reports"]] ==
            [(215, 1048575, None), (215, 1048576, None), (215, 1048576, None), (214, 1044962, 50002)],
            "1 MiB row byte boundary")
    for action in ("cancel", "disconnect", "timeout"):
        result = report["locks"][action]
        require(result["rows"] == 0 and not result["metadata"] and result["callback"] != "ok",
                "lock wait produced a successful result")
        if action == "timeout":
            require(result["callback"] == 50002 and result["done"] == [["proc", None, False, None]],
                    "PG statement timeout missing 50002")
        else:
            require(not result["done"], "lock cancellation reported success")
    page = report["stream"]["resume"]
    require(page["metadata"] and page["rows"] == 1000 and page["callback"] == "ok"
            and page["done"] == [["in", 1000, True], ["proc", None, False, 0]], "incomplete old page")
    for action in ("cancel", "disconnect"):
        partial = report["stream"][action]
        require(partial["metadata"] and 1 <= partial["rows"] < 1000 and not partial["done"]
                and partial["callback"] != "ok", "partial stream completed")
    late = report["late"]
    require(late["metadata"] and late["rows"] == 1000 and late["callback"] == 50002
            and late["done"] == [["proc", None, False, None]], "1,001 row overflow silently truncated")


def run(args):
    require(not args.out.exists(), "choose a fresh output path")
    require(not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT), "dirty candidate")
    inputs = dict(gateway=args.binary.resolve(), catalog=CATALOG, previous=PREVIOUS,
                  client=CLIENT, script=Path(__file__), connection=CLIENT.with_name("connection92.mjs"),
                  node_lock=CLIENT.with_name("package-lock.json"), relay=Path(overlap.__file__),
                  reload=Path(reload.__file__), session=reload.JS, bytes=stream93.CLIENT,
                  fixture=Path(stream95.__file__))
    report = dict(format=7, revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT,
                                                    text=True).strip(), sha256=hashes(inputs))
    docs = reload.Documents.read(CATALOG)
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg), overlap.proxy(pg["PGPORT"]) as relay:
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fixture(cid)
        path = folder / "catalog.toml"
        reload.replace(path, docs.base)
        pg.update(PGPORT=str(relay.server_address[1]), POSQL_SQL_PROFILE="catalog-v1",
                  POSQL_CATALOG_FILE=str(path), POSQL_CATALOG_RELOAD="1")
        with g4.gateway(cert, pg, tds, login, binary=inputs["gateway"]) as service:
            service.get("/ready")
            report["text"] = text(service, "text")
            overlap.drained(cid)
            print("PASS TEXT-97", len(report["text"]), flush=True)
            report["locks"] = {act: locked(cid, service, act) for act in ("cancel", "disconnect", "timeout")}
            with stream(service) as client:
                client.send("late")
                report["late"] = client.receive()
            overlap.drained(cid)
            report["bytes"] = json.loads(sp.check_output(["node", stream93.CLIENT, "bytes"],
                                                         env=lab_env() | service.client, text=True, timeout=35))
            overlap.drained(cid)
            report["stream"] = {act: running(cid, service, relay, path, docs, act)
                                for act in ("resume", "cancel")}
            report["published_reloads"] = int(service.metric("catalog_reload_published_total"))
            report["rejected_reloads"] = int(service.metric("catalog_reload_rejected_total"))
            report["stream"]["disconnect"] = running(cid, service, relay, path, docs, "disconnect")
        reload.replace(path, PREVIOUS.read_text())
        with g4.gateway(cert, pg, tds, login, binary=inputs["gateway"]) as service:
            service.get("/ready")
            report["legacy"] = text(service, "legacy")
        overlap.drained(cid)
    report["sessions_after"] = 0
    require(report["sha256"] == hashes(inputs), "changed LIFE-97 inputs")
    verify(report)
    save(args.out, report)
    print("PASS LIFE-97 and v6 rollback")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
