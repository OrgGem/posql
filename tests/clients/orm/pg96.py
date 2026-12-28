#!/usr/bin/env python3
"""PG-96, CACHE-96 and isolated PLAN-96 on disposable PostgreSQL only."""
import argparse
import json
import os
from pathlib import Path
import select
import tempfile

import fixture95 as fx
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, monitor, postgres, running

TEST = "catalog_lab::paging::postgres_format_six"
ORDERS = (1000, 10_000, 100_000)
DROP_FK = "ALTER TABLE public.order_lines DROP CONSTRAINT order_lines_order_id_fkey; "
NEW_FK = "ALTER TABLE public.order_lines ADD FOREIGN KEY (order_id) REFERENCES public.orders"
DROP_KEY = "ALTER TABLE public.order_lines DROP CONSTRAINT order_lines_pkey; "
NEW_KEY = "ALTER TABLE public.order_lines ADD PRIMARY KEY "
CHANGES = {
    "key_reordered": (DROP_KEY + NEW_KEY + "(line_no,order_id)", DROP_KEY + NEW_KEY + "(order_id,line_no)"),
    "fk_not_valid": (DROP_FK + NEW_FK + " NOT VALID", DROP_FK + NEW_FK),
    "hidden_write": ("GRANT UPDATE(quantity) ON public.order_lines TO posql_reader",
                     "REVOKE UPDATE(quantity) ON public.order_lines FROM posql_reader"),
    "wrong_typmod": ("ALTER TABLE public.order_lines ALTER COLUMN line_total TYPE numeric(13,2)",
                     "ALTER TABLE public.order_lines ALTER COLUMN line_total TYPE numeric(12,2)"),
    "hidden_nullable": ("ALTER TABLE public.order_lines ALTER COLUMN quantity DROP NOT NULL",
                        "ALTER TABLE public.order_lines ALTER COLUMN quantity SET NOT NULL"),
    "child_select": ("REVOKE SELECT ON public.shipments FROM posql_reader",
                     "GRANT SELECT ON public.shipments TO posql_reader"),
    "child_fk": ("ALTER TABLE public.shipments DROP CONSTRAINT shipments_order_id_fkey",
                 "ALTER TABLE public.shipments ADD FOREIGN KEY (order_id) REFERENCES public.orders"),
}
REPLACE = """
    ALTER TABLE public.order_lines RENAME TO old_lines;
    CREATE TABLE public.order_lines (
        order_id int4 REFERENCES public.orders, line_no int4,
        product_id int4 NOT NULL REFERENCES public.products, quantity int4 NOT NULL,
        line_total numeric(12,2) NOT NULL CHECK (line_total > '-Infinity'::numeric AND line_total < 'Infinity'::numeric),
        PRIMARY KEY (order_id,line_no)
    );
    INSERT INTO public.order_lines SELECT order_id,line_no,product_id,quantity,line_total FROM public.old_lines;
    GRANT SELECT ON public.order_lines TO posql_reader;
    CREATE TABLE public.extra_lines () INHERITS (public.order_lines);
    INSERT INTO public.extra_lines VALUES (101,-1,1,1,1)
"""


def summary(data, orders):
    """Persist node-level cardinality, buffers and spill counters only."""
    keys = ("Node Type", "Parent Relationship", "Join Type", "Strategy", "Scan Direction",
            "Relation Name", "Index Name", "Actual Rows", "Actual Loops",
            "Rows Removed by Filter", "Rows Removed by Join Filter", "Rows Removed by Index Recheck",
            "Sort Method", "Sort Space Used", "Sort Space Type", "Hash Batches",
            "Shared Hit Blocks", "Shared Read Blocks", "Temp Read Blocks", "Temp Written Blocks")

    def tree(node):
        return {**{k: node[k] for k in keys if k in node},
                "Plans": [tree(child) for child in node.get("Plans", [])]}

    pages = ["deep", "first"] if orders == 100_000 else ["deep"]
    plans = {page: {code: {} for code in ("R42", "O42")} for page in pages}
    for line in data.splitlines():
        if not line.startswith(b"G96PLAN "):
            continue
        _, code, page, mode, args, raw = line.decode().split(" ", 5)
        require(page in plans and code in plans[page] and mode in ("generic", "custom")
                and mode not in plans[page][code], "unexpected or repeated EXPLAIN")
        values = [int(n) for n in args.split(",")]
        anchor = 4 * orders // 5 if page == "deep" else 0
        skip = 2 * (anchor - (100 if anchor > 1000 else 0))
        require(values == ([100, anchor, 2] if code == "R42" else [skip, 100]), "plan binds changed")
        [result] = json.loads(raw)
        root = tree(result["Plan"])
        require(root["Node Type"] == "Limit" and root["Actual Rows"] == 100
                and root["Actual Loops"] == 1, "expected one page of 100")
        plans[page][code][mode] = dict(plan=root, binds=values, types=["int4"] * len(values),
                                      planning_ms=result["Planning Time"], execution_ms=result["Execution Time"])
    require(all(len(plan) == 2 for codes in plans.values() for plan in codes.values()), "missing EXPLAIN")
    return plans


