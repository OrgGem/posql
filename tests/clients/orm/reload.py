#!/usr/bin/env python3
"""Controlled TLS sessions and PostgreSQL barriers for catalog formats 2–6."""
import argparse
from contextlib import contextmanager
from dataclasses import dataclass
import json
from pathlib import Path
import select
import signal
import subprocess as sp
import tempfile
import tomllib

from g92 import CATALOG, FILES, ROOT, TEDIOUS, execute, g4, g7_lab, g91, hashes, require, save
from smoke import admin, lab_env, monitor, postgres

JS = TEDIOUS.with_name("session92.mjs")
BOUNDS = TEDIOUS.with_name("boundaries.mjs")
EXTRA = '  { id = 104, name = "SortKey", column = "sort_key", pg = "int4", tds = "int", nullable = true }'


@dataclass(frozen=True)
class Documents:
    base: str
    added: str
    renamed: str
    version: int

    @classmethod
    def read(cls, catalog):
        base = catalog.read_text()
        added = base.replace('\n]\n', ',\n' + EXTRA + '\n]\n', 1)
        renamed = added.replace('name = "SortKey"', 'name = "RankKey", rename_from = "SortKey"')
        return cls(base, added, renamed, tomllib.loads(base)["format"])


WAITING = """SELECT count(*) FROM pg_stat_activity
             WHERE usename='posql_reader' AND wait_event_type='Lock'"""
RESPONSES = {
    "page": dict(labels=["CustomerId"], rows=[[2], [3]]),
    "shipped": dict(labels=["OrderId"], rows=[]),
    "unmatched": dict(labels=["CustomerId"], rows=[[1], [2], [3]]),
    "old": dict(labels=["Id"], rows=[[1], [2], [3]]),
    "join": dict(labels=["Id", "Code"], rows=[[1, None], [2, "North"], [3, "South"]]),
    "added": dict(labels=["SortKey"], rows=[[None], [2], [1]]),
    "renamed": dict(labels=["RankKey"], rows=[[None], [2], [1]])
}


class Session:
    def __init__(self, process):
        self.p = process

    def send(self, key):
        self.p.stdin.write((key + "\n").encode())

    def receive(self):
        require(select.select([self.p.stdout], [], [], 12)[0], "session stalled")
        line = self.p.stdout.readline()
        require(line, "client exited unexpectedly")
        return json.loads(line)

    def expect(self, expected):
        observed = self.receive()
        require(observed == expected, f"response mismatch: {observed}")

    def read(self, key, error=None):
        self.send(key)
        if error:
            result = self.receive()
            require(result["error"] == error and not result["rows"], f"wrong rejection {result}")
        else:
            self.expect(RESPONSES[key])


@contextmanager
def session(service, *, pause=False):
    with sp.Popen(["node", JS, "pause" if pause else "plain"], env=lab_env() | service.client, bufsize=0,
                  stdin=sp.PIPE, stdout=sp.PIPE) as process:
        try:
            client = Session(process)
            client.expect("tls" if pause else "ready")
            yield client
            if process.poll() is None:
                process.stdin.close()
            require(process.wait(timeout=12) == 0, "client exit")
        finally:
            if process.poll() is None:
                process.kill()


@contextmanager
def barrier(cid):
    with monitor(cid) as lock, monitor(cid) as observe:
        lock("BEGIN; LOCK TABLE public.customers IN ACCESS EXCLUSIVE MODE; SELECT 1;")
        try:
            yield lambda n: g4.eventually(lambda: observe(WAITING + ";") == str(n),
                                          f"expected {n} waiting PG requests", seconds=7 if n == 0 else 3)
        finally:
            lock("ROLLBACK; SELECT 1;")


def replace(path, contents):
    temp = path.with_suffix(".next")
    temp.write_text(contents)
    temp.replace(path)


def hup(service, path, contents, status, epoch, *, times=1, block=None):
    replace(path, contents)
    metric = f"catalog_reload_{status}_total"
    before = service.metric(metric)
    for _ in range(times):
        service.process.send_signal(signal.SIGHUP)
    if block:
        block()
    g4.eventually(lambda: service.metric(metric) == before + 1, f"expected {status} epoch {epoch}", seconds=8)
    require(service.metric("catalog_epoch") == epoch, "publication mismatch")


