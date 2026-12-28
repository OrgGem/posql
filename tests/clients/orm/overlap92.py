#!/usr/bin/env python3
"""Observe old readers on versioned catalogs. Never terminate or read TLS."""
from contextlib import contextmanager, suppress
from datetime import datetime, timezone
from pathlib import Path
import signal
import socket
import socketserver
import subprocess as sp
import tempfile
import threading

import reload as lab
from g92 import CATALOG, ROOT, TEDIOUS, g4, g7_lab, g91, hashes, require, save
from smoke import admin, lab_env, postgres

JS = TEDIOUS.with_name("overlap92.mjs")
EXTRA = lab.EXTRA.replace("104", "105").replace("sort_key", "another")


class Hold:
    # Bound only bytes sent *after* releasing the query. This leaves login
    # and control traffic alone. Signal instead of sleeping at the boundary.
    def __init__(self):
        self.armed = threading.Event()
        self.blocked = threading.Event()
        self.release = threading.Event()


class Relay(socketserver.ThreadingTCPServer):
    daemon_threads = True

    def designate(self):
        self.chosen = Hold()
        return self.chosen


class Handler(socketserver.BaseRequestHandler):
    def handle(self):
        hold = self.server.chosen
        self.server.chosen = None
        with socket.create_connection((g4.HOST, self.server.port)) as pg:
            stop = threading.Event()

            def forward(src, dst, gate):
                budget = 65536
                try:
                    while data := src.recv(8192):
                        if gate and gate.armed.is_set() and not gate.release.is_set():
                            part, data = data[:budget], data[budget:]
                            dst.sendall(part)
                            budget -= len(part)
                            if not budget:
                                gate.blocked.set()
                                while not gate.release.wait(0.05):
                                    if stop.is_set():
                                        return
                        if data:
                            dst.sendall(data)
                except OSError:
                    pass  # Expected when either TLS peer closes during cancellation.
                finally:
                    stop.set()
                    for sock in [src, dst]:
                        with suppress(OSError):
                            sock.shutdown(socket.SHUT_RDWR)

            down = threading.Thread(target=forward, args=(pg, self.request, hold), daemon=True)
            down.start()
            forward(self.request, pg, None)
            down.join(timeout=2)


@contextmanager
def proxy(port):
    with Relay((g4.HOST, 0), Handler) as relay:
        relay.chosen = None
        relay.port = int(port)
        thread = threading.Thread(target=relay.serve_forever, daemon=True)
        thread.start()
        try:
            yield relay
        finally:
            relay.shutdown()
            thread.join(timeout=2)


@contextmanager
def stream(cid, service, relay, key):
    hold = relay.designate()
    mode = "paged" if relay.paged else "scoped" if relay.scoped else "flat"
    with sp.Popen(["node", JS, key, mode], env=lab_env() | service.client, bufsize=0,
                  stdin=sp.PIPE, stdout=sp.PIPE) as process:
        try:
            client = lab.Session(process)
            client.expect("ready")
            hold.armed.set()
            client.send("start")
            client.expect("first")
            require(hold.blocked.wait(2), "PG response was not paused")
            in_flight(cid, relay.scoped)
            yield client, hold
            require(process.wait(timeout=4) == 0, "observer exit")
        finally:
            hold.release.set()
            if process.poll() is None:
                process.kill()


def in_flight(cid, scoped):
    sql = """
      SELECT count(*) FROM pg_stat_activity a JOIN pg_stat_ssl s USING(pid)
      WHERE a.usename='posql_reader' AND a.application_name='posql-poc'
        AND s.ssl AND a.xact_start IS NOT NULL
        AND EXISTS (SELECT 1 FROM pg_locks l WHERE l.pid=a.pid AND l.granted
          AND l.mode='AccessShareLock' AND l.relation='public.customers'::regclass)
    """
    if scoped:
        sql += """ AND EXISTS (SELECT 1 FROM pg_locks l WHERE l.pid=a.pid AND l.granted
                     AND l.mode='AccessShareLock' AND l.relation='public.orders'::regclass)"""
    require(admin(cid, sql) == '1', "expected one live reader transaction with relation lock")


