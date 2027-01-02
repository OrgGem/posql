#!/usr/bin/env python3
"""LIFE-99. Exercise intact and interrupted typed streams through Tedious/TLS."""
import argparse
from contextlib import contextmanager
from itertools import product
from pathlib import Path
import re
import subprocess as sp
import tempfile

import fixture95 as fx
import life98
import overlap92 as relay
import reload
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, lab_env, monitor, postgres

CLIENT = life98.CLIENT.with_name("life99.mjs")
CATALOG = fx.CATALOG.with_name("lab-v9.toml")
PREVIOUS = life98.CATALOG
CANCEL = re.compile(r"^session=(\d+) request=(\d+) pg_cancel_sent=true cause=(\w+) write_pending=false$", re.M)
ACK = re.compile(r"^session=(\d+) request=(\d+) profile=done_attn flushed=true rpc=(\w+) nocount=(\w+)$", re.M)
MODES = ("batch", "rpc")
COUNTS = ("on", "off")
PHASES = ("lock", "stream")
WAIT = """SELECT count(*) FROM pg_stat_activity a JOIN pg_locks l USING(pid)
          WHERE a.usename='posql_reader' AND NOT l.granted AND l.relation='public.products'::regclass;"""


@contextmanager
def session(service, mode="rpc", count="off", *, driver=CLIENT):
    with sp.Popen(["node", driver, mode, count], env=lab_env() | service.client,
                  stdin=sp.PIPE, stdout=sp.PIPE, bufsize=0) as worker:
        try:
            client = reload.Session(worker)
            client.expect("ready")
            yield client
            require(worker.wait(timeout=5) == 0, "Tedious failed to exit cleanly")
        finally:
            if worker.poll() is None:
                worker.kill()


def locked(cid, service, action, mode, count):
    with session(service, mode, count) as client, monitor(cid) as lock, monitor(cid) as observe:
        lock("BEGIN; LOCK TABLE public.products IN ACCESS EXCLUSIVE MODE; SELECT 1;")
        try:
            client.send("lock")
            g4.eventually(lambda: observe(WAIT) == "1", "missing product lock wait")
            if action != "timeout":
                client.send(action)
            result = client.receive()
            g4.eventually(lambda: observe(WAIT) == "0", "reader still blocked", seconds=7)
        finally:
            lock("ROLLBACK; SELECT 1;")
    return result


def running(cid, service, proxy, action, mode, count, path=None):
    hold = proxy.designate()
    with session(service, mode, count) as client:
        try:
            hold.armed.set()
            client.send("stream")
            client.expect("first")
            require(hold.blocked.wait(3), "expected backpressure on PG stream")
            require(admin(cid, """
              SELECT count(*) FROM pg_stat_activity a JOIN pg_stat_ssl s USING(pid)
              WHERE a.usename='posql_reader' AND s.ssl AND a.xact_start IS NOT NULL AND
              (SELECT count(DISTINCT relation) FROM pg_locks l WHERE l.pid=a.pid AND l.granted
               AND mode='AccessShareLock' AND relation IN
                 ('public.products'::regclass,'public.order_lines'::regclass))=2
            """) == "1", "expected typed JOIN holding both locks")
            if action == "resume":
                docs = reload.Documents.read(CATALOG)
                for invalid in (PREVIOUS.read_text(), docs.base.replace('column = "price"', 'column = "missing"')):
                    reload.hup(service, path, invalid, "rejected", 1)
                reload.hup(service, path, docs.added, "published", 2)
                with reload.session(service) as fresh:
                    fresh.read("added")
                    fresh.send("stop")
                    fresh.expect("closed")
            elif action == "shutdown":
                service.process.terminate()
                g4.eventually(lambda: service.metric("draining") == 1, "SIGTERM did not start drain")
            client.send("resume" if action == "shutdown" else action)
            if action in ("resume", "shutdown"):
                hold.release.set()
            result = client.receive()
        finally:
            hold.release.set()
    if action == "shutdown":
        require(service.process.wait(timeout=12) == 0, "unclean shutdown")
    return result