def invalid(cid, service, path, docs):
    wrong = {
        "syntax": "format = [",
        "role": docs.base.replace("posql_reader", "wrong_role"),
        "id": docs.base.replace("id = 102", "id = 109"),
        "physical": docs.base.replace('column = "customer_name"', 'column = "new_name"'),
        "policy": docs.base.replace("eq_cs_as_space", "project"),
        "rename": docs.renamed.replace('rename_from = "SortKey"', 'rename_from = "Unknown"')
                         .replace('name = "Name"', 'name = "NewName", rename_from = "Absent"'),
        "missing_column": docs.added.replace('column = "sort_key"', 'column = "absent"'),
        "missing_table": docs.base + """
[[tables]]
id = 80
logical = ["dbo", "Absent"]
physical = ["public", "absent"]
primary_key = [801]
permissions = ["select"]
columns = [{ id = 801, name = "Id", column = "id", pg = "int4", tds = "int", nullable = false }]
"""
    }
    if docs.version > 2:
        wrong.update(version=CATALOG.read_text(),
                     price=docs.base.replace("(12,2)", "(12,3)"),
                     scale=docs.base.replace("timestamp(3)", "timestamp(2)").replace("datetime2(3)", "datetime2(2)"),
                     width=docs.base.replace("varbinary(16)", "varbinary(17)"))
    else:
        from fixture93 import CATALOG as next_version
        wrong.update(version=next_version.read_text())
    if docs.version >= 4:
        from fixture93 import CATALOG as previous
        wrong.update(version=previous.read_text(),
                     composite_pk=docs.base.replace("primary_key = [501, 502]", "primary_key = [502, 501]"),
                     remove_edge=docs.base.replace("[[joins]]\nfrom = [40, 403]\nto = [40, 401]", ""))
    if docs.version >= 5:
        wrong.update(version=docs.base.replace(f"format = {docs.version}", f"format = {docs.version-1}"),
                     nested_edge=docs.base.replace("[[joins]]\nfrom = [70, 702]\nto = [40, 401]", ""))
    if docs.version == 6:
        wrong.update(future=docs.base.replace("format = 6", "format = 7"))
    for label, candidate in wrong.items():
        require(candidate != docs.base, f"ineffective negative case {label}")
    with session(service) as idle:
        idle.read("old")
        for text in [docs.base, docs.base.replace('id = 1, name = "Sales"', 'name = "Sales", id = 1')]:
            hup(service, path, text, "unchanged", 1)
            idle.read("join")
        for label, text in wrong.items():
            hup(service, path, text, "rejected", 1)
            idle.read("old")
            print("rejected", label)
        with barrier(cid) as wait:
            hup(service, path, docs.added, "rejected", 1, block=lambda: wait(1))
        idle.read("added", 50001)
        idle.read("join")
        idle.send("stop")
        idle.expect("closed")
    service.get("/ready")
    return list(wrong) + ["probe_timeout"]


def publish(cid, service, path, docs):
    query = {5: "unmatched", 6: "page"}.get(docs.version, "join")
    with session(service, pause=True) as pending, session(service) as active, session(service) as idle:
        active.read(query)
        idle.read("old")
        replace(path, docs.added)
        with barrier(cid) as wait:
            active.send(query)
            wait(1)
            service.process.send_signal(signal.SIGHUP)
            wait(2)
            require(service.metric("catalog_epoch") == 1, "published before verification")
            service.get("/live")
        active.expect(RESPONSES[query])
        idle.expect("closed")
        active.expect("closed")
        g4.connections(cid, 0)
        pending.send("resume")
        pending.expect("ready")
        pending.read("added")
        pending.send("stop")
        pending.expect("closed")
    require(service.metric("catalog_epoch") == 2, "missing first publish")
    with session(service) as reader:
        reader.read("added")
        hup(service, path, docs.renamed, "published", 3, times=4)
        reader.expect("closed")
    with session(service) as reader:
        reader.read("added", 50001)
        reader.read("renamed")
        # Drop the marker. The retired name must remain reserved for this process.
        copy = docs.renamed.replace(', rename_from = "SortKey"', "")
        reuse = copy.replace('\n]\n', ',\n' + EXTRA.replace("104", "105").replace("sort_key", "another")
                             + '\n]\n', 1)
        hup(service, path, reuse, "rejected", 3)
        hup(service, path, docs.renamed.replace("RankKey", "NewName"), "rejected", 3)
        reader.read("renamed")
        reader.send("stop")
        reader.expect("closed")
    require(service.metric("catalog_reload_published_total") == 2, "duplicate publication")
    service.get("/ready")
    g4.connections(cid, 0)
    print("PASS old read, idle retirement, additive change, rename, reuse, coalesced signals")


