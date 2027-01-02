#!/usr/bin/env python3
"""LIFE/SNAP-910. Verify partial collection result streams and pinned snapshots over TLS."""
import argparse
from itertools import product
from pathlib import Path
import subprocess as sp
import tempfile

import fixture95 as fx
import life99
import overlap92 as relay
import reload
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, postgres

CLIENT = life99.CLIENT.with_name("life910.mjs")
CATALOG = fx.CATALOG.with_name("lab-v10.toml")
PREVIOUS = life99.CATALOG
MODES, COUNTS = life99.MODES, life99.COUNTS


def session(service, mode="rpc", count="off"):
    return life99.session(service, mode, count, driver=CLIENT)


def drained(cid):
    g4.connections(cid, 0, seconds=5)
    relay.drained(cid)


def command(service, key, mode="rpc", count="off"):
    with session(service, mode, count) as client:
        client.send(key)
        return client.receive()


def interrupt(client, action):
    if action not in ("timeout", "shutdown"):
        client.send(action)
    return client.receive()


def run_request(cid, service, proxy, phase, action, mode="rpc", count="off", path=None):
    hold = proxy.designate() if phase == "stream" else None
    with session(service, mode, count) as client:
        if phase == "lock":
            with reload.barrier(cid) as wait:
                client.send("lock")
                wait(1)
                result = interrupt(client, action)
                wait(0)
                return result
        hold.armed.set()
        try:
            client.send("stream")
            client.expect("first")
            require(hold.blocked.wait(3), "PG response not paused")
            require(admin(cid, """
              SELECT count(*) FROM pg_stat_activity a JOIN pg_stat_ssl s USING(pid)
              WHERE a.usename='posql_reader' AND s.ssl AND a.xact_start IS NOT NULL AND
              (SELECT count(DISTINCT relation) FROM pg_locks l WHERE l.pid=a.pid AND l.granted
               AND mode='AccessShareLock' AND relation IN
                 ('public.customers'::regclass,'public.regions'::regclass))=2
            """) == "1", "expected both JOIN locks with a live PG transaction")
            fresh = None
            if action == "resume":
                docs = reload.Documents.read(CATALOG)
                for invalid in (PREVIOUS.read_text(), docs.base.replace('column = "customer_name"', 'column = "missing"')):
                    reload.hup(service, path, invalid, "rejected", 1)
                reload.hup(service, path, docs.added, "published", 2)
                fresh = command(service, "fresh")
            elif action == "shutdown":
                service.process.terminate()
                g4.eventually(lambda: service.metric("draining") == 1, "SIGTERM did not start drain")
            if action in ("resume", "shutdown"):
                hold.release.set()
                client.send("resume")
                result = client.receive()
                if fresh is not None:
                    result["fresh"] = fresh
                return result
            return interrupt(client, action)
        finally:
            hold.release.set()


def exercise(cid, service, proxy, path, lab):
    service.get("/ready")
    result = dict(bytes=[], interrupts={})
    # With 11 projected NVARCHARs this is 28 fixed bytes per ROW, 46,389
    # code units repeated eleven times, plus one byte per non-NULL BITN.
    for n in (17, 18, 19):
        admin(cid, f"""UPDATE public.customers SET region_id=10 WHERE customer_id BETWEEN 2001 AND {2000+n};""")
        result["bytes"].append(command(service, f"bytes{n}"))
        drained(cid)
    admin(cid, "UPDATE public.customers SET region_id=NULL WHERE customer_id>2000;")
    result["late"] = command(service, "late")
    drained(cid)
    result["timeout"] = run_request(cid, service, proxy, "lock", "timeout")
    drained(cid)
    for args in life99.cases():
        phase, action, mode, count = args
        offset = service.log.stat().st_size
        response = run_request(cid, service, proxy, *args)
        drained(cid)
        result["interrupts"]["-".join(args)] = life99.interruption_log(service, offset, lab, action, response)
        print("lab" if lab else "release", *args, flush=True)
    for mode, count in product(MODES, COUNTS):
        result[f"{mode}-{count}"] = command(service, "complete", mode, count)
        drained(cid)
    result["reload"] = run_request(cid, service, proxy, "stream", "resume", path=path)
    drained(cid)
    for name in ("catalog_reload_published_total", "catalog_reload_rejected_total", "catalog_epoch",
                 "log_dropped_total", "log_errors_total"):
        result[name] = int(service.metric(name))
    result["shutdown"] = run_request(cid, service, proxy, "stream", "shutdown")
    require(service.process.wait(timeout=12) == 0, "unclean shutdown")
    drained(cid)
    result["flushed"] = service.log.read_text().count("profile=done_attn")
    return result