def attempt(cid, service, proxy, phase, action, mode, count, lab):
    offset = service.log.stat().st_size
    if phase == "lock":
        result = locked(cid, service, action, mode, count)
    else:
        result = running(cid, service, proxy, action, mode, count)
    relay.drained(cid)
    return interruption_log(service, offset, lab, action, result)


def interruption_log(service, offset, lab, action, result):
    log = lambda: service.log.read_bytes()[offset:].decode()
    g4.eventually(lambda: bool(CANCEL.search(log())), "missing PG cancellation")
    if lab and action == "cancel":
        g4.eventually(lambda: bool(ACK.search(log())), "missing server writer proof")
    summary = log()
    cancellations = CANCEL.findall(summary)
    require(len(cancellations) == 1 and summary.count("pg_cancel_sent=") == 1, "expected one cancellation")
    sid, rid, cause = cancellations[0]
    return dict(session=int(sid), request=int(rid), cause=cause, writer=[list(m) for m in ACK.findall(summary)],
                response=result)


def cases():
    yield from product(PHASES, ("cancel",), MODES, COUNTS)
    yield from product(PHASES, ("disconnect",), ("rpc",), ("off",))


def exercise(cid, service, proxy, path, lab):
    result = {}
    service.get("/ready")
    result["bytes"] = life98.boundaries(cid, service)
    for key, mode in (("wide", "batch"), ("late", "rpc")):
        with session(service, mode) as client:
            client.send(key)
            result[key] = client.receive()
        relay.drained(cid)
    result["timeout"] = locked(cid, service, "timeout", "rpc", "off")
    relay.drained(cid)
    runs = result["interrupts"] = {}
    for args in cases():
        runs["-".join(args)] = attempt(cid, service, proxy, *args, lab)
        print("lab" if lab else "release", *args, flush=True)
    for mode, count in product(MODES, COUNTS):
        with session(service, mode, count) as client:
            client.send("complete")
            result[mode+"-"+count] = client.receive()
        relay.drained(cid)
    result["reload"] = running(cid, service, proxy, "resume", "rpc", "off", path)
    relay.drained(cid)
    result["published"] = int(service.metric("catalog_reload_published_total"))
    result["rejected"] = int(service.metric("catalog_reload_rejected_total"))
    result["epoch"] = int(service.metric("catalog_epoch"))
    result["log_dropped"] = int(service.metric("log_dropped_total"))
    result["log_errors"] = int(service.metric("log_errors_total"))
    result["shutdown"] = running(cid, service, proxy, "shutdown", "rpc", "off")
    relay.drained(cid)
    result["flushed"] = service.log.read_text().count("profile=done_attn")
    return result


def source_files():
    return life98.source_files() | dict(life99=Path(__file__), joined=CLIENT, v9=CATALOG)


def check_ack(item, lab, phase, action, mode, count):
    sid, rid, result = item["session"], item["request"], item["response"]
    cancel = action == "cancel"
    require(item["cause"] == ("attention" if cancel else "disconnect"), "wrong PG cancellation")
    expected = [[str(sid), str(rid), str(mode == "rpc").lower(), str(count == "on").lower()]]
    require(item["writer"] == (expected if lab and cancel else []), "missing, duplicate or unpaired writer ACK")
    rows = result["rows"]
    if phase == "lock":
        require(rows == 0 and not result["metadata"], "rows before lock")
    else:
        require(1 <= rows < 1000 and result["metadata"], "not interrupted during delivery")
    require(not result["done"] and not result["errors"], "interrupted request returned terminal success/error")
    if cancel:
        ack = result["ack"]
        require(ack["done"] == [["DONE", 32, 0, 0]] and
                (ack["rows"] == 0 if phase == "lock" else rows <= ack["rows"] < 1000),
                "missing or duplicate wire ACK")
        require(result["callback"] in ("ECANCEL", "ECONNRESET"), "driver missed cancellation")
    else:
        require("ack" not in result and result["callback"] == "ECLOSE", "unexpected disconnect ACK")


