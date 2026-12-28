#!/usr/bin/env python3
"""PG-97, CACHE-97 and LIFE-97. Own only a disposable PostgreSQL 17.12 fixture."""
import argparse
import os
from pathlib import Path
import select
import tempfile

import fixture95 as fx
import pg96
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, monitor, postgres, running

TEST = "catalog_lab::reads::postgres_format_seven"
NAME = "ALTER TABLE public.customers ALTER COLUMN customer_name TYPE varchar"
CHANGES = {
    "empty_select": ("REVOKE SELECT ON public.customers FROM posql_reader",
                     "GRANT SELECT ON public.customers TO posql_reader"),
    "exists_select": ("REVOKE SELECT ON public.orders FROM posql_reader",
                      "GRANT SELECT ON public.orders TO posql_reader"),
    "prefix_type": (NAME + "(51)", NAME + "(50)"),
    "prefix_collation": (NAME + '(50) COLLATE "C"', NAME + '(50) COLLATE "default"'),
    "pk_missing": (pg96.DROP_KEY, pg96.NEW_KEY + "(order_id,line_no)"),
    "pk_order": pg96.CHANGES["key_reordered"],
    "fk_missing": (pg96.DROP_FK, pg96.NEW_FK),
    "fk_unvalidated": pg96.CHANGES["fk_not_valid"],
    "hidden_write": pg96.CHANGES["hidden_write"],
}
MOVE_QUANTITY = """
    ALTER TABLE public.order_lines RENAME COLUMN quantity TO previous_quantity;
    ALTER TABLE public.order_lines ADD COLUMN quantity int4;
    UPDATE public.order_lines SET quantity=previous_quantity;
    ALTER TABLE public.order_lines ALTER COLUMN quantity SET NOT NULL;
    ALTER TABLE public.order_lines DROP COLUMN previous_quantity
"""
TEXT = r"""
    INSERT INTO public.customers(customer_id,customer_name) VALUES
    (10,'%_[literal'), (11,'\literal'), (12,repeat('A',49)), (13,'Huế 2')
"""


def exercise(cid, pg):
    cmd = ["cargo", "test", "--locked", "--manifest-path", ROOT / "Cargo.toml",
           "-p", "posql-postgres", "--features", "catalog-lab", "--lib", TEST,
           "--", "--ignored", "--exact", "--nocapture", "--test-threads=1"]
    with monitor(cid) as owner, running(cmd, pg) as process:
        idle = []
        waiting = []

        def step(name, sql=None, *, blocked=False):
            marker = f"G97PG {name}\n".encode()
            data = bytearray()
            while marker not in data:
                require(select.select([process.stdout], [], [], 180)[0], "TLS lab timeout before " + name)
                chunk = os.read(process.stdout.fileno(), 8192)
                require(chunk, "Rust lab stopped before " + name)
                data.extend(chunk)
            if blocked:
                condition = "a.wait_event_type='Lock' AND pg_backend_pid()=ANY(pg_blocking_pids(a.pid))"
                waiting.append(name)
            else:
                condition = ("a.state='idle' AND a.xact_start IS NULL AND NOT EXISTS "
                             "(SELECT 1 FROM pg_locks l WHERE l.pid=a.pid)")
                idle.append(name)
            # Even when the fixture owner holds a lock, check fresh statistics.
            g4.eventually(lambda: owner(f"""
                DO $$ BEGIN PERFORM pg_stat_clear_snapshot(); END $$;
                SELECT count(*)=1 AND bool_and(ssl AND {condition})
                FROM pg_stat_activity a JOIN pg_stat_ssl USING(pid)
                WHERE usename='posql_reader';
            """) == "t", "unexpected PG session state at " + name)
            if sql:
                require(owner(sql + "; SELECT 1;") == "1", "fixture change failed at " + name)
            g4.send(process, name)

        def identity():
            row = owner("SELECT attrelid, attnum, atttypid::regtype::text FROM pg_attribute "
                        "WHERE attrelid='public.order_lines'::regclass AND attname='quantity';")
            oid, attnum, storage = row.split("|")
            return dict(oid=int(oid), attnum=int(attnum), storage=storage)

        require(owner("SET lock_timeout='2s'; SELECT 1;") == "1", "owner setup failed")
        step("text", TEXT)
        step("rename", "UPDATE public.customers SET customer_name='Other' WHERE customer_id=4")
        step("undo", "UPDATE public.customers SET customer_name='Huế ' WHERE customer_id=4")
        for name, (broken, restored) in CHANGES.items():
            step(name, broken)
            step("restore", restored)
        before = identity()
        step("oid", pg96.REPLACE)
        replaced = identity()
        require(replaced["oid"] != before["oid"] and replaced == dict(before, oid=replaced["oid"]),
                "expected isolated OID drift")
        step("attnum", MOVE_QUANTITY)
        moved = identity()
        require(before["attnum"] == 4 and moved == dict(replaced, attnum=6),
                "expected isolated attnum drift")
        step("extra", "ALTER TABLE public.order_lines ADD COLUMN extra int4")
        for signal in ["cancel", "timeout"]:
            step("lock", "BEGIN; LOCK TABLE public.customers IN ACCESS EXCLUSIVE MODE")
            step(signal, blocked=True)
            step("unlock", "ROLLBACK")
        step("many", """INSERT INTO public.customers(customer_id,customer_name)
             SELECT n,repeat('A',50) FROM generate_series(1001,2001) n""")
        step("done")
        require(process.wait(timeout=15) == 0, "Rust TLS lab failed")
    g4.connections(cid, 0)
    return {
        "PG-97": dict(invalid_then_restored=list(CHANGES), attempts_per_change=2,
                      before=before, replaced=replaced, moved=moved, count_overflow="22003"),
        "CACHE-97": dict(prefix_reuse=True, stale_epoch_rejected=True, data_changes_visible=True,
                         changed_oid=True, changed_attnum=True, malformed_plan_rejected=True),
        "LIFE-97": dict(waiting=waiting, row_limit=1000, byte_limit=1 << 20, consumer_disconnect=True),
        "idle_without_locks": idle, "sessions_after": 0,
    }


def run():
    rust = ROOT / "crates/posql-postgres/src"
    inputs = dict(runner=Path(__file__), ddl_helpers=Path(pg96.__file__), fixture=Path(fx.__file__),
                  ddl=fx.DDL, orders=fx.fixture94.DDL, rust=rust / "catalog_lab/reads.rs",
                  common=rust / "catalog_lab.rs", stream=rust / "catalog_lab/relational.rs",
                  proof=rust / "catalog/read.rs", cache=rust / "prepared.rs",
                  catalog=fx.CATALOG.with_name("lab-v7.toml"))
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PostgreSQL 17.12")
        pg, *_ = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid)
        results = exercise(cid, pg)
        print("PASS PG-97 CACHE-97 LIFE-97", len(results["idle_without_locks"]), "idle checks")
        return {**results, "version": admin(cid, "SHOW server_version"), "tls": True,
                "rust": TEST, "sha256": hashes(inputs)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = run()
    if args.out:
        save(args.out, report)