def drained(cid):
    g4.connections(cid, 0, seconds=7)
    require(admin(cid, """SELECT count(*) FROM pg_stat_activity a
        WHERE a.usename='posql_reader' AND (a.xact_start IS NOT NULL
        OR EXISTS (SELECT 1 FROM pg_locks l WHERE l.pid=a.pid))""") == '0', "unreleased PG transaction")


def complete(cid, service, relay, path, epoch, old, document, new):
    with stream(cid, service, relay, old) as (client, hold), \
            lab.session(service) as idle, lab.session(service, pause=True) as pending:
        require(service.metric("catalog_epoch") == epoch - 1, "old epoch")
        if relay.paged and epoch == 2:
            # Pause after ROW 1 while the old PG transaction still owns both locks.
            original = path.read_text()
            for text, status in [(original, "unchanged"), ("format = [", "rejected"),
                                 (original.replace("[[joins]]\nfrom = [70, 702]\nto = [40, 401]", ""), "rejected")]:
                lab.hup(service, path, text, status, epoch - 1)
                in_flight(cid, relay.scoped)
                service.get("/live")
                service.get("/ready", 503)  # Both session slots belong to old readers.
        lab.hup(service, path, document, "published", epoch, times=4)
        idle.expect("closed")
        g4.eventually(lambda: service.metric("sessions_active") == 1, "idle slot not released")
        pending.send("resume")
        pending.expect("ready")
        if new == "renamed":
            pending.read("added", 50001)
        pending.send(new)
        pending.expect(dict(labels=[lab.RESPONSES[new]["labels"][0]],
                            rows=[[i] for i in range(1, 1001)]))
        pending.send("stop")
        pending.expect("closed")
        in_flight(cid, relay.scoped)
        client.send("resume")
        hold.release.set()
        outcome = client.receive()
        # A server-initiated close can trigger Tedious' connection-level
        # ESOCKET. Accept it only after DONE and a successful query callback.
        require(outcome["closed"] and outcome["metadata"] and outcome["callback"] == "success"
                and outcome["rows"] == 1000 and outcome["done"] == [[1000, False]]
                and outcome["events"][:2] == ["done", "callback"]
                and outcome["errors"] in [[], ["ESOCKET"]], f"incomplete old response {outcome}")
    drained(cid)
    print("PASS", new, epoch, outcome, flush=True)
    return dict(action=new, prior_epoch=epoch-1, current_epoch=epoch, old=outcome,
                live_old_transaction_after_publish=True, idle_closed=True, prelogin_resumed=True,
                verified_new_rows=1000, sessions_after=0)


def interrupt(cid, service, relay, path, action, epoch, document=None):
    offset = service.log.stat().st_size
    with stream(cid, service, relay, "RankKey") as (client, _):
        require(service.metric("catalog_epoch") == epoch, "before interruption")
        if document:
            lab.hup(service, path, document, "published", epoch+1)
        else:
            service.process.terminate()
            g4.eventually(lambda: service.metric("draining") == 1, "missing SIGTERM drain")
        in_flight(cid, relay.scoped)
        client.send(action)
        outcome = client.receive()
        require(outcome["closed"] and outcome["metadata"] and 1 <= outcome["rows"] < 1000
                and outcome["callback"] != "success" and not outcome["done"],
                f"unexpected partial completion {outcome}")
    cause = "attention" if action == "cancel" else "disconnect"
    marker = f"pg_cancel_sent=true cause={cause}"
    if not document:
        require(service.process.wait(timeout=12) == 0, "unclean SIGTERM exit")
    g4.eventually(lambda: marker in service.log.read_text()[offset:], f"missing {cause}")
    drained(cid)
    print("PASS", "reload" if document else "SIGTERM", cause, outcome, flush=True)
    return dict(signal="SIGHUP" if document else "SIGTERM", epoch=epoch, outcome=outcome,
                live_reader_during_signal=True, pg_cancel_sent=True, cause=cause, sessions_after=0)


