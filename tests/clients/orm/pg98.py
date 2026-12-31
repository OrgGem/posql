#!/usr/bin/env python3
"""PG-98, CACHE-98, LIFE-98 and SNAP-98 on a disposable seven-table TLS fixture."""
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

TEST = "catalog_lab::blocks::postgres_format_eight"
WIDTH = "ALTER TABLE public.customers ALTER COLUMN customer_name TYPE varchar"
CHANGES = {
    "empty_select": ("REVOKE SELECT ON public.orders FROM posql_reader",
                     "GRANT SELECT ON public.orders TO posql_reader"),
    "type": (WIDTH + "(51)", WIDTH + "(50)"),
    "scalar_select": pg96.CHANGES["child_select"],
    "hidden_write": pg96.CHANGES["hidden_write"],
    "pk_reordered": pg96.CHANGES["key_reordered"],
    "fk_unvalidated": pg96.CHANGES["fk_not_valid"],
    "hidden_nullable": pg96.CHANGES["hidden_nullable"],
}
MANY = """
    INSERT INTO public.customers(customer_id,customer_name) VALUES (10,repeat('A',47));
    INSERT INTO public.orders(order_id,customer_id)
      SELECT n,10 FROM generate_series(1001,2001) AS n
"""


def exercise(cid, pg):
    cmd = ["cargo", "test", "--offline", "--locked", "--manifest-path", ROOT / "Cargo.toml",
           "-p", "posql-postgres", "--features", "catalog-lab", "--lib", TEST,
           "--", "--ignored", "--exact", "--nocapture", "--test-threads=1"]
    with monitor(cid) as owner, running(cmd, pg) as process:
        idle = []
        waiting = []

        def step(name, sql=None, *, blocked=False):
            marker = f"G98PG {name}\n".encode()
            data = bytearray()
            while marker not in data:
                require(select.select([process.stdout], [], [], 240)[0], "TLS lab timeout before " + name)
                chunk = os.read(process.stdout.fileno(), 8192)
                require(chunk, "Rust lab stopped before " + name)
                data.extend(chunk)
                require(b"G98PG " not in data or b"\n" not in data.split(b"G98PG ")[-1] or marker in data,
                        "unexpected Rust checkpoint before " + name)
            if blocked:
                condition = "a.wait_event_type='Lock' AND pg_backend_pid()=ANY(pg_blocking_pids(a.pid))"
                waiting.append(name)
            else:
                condition = ("a.state='idle' AND a.xact_start IS NULL AND NOT EXISTS "
                             "(SELECT 1 FROM pg_locks l WHERE l.pid=a.pid)")
                idle.append(name)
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
            row = owner("SELECT attrelid,attnum,atttypid::regtype::text FROM pg_attribute "
                        "WHERE attrelid='public.order_lines'::regclass AND attname='quantity';")
            oid, attnum, storage = row.split("|")
            return dict(oid=int(oid), attnum=int(attnum), storage=storage)

        require(owner("SET lock_timeout='2s'; SELECT 1;") == "1", "owner setup failed")
        step("metadata")
        step("move_child", "UPDATE public.orders SET customer_id=2 WHERE order_id=105")
        step("undo_child", "UPDATE public.orders SET customer_id=1 WHERE order_id=105")
        step("proofs")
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
                "expected isolated hidden attnum drift")
        step("extra", "ALTER TABLE public.order_lines ADD COLUMN extra int4")
        step("count_routes")
        step("scalars")
        for signal in ["cancel", "timeout"]:
            step("lock", "BEGIN; LOCK TABLE public.orders IN ACCESS EXCLUSIVE MODE")
            step(signal, blocked=True)
            step("unlock", "ROLLBACK")
        step("many", MANY)
        step("row_limit")
        step("byte_limit")
        step("disconnect")
        step("done")
        require(process.wait(timeout=15) == 0, "Rust TLS lab failed")
    g4.connections(cid, 0)
    return {
        "PG-98": dict(invalid_then_restored=list(CHANGES), attempts_per_change=2,
                      empty_page_mutations=12, before=before, replaced=replaced, moved=moved,
                      count_overflow="22003", unbounded_scalar="21000"),
        "CACHE-98": dict(parent_generic_plans=4, parent_custom_plans=0, data_changes_visible=True,
                         changed_oid=True, changed_hidden_attnum=True, returned_after_eviction=True,
                         count_route_rows=[6, 6, 1, 6, 6], count_route_prepares=5, count_route_hits=5,
                         order_101=dict(id_desc=None, id_asc=5, day_asc=None, day_desc=5)),
        "LIFE-98": dict(waiting=waiting, rows=1000, child_count=1001,
                        wide_row_bytes=2048, wide_rows=512, consumer_disconnect=True),
        "SNAP-98": dict(stale_epoch_rejected=True, cross_format_rejected=True, rollback=7),
        "idle_without_locks": idle, "sessions_after": 0,
    }


def run():
    rust = ROOT / "crates/posql-postgres/src"
    inputs = dict(runner=Path(__file__), helpers=Path(pg96.__file__),
                  move=Path(__file__).with_name("pg97.py"), fixture=Path(fx.__file__),
                  ddl=fx.DDL, orders=fx.fixture94.DDL, rust=rust / "catalog_lab/blocks.rs",
                  common=rust / "catalog_lab.rs", proof=rust / "catalog/blocks.rs",
                  shape=rust / "catalog/blocks/shape.rs", adapter=rust / "catalog.rs",
                  cache=rust / "prepared.rs", catalog=fx.CATALOG.with_name("lab-v8.toml"))
    sha = subprocess.check_output(["git", "-C", ROOT, "rev-parse", "HEAD"], text=True).strip()
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PostgreSQL 17.12")
        pg, *_ = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid)
        results = exercise(cid, pg)
        print("PASS PG-98 CACHE-98 LIFE-98 SNAP-98", len(results["idle_without_locks"]), "idle checks")
        return {**results, "version": admin(cid, "SHOW server_version"), "tls": True,
                "rust": TEST, "sha": sha, "sha256": hashes(inputs)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = run()
    if args.out:
        save(args.out, report)