def exercise(cid, pg, orders):
    cmd = ["cargo", "test", "--locked", "--manifest-path", ROOT / "Cargo.toml",
           "-p", "posql-postgres", "--features", "catalog-lab", "--lib", TEST,
           "--", "--ignored", "--exact", "--nocapture", "--test-threads=1"]
    with monitor(cid) as owner, running(cmd, pg) as process:
        checkpoints = []

        def change(step, sql=None):
            marker = f"G96PG {step}\n".encode()
            data = bytearray()
            while marker not in data:
                require(select.select([process.stdout], [], [], 180)[0], "TLS lab timeout before " + step)
                chunk = os.read(process.stdout.fileno(), 8192)
                require(chunk, "TLS lab stopped before " + step)
                data.extend(chunk)
            g4.eventually(lambda: owner("""
                SELECT count(*)=1 AND bool_and(ssl AND state='idle' AND xact_start IS NULL
                    AND NOT EXISTS (SELECT 1 FROM pg_locks l WHERE l.pid=a.pid))
                FROM pg_stat_activity a JOIN pg_stat_ssl USING(pid)
                WHERE usename='posql_reader';
            """) == "t", "expected one idle TLS reader without transaction or locks")
            checkpoints.append(step)
            if sql:
                require(owner(f"BEGIN; SET LOCAL lock_timeout='2s'; {sql}; COMMIT; SELECT 1;") == "1",
                        "fixture change failed")
            g4.send(process, step)
            return data

        def identity():
            value = owner("SELECT attrelid, attnum, atttypid::regtype::text FROM pg_attribute "
                          "WHERE attrelid='public.order_lines'::regclass AND attname='quantity';")
            oid, attnum, storage = value.split("|")
            return dict(oid=int(oid), attnum=int(attnum), storage=storage)

        if not orders:
            for name, (broken, repaired) in CHANGES.items():
                change(name, broken)
                change("restore", repaired)
            before = identity()
            require(before["attnum"] == 4 and before["storage"] == "integer", "unexpected initial column")
            change("quantity_bigint", "ALTER TABLE public.order_lines ALTER COLUMN quantity TYPE int8")
            widened = identity()
            require(widened == dict(before, storage="bigint"), "expected type-only drift")
            change("quantity_int", "ALTER TABLE public.order_lines ALTER COLUMN quantity TYPE int4")
            restored = identity()
            require(restored == before, "type restoration changed attribute identity")
            change("replace", REPLACE)
            after = identity()
            require(before["oid"] != after["oid"] and after == dict(before, oid=after["oid"]),
                    "replacement must change only relation identity")
            change("insert", "INSERT INTO public.order_lines VALUES (101,0,1,1,1)")
            change("delete", "DELETE FROM ONLY public.order_lines WHERE order_id=101 AND line_no=0")
            change("attnum", """
                ALTER TABLE public.order_lines RENAME COLUMN quantity TO kept_quantity;
                ALTER TABLE public.order_lines ADD COLUMN quantity int4;
                UPDATE public.order_lines SET quantity=kept_quantity;
                ALTER TABLE public.order_lines ALTER COLUMN quantity SET NOT NULL;
                ALTER TABLE public.order_lines DROP COLUMN kept_quantity
            """)
            moved = identity()
            require(moved == dict(after, attnum=6),
                    "changed Quantity attribute under the same OID expected")
            change("add", "ALTER TABLE public.order_lines ADD COLUMN extra int4")
            change("many", "INSERT INTO public.shipments (shipment_id,order_id) "
                           "SELECT i,101 FROM generate_series(1001,2001) i")
            observations = {
                "PG-96": dict(invalid_then_restored=list(CHANGES), before=before, widened=widened,
                              restored=restored, after=after, moved=moved,
                              inherited_row_excluded=True, origin_rejections=True, attempts_per_change=2,
                              simulated_count_overflow="22003", empty=["top_zero", "offset_int_max"]),
                "STREAM-96": dict(page_sizes=[1000, 1, 0], unpaged_overflow=1001,
                                  saturated_consumer_disconnect=True, recovered=True),
                "CACHE-96": dict(bind_hits=2, generic_plans=3, custom_plans=0, slot_sequence=[2, 1, 2], distinct_forms_separate=True,
                                 changed_oid=True, stale_epoch_rejected=True, insert_and_delete_visible=True),
            }
        data = change("done")
        if orders:
            observations = {"orders": orders, "plans": summary(data, orders)}
        require(process.wait(timeout=15) == 0, "Rust TLS lab failed")
    g4.connections(cid, 0)
    return {**observations, "idle_without_locks": checkpoints}


def run(plans=False, orders=10_000):
    require(not plans or orders in ORDERS, "invalid scale")
    rust = ROOT / "crates/posql-postgres/src"
    inputs = dict(runner=Path(__file__), fixture=Path(fx.__file__), ddl=fx.DDL, orders=fx.fixture94.DDL,
                  rust=rust / "catalog_lab/paging.rs", common=rust / "catalog_lab.rs",
                  stream=rust / "catalog_lab/relational.rs",
                  proof=rust / "catalog/paging.rs", catalog=fx.CATALOG.with_name("lab-v6.toml"),
                  queries=ROOT / "docs/g9.6/linq.md", cases=ROOT / "docs/g9.6/cases.json")
    if plans:
        inputs.update(diagnostics=rust / "catalog_lab/paging/plans.rs", scale=fx.FIXTURES / "scale95.sql")
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PostgreSQL 17.12")
        pg, *_ = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid, orders=orders if plans else None)
        pg["G96_ORDERS"] = str(orders if plans else 0)
        observations = exercise(cid, pg, orders if plans else None)
        print("PASS PLAN-96" if plans else "PASS PG-96 CACHE-96", pg["G96_ORDERS"], *observations)
        return {**observations, "version": admin(cid, "SHOW server_version"), "tls": True,
                "sessions_after": 0, "rust": TEST, "sha256": hashes(inputs)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plans", action="store_true", help="isolated R42/O42 plan diagnostics")
    parser.add_argument("--orders", type=int, choices=ORDERS, default=10_000)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = run(args.plans, args.orders)
    if args.out:
        save(args.out, report)