def drift(cid, service, path, docs):
    drop = "ALTER TABLE public.customers DROP CONSTRAINT customers_region_id_fkey"
    add = "ALTER TABLE public.customers ADD FOREIGN KEY(region_id) REFERENCES public.regions"
    checks = {
        "dropped_fk": (drop, add),
        "pending_fk": (drop + "; " + add + " NOT VALID",
                       "ALTER TABLE public.customers VALIDATE CONSTRAINT customers_region_id_fkey"),
        "left": ("REVOKE SELECT ON public.customers FROM posql_reader",
                 "GRANT SELECT ON public.customers TO posql_reader"),
        "right": ("REVOKE SELECT ON public.regions FROM posql_reader",
                  "GRANT SELECT ON public.regions TO posql_reader"),
        "collation": ('ALTER TABLE public.regions ALTER region_code TYPE varchar(50) COLLATE "C"',
                      'ALTER TABLE public.regions ALTER region_code TYPE varchar(50) COLLATE "default"'),
        "write": ("CREATE ROLE writer; GRANT UPDATE(sort_key) ON public.customers TO writer;"
                  "GRANT writer TO posql_reader", "REVOKE writer FROM posql_reader")
    }
    if docs.version >= 5:
        checks.update(
            shipments_fk=("ALTER TABLE public.shipments DROP CONSTRAINT shipments_order_id_fkey",
                          "ALTER TABLE public.shipments ADD FOREIGN KEY(order_id) REFERENCES public.orders"),
            shipments_grant=("REVOKE SELECT ON public.shipments FROM posql_reader",
                             "GRANT SELECT ON public.shipments TO posql_reader"))
    for label, (apply, undo) in checks.items():
        query = "shipped" if label.startswith("shipments_") else "join"
        with session(service) as reader:
            reader.read(query)
            admin(cid, apply)
            try:
                hup(service, path, docs.renamed, "rejected", 3)
                service.get("/live")
                service.get("/ready", 503)
                reader.read(query, 50002)
                reader.expect("closed")
            finally:
                admin(cid, undo)
        service.get("/ready")
        g4.connections(cid, 0)
        print("PASS fail closed and restore", label)
    return list(checks)


def interrupt(cid, service, path, docs):
    for action in ["cancel", "stop"]:
        before = service.metric("cancellations_total")
        with session(service) as reader, barrier(cid) as wait:
            reader.send({5: "unmatched", 6: "page"}.get(docs.version, "old"))
            wait(1)
            reader.send(action)
            if action == "cancel":
                result = reader.receive()
                require(result["error"] in {"ECANCEL", "ECONNRESET"} and not result["rows"], f"unexpected ATTENTION {result}")
            else:
                outcome = reader.receive()
                if outcome != "closed":
                    require(outcome.get("error") and not outcome["rows"], "false success on disconnect")
                    reader.expect("closed")
            if action == "cancel":
                reader.expect("closed")
            wait(0)
        g4.connections(cid, 0)
        require(service.metric("cancellations_total") == before + 1, "missing cancellation")
        cause = "attention" if action == "cancel" else "disconnect"
        marker = f"pg_cancel_sent=true cause={cause}"
        g4.eventually(lambda: marker in service.log.read_text(), f"missing {cause} cancellation")
        print("PASS", action)
    admin(cid, """
        INSERT INTO public.customers(customer_id) VALUES (-2147483648), (2147483647);
        INSERT INTO public.customers(customer_id) SELECT generate_series(4,999);
    """)
    [bounds] = execute(cid, service.client, ["node", BOUNDS])
    require(bounds == dict(nullInt=True, extremes=True, duplicateInit=50001, recovered=True,
                           top=1000, partial=1000, overflow=50002, closed=True), "missing boundary")
    with barrier(cid) as wait:
        replace(path, docs.renamed.replace('name = "RankKey", rename_from = "SortKey"',
                                      'name = "NewName", rename_from = "RankKey"'))
        service.process.send_signal(signal.SIGHUP)
        wait(1)
        service.process.terminate()
        # A disconnected PG probe can wait for statement_timeout (5s) before seeing EOF.
        require(service.process.wait(timeout=12) == 0, "shutdown failed")
        wait(0)
    g4.connections(cid, 0)
    log = service.log.read_text()
    require(log.count("catalog_reload=published") == 2 and "epoch=4" not in log, "late publication")
    return bounds


