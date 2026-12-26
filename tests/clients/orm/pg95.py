#!/usr/bin/env python3
"""Exercise the format 5 reader using disposable PostgreSQL and a private CA."""
import argparse
import json
import os
from pathlib import Path
import select
import tempfile

import fixture95 as fx
from g91 import ROOT, g4, g7_lab, hashes, save
from smoke import admin, monitor, postgres, running

TEST = "catalog_lab::scoped::postgres_format_five"


DROP_FK = "ALTER TABLE public.shipments DROP CONSTRAINT shipments_order_id_fkey; "
NEW_FK = "ALTER TABLE public.shipments ADD FOREIGN KEY (order_id) REFERENCES public.orders"
CHANGES = {
    "key_removed": ("ALTER TABLE public.shipments DROP CONSTRAINT shipments_pkey",
                    "ALTER TABLE public.shipments ADD PRIMARY KEY (shipment_id)"),
    "not_valid": (DROP_FK + NEW_FK + " NOT VALID", DROP_FK + NEW_FK),
    "wrong_target": ("CREATE TABLE public.other_orders AS SELECT order_id FROM public.orders; "
                     "ALTER TABLE public.other_orders ADD PRIMARY KEY (order_id); " + DROP_FK
                     + "ALTER TABLE public.shipments ADD FOREIGN KEY (order_id) REFERENCES public.other_orders",
                     DROP_FK + NEW_FK + "; DROP TABLE public.other_orders"),
    "wrong_type": ("ALTER TABLE public.shipments ALTER COLUMN delivered_day TYPE bigint",
                   "ALTER TABLE public.shipments ALTER COLUMN delivered_day TYPE int4"),
    "select_revoked": ("REVOKE SELECT ON public.shipments FROM posql_reader",
                       "GRANT SELECT ON public.shipments TO posql_reader"),
    "inherited_write": ("CREATE ROLE writer95; GRANT UPDATE(delivered_day) ON public.shipments TO writer95; "
                        "GRANT writer95 TO posql_reader", "REVOKE writer95 FROM posql_reader"),
}
REPLACE = """
    ALTER TABLE public.shipments RENAME TO shipments_old;
    CREATE TABLE public.shipments (
        order_id int4 NOT NULL REFERENCES public.orders, shipment_id int4 PRIMARY KEY, delivered_day int4
    );
    INSERT INTO public.shipments SELECT order_id,shipment_id,delivered_day FROM public.shipments_old;
    GRANT SELECT ON public.shipments TO posql_reader;
    CREATE TABLE public.extra_shipments () INHERITS (public.shipments);
    INSERT INTO public.extra_shipments VALUES (103,206,1)
"""


def plan_summary(data):
    """Retain the plan tree without predicate text, bind values or SQL."""
    rows = {"R16": 501, "R17": 900, "R32": 500, "R34": 1000}
    keys = ("Node Type", "Parent Relationship", "Join Type", "Strategy", "Scan Direction",
            "Relation Name", "Index Name", "Actual Rows", "Actual Loops",
            "Shared Hit Blocks", "Shared Read Blocks", "Temp Read Blocks", "Temp Written Blocks")

    def tree(node):
        return {**{k: node[k] for k in keys if k in node},
                "Plans": [tree(child) for child in node.get("Plans", [])]}

    plans = {key: {} for key in rows}
    for line in data.splitlines():
        if line.startswith(b"G95PLAN "):
            _, code, mode, raw = line.decode().split(" ", 3)
            g4.check(code in rows and mode in ("generic", "custom") and mode not in plans[code],
                     "unknown or repeated EXPLAIN")
            [result] = json.loads(raw)
            root = tree(result["Plan"])
            g4.check(root["Actual Rows"] == rows[code] and root["Actual Loops"] == 1,
                     "unexpected EXPLAIN rows")
            plans[code][mode] = {"plan": root, "planning_ms": result["Planning Time"],
                                 "execution_ms": result["Execution Time"]}
    g4.check(all(len(value) == 2 for value in plans.values()), "missing EXPLAIN")
    return plans


