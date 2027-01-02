#!/usr/bin/env python3
"""Check the Rust v9 adapter against a disposable TLS PostgreSQL 17.12."""
import argparse
import os
from pathlib import Path
import select
import subprocess
import tempfile

import fixture95 as fx
import pg96
from pg97 import MOVE_QUANTITY
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, monitor, postgres, running

TEST = "catalog_lab::expressions::postgres_format_nine"
STAMP = "ALTER TABLE public.products ALTER COLUMN updated_at TYPE timestamp"
DROP = "ALTER TABLE public.order_lines DROP CONSTRAINT order_lines_product_id_fkey; "
ADD = "ALTER TABLE public.order_lines ADD FOREIGN KEY (product_id) REFERENCES public.products"
CHANGES = {
    "select": ("REVOKE SELECT ON public.products FROM posql_reader",
               "GRANT SELECT ON public.products TO posql_reader"),
    "write": pg96.CHANGES["hidden_write"],
    "numeric": pg96.CHANGES["wrong_typmod"],
    "timestamp": (STAMP + "(6)", STAMP + "(3)"),
    "fk": (DROP + ADD + " NOT VALID", DROP + ADD),
    "pk": pg96.CHANGES["key_reordered"],
}
IDLE = "a.state='idle' AND a.xact_start IS NULL AND NOT EXISTS (SELECT FROM pg_locks l WHERE l.pid=a.pid)"
BLOCKED = "a.wait_event_type='Lock' AND pg_backend_pid()=ANY(pg_blocking_pids(a.pid))"
HELD = """a.xact_start IS NOT NULL AND 2=(SELECT count(DISTINCT l.relation)
          FROM pg_locks l WHERE l.pid=a.pid AND l.granted AND l.mode='AccessShareLock'
          AND l.relation IN ('public.orders'::regclass,'public.payments'::regclass))"""


def probes(owner, held):
    """Challenge each lock without blocking the reader or affecting the next probe."""
    for name in ("orders", "payments"):
        lock = f"LOCK TABLE ONLY public.{name} IN ACCESS EXCLUSIVE MODE NOWAIT"
        if held:
            sql = f"""DO $$ BEGIN {lock}; RAISE EXCEPTION 'reader lost {name} lock';
                      EXCEPTION WHEN SQLSTATE '55P03' THEN NULL; END $$"""
        else:
            sql = f"BEGIN; {lock}; ROLLBACK"
        require(owner(sql + "; SELECT 1;") == "1", "lock probe failed on " + name)