def run(out, version, binary):
    import fixture93 as fx
    import fixture94 as orders
    import fixture95 as shipments
    catalog = {2: CATALOG, 3: fx.CATALOG, 4: orders.CATALOG, 5: shipments.CATALOG,
               6: CATALOG.with_name("lab-v6.toml")}[version]
    docs = lab.Documents.read(catalog)
    new = docs.renamed.replace(', rename_from = "SortKey"', "")
    reuse = new.replace('\n]\n', ',\n' + EXTRA + '\n]\n', 1)
    allowed = reuse.replace('name = "SortKey"', 'name = "Allowed"')
    final = allowed.replace('name = "Allowed"', 'name = "FinalName", rename_from = "Allowed"')
    require(not out.exists(), "use a fresh output file")
    files = dict(observer=Path(__file__), client=JS, harness=Path(lab.__file__),
                 session=lab.JS, connection=JS.with_name("connection92.mjs"), catalog=catalog,
                 node_lock=JS.with_name("package-lock.json"), gateway=binary)
    if version >= 4:
        files.update(orders=orders.DDL, products=fx.DDL)
    if version >= 5:
        files.update(shipments=shipments.DDL)
    rev = sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    report = dict(format=version, revision=rev, sha256=hashes(files), started_utc=datetime.now(timezone.utc).isoformat(),
                  node=sp.check_output(["node","--version"], text=True).strip(),
                  method="TLS both hops, one PG response paused after 65536 ciphertext bytes, first TDS row observed",
                  columns=16 if version >= 5 else 8, fixture_rows=1000, replay=[], interruptions=[])
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg), proxy(pg["PGPORT"]) as relay:
        relay.scoped = version >= 5
        relay.paged = version == 6
        if relay.paged:
            report.update(page_size=1000, old_reader_checks=["same", "malformed", "graph", "add", "rename"])
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        g91.declare_schema(cid)
        if version >= 3:
            fx.products(cid)
        if version >= 4:
            admin(cid, orders.DDL.read_text())
        if relay.scoped:
            admin(cid, shipments.DDL.read_text())
        admin(cid, """
            ALTER TABLE public.customers ADD COLUMN another int;
            INSERT INTO public.customers(customer_id) SELECT generate_series(4,1000);
            UPDATE public.customers SET customer_name=lpad(customer_id::text,50,'x'), sort_key=customer_id;
        """)
        report["postgres"] = admin(cid, "SHOW server_version")
        path = folder / "catalog.toml"
        lab.replace(path, docs.base)
        pg.update(PGPORT=str(relay.server_address[1]), POSQL_SQL_PROFILE="catalog-v1",
                  POSQL_CATALOG_FILE=str(path), POSQL_CATALOG_RELOAD="1")
        with g4.gateway(cert, pg, tds, login, binary=binary) as service:
            service.get("/ready")
            report["replay"].append(complete(cid, service, relay, path, 2, "Id" if relay.scoped else "Name", docs.added, "added"))
            report["replay"].append(complete(cid, service, relay, path, 3, "SortKey", docs.renamed, "renamed"))
            lab.hup(service, path, reuse, "rejected", 3)
            report["interruptions"].append(interrupt(cid, service, relay, path, "cancel", 3, allowed))
            report["retired_name_rejected_then_fresh_name_accepted_same_physical_column"] = True
            report["interruptions"].append(interrupt(cid, service, relay, path, "disconnect", 4, final))
            require(service.metric("catalog_reload_published_total") == 4, "duplicate publication")
            report["interruptions"].append(interrupt(cid, service, relay, path, "cancel", 5))
        lab.replace(path, final)
        with g4.gateway(cert, pg, tds, login, binary=binary) as service:
            service.get("/ready")
            report["interruptions"].append(interrupt(cid, service, relay, path, "disconnect", 1))
    require(hashes(files) == report["sha256"], "observer inputs changed")
    report["finished_utc"] = datetime.now(timezone.utc).isoformat()
    save(out, report)
    print("PASS live old result after publication, name history, cancellations during reload or shutdown")


if __name__ == "__main__":
    run(**vars(lab.arguments(__doc__)))