def source_files():
    return dict(catalog=CATALOG, previous=PREVIOUS, client=CLIENT, script=Path(__file__),
                session=Path(life99.__file__), connection=CLIENT.with_name("connection92.mjs"),
                node_lock=CLIENT.with_name("package-lock.json"), relay=Path(relay.__file__),
                reload=Path(reload.__file__), fixture=Path(fx.__file__))


def done(n, *, mode="rpc", count="off", failed=False):
    value = n if count == "off" else None
    terminal = [["plain", value, False]] if mode == "batch" else [["in", value, True], ["proc", None, False, 0]]
    return dict(rows=n, metadata=bool(n), callback=50002 if failed else "ok", errors=[50002] if failed else [],
                done=[["proc", None, False, None]] if failed else terminal)


def verify(report):
    digests = report["sha256"]
    require(digests == hashes(source_files()) | dict(release=digests["release"], lab=digests["lab"])
            and digests["release"] != digests["lab"], "changed LIFE-910 sources or duplicate binaries")
    require(report["format"] == 10 and report["sessions_after"] == 0, "wrong LIFE-910 format or leaked session")
    for name in ("lab", "release"):
        result = report[name]
        lab = name == "lab"
        require(result["catalog_reload_published_total"] == 1 and
                result["catalog_reload_rejected_total"] == result["catalog_epoch"] == 2, "reload mismatch")
        require(result["reverse_rejected"] == 1, "v9 accepted v10 on reload")
        require(result["flushed"] == (8 if lab else 0) and
                result["log_errors_total"] == result["log_dropped_total"] == 0, "lost ACK or server log")
        require(result["late"] == done(1000, failed=True) and result["timeout"] == done(0, failed=True),
                "wrong RPC error or partial result count")
        for record, n, size in zip(result["bytes"], (1000,1000,999), (1048575,1048576,1048577-(28+22*46)), strict=True):
            require(record == done(n,failed=n<1000) | dict(rowBytes=size), "1MiB boundary mismatch")
        runs = result["interrupts"]
        require(set(runs) == {"-".join(args) for args in life99.cases()}, "missing interrupt case")
        sessions = set()
        for args in life99.cases():
            item = runs["-".join(args)]
            require(item["session"] > 0 and item["session"] not in sessions and item["request"] == 3,
                    "wrong interrupted session or request")
            sessions.add(item["session"])
            life99.check_ack(item, lab, *args)
        for mode, count in product(MODES, COUNTS):
            require(result[f"{mode}-{count}"] == done(1000,mode=mode,count=count), "DONE or NOCOUNT mismatch")
        require(result["shutdown"] == done(1000), "incomplete drain")
        fresh = done(3) | dict(sortKeys=[None,2,1])
        require(result["reload"] == done(1000) | dict(fresh=fresh), "wrong snapshot after same-format publication")


def run(args):
    require(not args.out.exists() and not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT),
            "need fresh output and clean candidate")
    inputs = source_files() | dict(release=args.binary.resolve(), lab=args.lab.resolve())
    report = dict(format=10, revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT,
                                                     text=True).strip(), sha256=hashes(inputs))
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg), relay.proxy(pg["PGPORT"]) as proxy:
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fx.install(cid, small=True)
        admin(cid, """
          INSERT INTO public.customers(customer_id,customer_name)
          SELECT 2000+i,repeat('x',CASE WHEN i<=389 THEN 47 ELSE 46 END) FROM generate_series(1,1001) g(i);
        """)
        path = folder / "catalog.toml"
        pg.update(PGPORT=str(proxy.server_address[1]), POSQL_SQL_PROFILE="catalog-v1",
                  POSQL_CATALOG_FILE=str(path), POSQL_CATALOG_RELOAD="1")
        for name in ("lab", "release"):
            settings = pg | (dict(POSQL_PROFILE="1") if name == "lab" else {})
            reload.replace(path, PREVIOUS.read_text())
            with g4.gateway(cert, settings, tds, login, binary=inputs[name]) as service:
                reload.hup(service, path, CATALOG.read_text(), "rejected", 1)
                rejected = int(service.metric("catalog_reload_rejected_total"))
            drained(cid)
            reload.replace(path, CATALOG.read_text())
            with g4.gateway(cert, settings, tds, login, binary=inputs[name]) as service:
                report[name] = exercise(cid, service, proxy, path, name == "lab")
                report[name]["reverse_rejected"] = rejected
    report["sessions_after"] = 0
    require(report["sha256"] == hashes(inputs), "changed LIFE-910 inputs")
    verify(report)
    save(args.out, report)
    print("PASS LIFE-910. 16 wire ACKs, 8 flush events, limits, drain and snapshot checks")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--lab", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