def drive(cid, pg, test, start, many):
    cmd = ["cargo", "test", "--offline", "--locked", "--manifest-path", ROOT / "Cargo.toml",
           "-p", "posql-postgres", "--features", "catalog-lab", "--lib", test, "--",
           "--ignored", "--exact", "--nocapture", "--test-threads=1"]
    with monitor(cid) as owner, running(cmd, pg) as process:
        events = []
        reader = None

        def step(name, sql=None, state=IDLE, challenge=False):
            nonlocal reader
            marker = f"G99PG {name}\n".encode()
            data = bytearray()
            while marker not in data:
                require(select.select([process.stdout], [], [], 240)[0], "timeout before " + name)
                chunk = os.read(process.stdout.fileno(), 8192)
                require(chunk, "Rust adapter stopped before " + name)
                data.extend(chunk)
                require(b"G99PG " not in data or b"\n" not in data.split(b"G99PG ")[-1] or marker in data,
                        "unexpected checkpoint before " + name)
            pid = "TRUE" if reader is None or name == "done" else f"a.pid={reader}"
            g4.eventually(lambda: owner(f"""
                DO $$ BEGIN PERFORM pg_stat_clear_snapshot(); END $$;
                SELECT count(*)=1 AND bool_and(ssl AND {pid} AND {state})
                FROM pg_stat_activity a JOIN pg_stat_ssl USING(pid)
                WHERE usename='posql_reader';
            """) == "t", "reader state/identity mismatch at " + name)
            if reader is None:
                reader = int(owner("SELECT pid FROM pg_stat_activity WHERE usename='posql_reader';"))
            if challenge:
                probes(owner, state == HELD)
            if sql:
                require(owner(sql + "; SELECT 1;") == "1", "fixture change failed at " + name)
            events.append(name)
            g4.send(process, name)

        def source():
            oid, attnum = owner("SELECT attrelid,attnum FROM pg_attribute "
                                "WHERE attrelid='public.order_lines'::regclass AND attname='quantity';").split("|")
            return [int(oid), int(attnum)]

        require(owner("SET lock_timeout='2s'; SELECT 1;") == "1", "owner setup failed")
        start(step)
        for name, (bad, restore) in CHANGES.items():
            step(name, bad)
            step("restore", restore)
        before = source()
        step("oid", pg96.REPLACE)
        replaced = source()
        step("attnum", MOVE_QUANTITY)
        moved = source()
        require(before[0] != replaced[0] and before[1] == replaced[1] == 4 and moved == [replaced[0], 6],
                "unexpected OID/attnum")
        step("remap", 'ALTER TABLE public.order_lines RENAME TO "Lines99"')
        step("unmap", 'ALTER TABLE public."Lines99" RENAME TO order_lines')
        for signal in ("cancel", "timeout"):
            step("lock", "BEGIN; LOCK TABLE public.orders IN ACCESS EXCLUSIVE MODE")
            step("BEGIN")
            step(signal, state=BLOCKED)
            step("ROLLBACK")
            step("unlock", "ROLLBACK")
        step("many", many)
        for end in ("COMMIT", "ROLLBACK", "disconnect", "drop"):
            step("BEGIN", challenge=True)
            step("LOCKED", state=HELD, challenge=True)
            if end in ("disconnect", "drop"):
                step("FULL", state=HELD, challenge=True)
            if end == "drop":
                step("PENDING", state=HELD, challenge=True)
                step("waiting", state=HELD, challenge=True)
                step("CLEANED", challenge=True)
                step("BEGIN", challenge=True)
                step("LOCKED", state=HELD, challenge=True)
                end = "COMMIT"
            step("ROLLBACK" if end == "disconnect" else end, challenge=True)
        step("idle", challenge=True)
        step("done")
        require(process.wait(timeout=15) == 0, "Rust adapter failed")
    g4.connections(cid, 0)
    return reader, events, [before, replaced, moved]


def exercise(cid, pg):
    def start(step):
        step("dates")
        step("move", "UPDATE public.payments SET amount=-12.03 WHERE payment_id=103")
        step("undo", "UPDATE public.payments SET amount=NULL WHERE payment_id=103")
        step("exact")
        step("typmods")

    many = "INSERT INTO public.orders(order_id,customer_id) SELECT n,1 FROM generate_series(1001,2001) n"
    reader, events, physical = drive(cid, pg, TEST, start, many)
    return {
        "PG-99": dict(invalid=list(CHANGES), attempts=2, empty_typmod_mutations=9,
                      zones=["UTC", "Asia/Ho_Chi_Minh"], max_square="99999999999800000000.0001"),
        "CACHE-99": dict(physical=physical, generic=4, custom=0),
        "LIFE-99": dict(reader=reader, events=events, nowait_sqlstate="55P03",
                        locked=["orders", "payments"], row_cap=1000, overflow=1001),
        "SNAP-99": dict(stale_epoch_rejected=True, cross_format_rejected=True, rollback=8),
        "sessions_after": 0,
    }


def run():
    rust = ROOT / "crates/posql-postgres/src"
    inputs = dict(runner=Path(__file__), helpers=Path(pg96.__file__), move=Path(__file__).with_name("pg97.py"),
                  fixture=Path(fx.__file__), ddl=fx.DDL, orders=fx.fixture94.DDL,
                  rust=rust / "catalog_lab/expressions.rs", common=rust / "catalog_lab.rs",
                  proof=rust / "catalog/read.rs", scalar=rust / "catalog/read/scalar.rs",
                  adapter=rust / "catalog.rs", cache=rust / "prepared.rs", lifecycle=rust / "transaction.rs",
                  session=rust / "lib.rs", numeric=rust / "codec/numeric.rs", catalog=fx.CATALOG.with_name("lab-v9.toml"))
    sha = subprocess.check_output(["git", "-C", ROOT, "rev-parse", "HEAD"], text=True).strip()
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PostgreSQL 17.12")
        pg, *_ = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid)
        report = exercise(cid, pg)
        print("PASS PG-99 CACHE-99 LIFE-99 SNAP-99", len(report["LIFE-99"]["events"]), "checkpoints")
        return {**report, "version": admin(cid, "SHOW server_version"), "tls": True,
                "rust": TEST, "sha": sha, "sha256": hashes(inputs)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = run()
    if args.out:
        save(args.out, report)