def arguments(description):
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--binary", type=Path, default=g91.GATEWAY)
    fmt = parser.add_mutually_exclusive_group()
    fmt.add_argument("--format3", dest="version", action="store_const", const=3)
    fmt.add_argument("--format4", dest="version", action="store_const", const=4)
    fmt.add_argument("--format5", dest="version", action="store_const", const=5)
    fmt.add_argument("--format6", dest="version", action="store_const", const=6)
    parser.set_defaults(version=2)
    return parser.parse_args()


def run(out, version, binary):
    import fixture93 as fx
    import fixture94 as orders
    import fixture95 as shipments
    require(not out.exists(), "choose a fresh report path")
    files = FILES | dict(reload=Path(__file__), session=JS, boundaries=BOUNDS, gateway=binary,
                         catalog93=fx.CATALOG, products=fx.DDL)
    if version >= 4:
        files.update(catalog94=orders.CATALOG, orders=orders.DDL)
    if version >= 5:
        files.update(catalog95=shipments.CATALOG, shipments=shipments.DDL)
    if version == 6:
        files.update(catalog96=CATALOG.with_name("lab-v6.toml"))
    docs = Documents.read({2: CATALOG, 3: fx.CATALOG, 4: orders.CATALOG,
                           5: shipments.CATALOG, 6: CATALOG.with_name("lab-v6.toml")}[version])
    report = dict(format=version, sha256=hashes(files), revision=sp.check_output(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip())
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        g91.declare_schema(cid)
        fx.products(cid)
        if version >= 4:
            admin(cid, orders.DDL.read_text())
        if version >= 5:
            admin(cid, shipments.DDL.read_text())
        path = folder / "catalog.toml"
        replace(path, docs.base)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(path))
        with g4.gateway(cert, pg, tds, login, binary=binary) as service:
            service.get("/ready")
            replace(path, docs.added)
            service.process.send_signal(signal.SIGHUP)
            with session(service) as reader:
                reader.read("added", 50001)
                reader.read("join")
                reader.send("stop")
                reader.expect("closed")
            require(service.metric("catalog_epoch") == 1, "reload unexpectedly enabled")
            service.process.terminate()
            require(service.process.wait(timeout=12) == 0, "shutdown failed")
        g4.connections(cid, 0)
        print("PASS reload disabled")
        replace(path, docs.base)
        pg.update(POSQL_CATALOG_RELOAD="1")
        with g4.gateway(cert, pg, tds, login, binary=binary) as service:
            service.get("/ready")
            report["rejected"] = invalid(cid, service, path, docs)
            publish(cid, service, path, docs)
            report["drift"] = drift(cid, service, path, docs)
            report["bounds"] = interrupt(cid, service, path, docs)
    require(report["sha256"] == hashes(files), "inputs changed")
    report.update(disabled=True, epochs=[1, 2, 3], unchanged=True, idle_closed=True, active_completed=True, login_resumed=True,
                  signals_coalesced=True, prevented_reuse=True, cancelled=True, disconnect=True,
                  shutdown_during_probe=True, sessions_after=0)
    save(out, report)
    print("PASS live TLS reload, PG drift, cancellation, shutdown")


if __name__ == "__main__":
    run(**vars(arguments(__doc__)))