def verify(report):
    digests = report["sha256"]
    require(digests == hashes(source_files()) | dict(release=digests["release"], lab=digests["lab"])
            and digests["lab"] != digests["release"], "changed LIFE-99 sources or duplicate binaries")
    require(report["format"] == 9 and report["sessions_after"] == 0, "wrong LIFE-99 format or leaked session")
    for name in ("lab", "release"):
        lab = name == "lab"
        result = report[name]
        require(result["published"] == 1 and result["rejected"] == result["epoch"] == 2, "reload mismatch")
        require(result["flushed"] == (8 if lab else 0) and result["log_errors"] == result["log_dropped"] == 0,
                "unexpected ACK count or missing logs")
        interrupts = result["interrupts"]
        require(set(interrupts) == {"-".join(args) for args in cases()}, "missing interrupts")
        sessions = set()
        for args in cases():
            item = interrupts["-".join(args)]
            require(item["session"] > 0 and item["session"] not in sessions and item["request"] == 3,
                    "unexpected interrupted session")
            sessions.add(item["session"])
            check_ack(item, lab, *args)

        success = [["in",1000,True],["proc",None,False,0]]
        failure = [["proc",None,False,None]]
        for mode, count in product(MODES, COUNTS):
            n = 1000 if count == "off" else None
            done = [["plain",n,False]] if mode == "batch" else [["in",n,True],["proc",None,False,0]]
            require(result[mode+"-"+count] == dict(rows=1000, done=done, callback="ok", metadata=True, errors=[]),
                    "unexpected count or completion")
        for key in ("reload", "shutdown"):
            require(result[key] == dict(rows=1000, done=success, callback="ok", metadata=True, errors=[]),
                    "lost in-flight read during drain")
        for key in ("timeout", "late"):
            late = key == "late"
            require(result[key] == dict(rows=1000 if late else 0, metadata=late, errors=[50002],
                                        done=failure, callback=50002), "incorrect failed termination")
        for record, n, size, failed in zip(result["bytes"], [1000,1000,999],
                                         [1048575,1048576,1048577-(32+22*46)], [False,False,True], strict=True):
            require(record == dict(metadata=True, rows=n, rowBytes=size, callback=50002 if failed else "ok",
                                   done=failure if failed else success, errors=[50002] if failed else []),
                    "unexpected byte boundary")
        wide = result["wide"]
        require(wide == dict(rows=1, done=[["plain",1,False]], errors=[], callback="ok", metadata=True,
                             coefficient="999999999998000000000001", js=wide["js"]), "wide wire mismatch")
        require(wide["js"] == "99999999999800000512.0000", "recheck pinned Tedious rounding")


def run(args):
    require(not args.out.exists() and not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT),
            "need fresh output and clean candidate")
    inputs = source_files() | dict(release=args.binary.resolve(), lab=args.lab.resolve())
    report = dict(format=9, revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT,
                                                    text=True).strip(), sha256=hashes(inputs))
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg), relay.proxy(pg["PGPORT"]) as proxy:
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fx.install(cid, small=True)
        admin(cid, """
          INSERT INTO public.orders SELECT i,1,NULL FROM generate_series(1,1001) g(i);
          INSERT INTO public.order_lines SELECT i,1,3,1,9.99 FROM generate_series(1,1001) g(i);
        """)
        path = folder / "catalog.toml"
        pg.update(PGPORT=str(proxy.server_address[1]), POSQL_SQL_PROFILE="catalog-v1",
                  POSQL_CATALOG_FILE=str(path), POSQL_CATALOG_RELOAD="1")
        for name in ("lab", "release"):
            reload.replace(path, CATALOG.read_text())
            settings = pg | (dict(POSQL_PROFILE="1") if name == "lab" else {})
            with g4.gateway(cert, settings, tds, login, binary=inputs[name]) as service:
                report[name] = exercise(cid, service, proxy, path, name == "lab")
    report["sessions_after"] = 0
    require(report["sha256"] == hashes(inputs), "changed LIFE-99 binaries")
    verify(report)
    save(args.out, report)
    print("PASS LIFE-99, exact wide ROW, 16 wire ACKs and 8 independent flush events")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--lab", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