def exercise(cid, pg, describe, plans):
    cmd = ["cargo", "test", "--locked", "--manifest-path", ROOT / "Cargo.toml",
           "-p", "posql-postgres", "--features", "catalog-lab", "--lib", TEST,
           "--", "--ignored", "--exact", "--nocapture", "--test-threads=1"]
    with monitor(cid) as owner, running(cmd, pg) as process:
        def change(step, sql):
            marker = f"G95PG {step}\n".encode()
            data = b""
            while marker not in data:
                if not select.select([process.stdout], [], [], 180)[0]:
                    raise RuntimeError("Rust TLS lab timed out before " + step)
                chunk = os.read(process.stdout.fileno(), 4096)
                if not chunk:
                    raise RuntimeError("Rust TLS lab stopped before " + step)
                data += chunk
            g4.eventually(lambda: owner("""
                SELECT count(*)=1 AND bool_and(ssl AND state='idle' AND xact_start IS NULL
                    AND NOT EXISTS (SELECT 1 FROM pg_locks l WHERE l.pid=a.pid))
                FROM pg_stat_activity a JOIN pg_stat_ssl USING(pid)
                WHERE usename='posql_reader';
            """) == "t", "expected one idle TLS reader without transaction or locks")
            if sql:
                g4.check(owner(f"BEGIN; SET LOCAL lock_timeout='2s'; {sql}; COMMIT; SELECT 1;") == "1",
                         "fixture change failed")
            g4.send(process, step)
            return data

        observations = {}
        if not describe and not plans:
            def identity():
                value = owner("SELECT attrelid::text || ',' || attnum FROM pg_attribute "
                              "WHERE attrelid='public.shipments'::regclass AND attname='order_id';")
                oid, attnum = map(int, value.split(","))
                return dict(oid=oid, attnum=attnum)

            for name, (broken, repaired) in CHANGES.items():
                change(name, broken)
                change("restore", repaired)
            before = identity()
            change("replace", REPLACE)
            after = identity()
            g4.check(before["oid"] != after["oid"] and (before["attnum"], after["attnum"]) == (2, 1),
                     "replacement must change Shipments OID and OrderId attnum")
            change("add", "ALTER TABLE public.shipments ADD COLUMN extra int")
            change("many", "INSERT INTO public.shipments (shipment_id,order_id) "
                           "SELECT i,101 FROM generate_series(1001,2001) i")
            observations = {
                "PG-95": dict(invalid_then_restored=list(CHANGES), concurrent_reverse=True, empty=True,
                              before=before, after=after, inherited_row_excluded=True, origin_rejections=True),
                "CACHE-95": dict(prepare_then_hits=3, changed_oid=True, stale_epoch_rejected=True),
                "SCALAR-95": dict(cardinality="21000", count_overflow="simulated", simulated_sqlstate="22003",
                                  quantity_104=None, quantity_102=1, null_max=True),
                "STREAM-95": dict(rows=[1000, 1001], saturated_consumer_disconnect=True, session_reused=True),
            }
        data = change("done", None)
        if plans:
            observations["plans"] = plan_summary(data)
        g4.check(process.wait(timeout=15) == 0, "Rust TLS lab failed")
    g4.connections(cid, 0)
    return observations


def run(describe=False, plans=False, orders=10_000):
    rust = ROOT / "crates/posql-postgres/src/catalog_lab"
    inputs = dict(runner=Path(__file__), fixture=Path(fx.__file__), ddl=fx.DDL, cases=fx.CASES,
                  rust=rust / "scoped.rs", common=rust / "relational.rs", catalog=fx.CATALOG)
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, *_ = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid, orders=orders if plans else None)
        pg.update(G95_DESCRIBE=str(int(describe)), G95_PLANS=str(int(plans)))
        observations = exercise(cid, pg, describe, plans)
        if plans:
            observations.update(orders=orders, validated_cache_hits=4)
            inputs.update(diagnostics=rust / "scoped/plans.rs", scale=fx.FIXTURES / "scale95.sql",
                          legacy=ROOT / "docs/g9.4/linq.md", scoped=ROOT / "docs/g9.5/linq.md")
        else:
            observations["RowDescription"] = dict(
                rows=[[0, 5], [0, 4], [0, 3]], oid=23, typmod=-1,
                base=["orders.1", "shipments.2"], no_origin=["scalar", "count", "max"])
        print("PASS PG-95 Rust reader", *observations)
        return {
            **observations,
            "version": admin(cid, "SHOW server_version"), "tls": True, "sessions_after": 0, "rust": TEST,
            "sha256": hashes(inputs),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--describe", action="store_true", help="S0 metadata and reader checks only")
    modes.add_argument("--plans", action="store_true", help="isolated PG diagnostic, separate from BENCH-95")
    parser.add_argument("--orders", type=int, choices=(1000, 10_000, 100_000), default=10_000)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = run(args.describe, args.plans, args.orders)
    if args.out:
        save(args.out, report)
