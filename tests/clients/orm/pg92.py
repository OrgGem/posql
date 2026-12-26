#!/usr/bin/env python3
"""Run Rust format 2 PostgreSQL checks on an isolated TLS fixture."""
import argparse
import os
from pathlib import Path
import select
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1]))

import g4
import g7_lab
from g5_load import ROOT, hashes, save
from g91 import declare_schema
from smoke import admin, monitor, postgres, running


TEST = "catalog_lab::postgres_format_two"
FK = "customers_region_id_fkey"
DROP = f"ALTER TABLE public.customers DROP CONSTRAINT {FK};"
ADD = f"""ALTER TABLE public.customers ADD CONSTRAINT {FK}
          FOREIGN KEY(region_id) REFERENCES public."A.Region"(region_id)"""
RIGHT = f"""
    {DROP}
    ALTER TABLE public."A.Region" RENAME TO old_regions;
    CREATE TABLE public."A.Region" (LIKE public.old_regions INCLUDING ALL);
    INSERT INTO public."A.Region" VALUES (10,'West',true), (20,'South',false);
    GRANT SELECT ON public."A.Region" TO posql_reader;
    {ADD}
"""
LEFT = f"""
    ALTER TABLE public.customers RENAME TO old_customers;
    CREATE TABLE public.customers (LIKE public.old_customers INCLUDING ALL);
    INSERT INTO public.customers SELECT * FROM public.old_customers;
    UPDATE public.customers SET region_id=20 WHERE customer_id=1;
    GRANT SELECT ON public.customers TO posql_reader;
    {ADD}
"""
CHANGES = {
    "fk_missing": (DROP, ADD),
    "fk_unvalidated": (DROP + ADD + " NOT VALID", f"ALTER TABLE public.customers VALIDATE CONSTRAINT {FK}"),
    "fk_target": (DROP + ADD.replace('"A.Region"', 'old_regions'), DROP + ADD),
    "fk_column": (DROP + ADD.replace("KEY(region_id)", "KEY(other_id)"), DROP + ADD),
    "left_select": ("REVOKE SELECT ON public.customers FROM posql_reader",
                    "GRANT SELECT ON public.customers TO posql_reader"),
    "right_select": ('REVOKE SELECT ON public."A.Region" FROM posql_reader',
                     'GRANT SELECT ON public."A.Region" TO posql_reader'),
    "collation": ('''ALTER TABLE public."A.Region" ALTER COLUMN region_code TYPE varchar(50) COLLATE "C"''',
                  '''ALTER TABLE public."A.Region" ALTER COLUMN region_code TYPE varchar(50) COLLATE "default"'''),
    "inherited_write": ("CREATE ROLE lab_writer; GRANT UPDATE(sort_key) ON public.customers TO lab_writer;"
                        "GRANT lab_writer TO posql_reader", "REVOKE lab_writer FROM posql_reader"),
    "right_null": ('ALTER TABLE public."A.Region" ALTER COLUMN is_active DROP NOT NULL',
                   'ALTER TABLE public."A.Region" ALTER COLUMN is_active SET NOT NULL'),
}


def exercise(cid, pg):
    cmd = ["cargo", "test", "--locked", "--manifest-path", ROOT / "Cargo.toml",
           "-p", "posql-postgres", "--features", "catalog-lab", "--lib", TEST,
           "--", "--ignored", "--exact", "--nocapture", "--test-threads=1"]
    with monitor(cid) as owner, running(cmd, pg) as process:
        def change(step, sql):
            marker = f"G92PG {step}\n".encode()
            message = b""
            while marker not in message:
                if not select.select([process.stdout], [], [], 180)[0]:
                    raise RuntimeError("PG fixture timed out at " + step)
                chunk = os.read(process.stdout.fileno(), 4096)
                if not chunk:
                    raise RuntimeError("Rust fixture stopped before " + step)
                message += chunk
            # No changes while the reader holds a lock. This also covers the
            # failed executions preceding each restore.
            g4.eventually(lambda: owner("""
                SELECT count(*)=1 AND bool_and(ssl AND state='idle' AND xact_start IS NULL
                    AND NOT EXISTS (SELECT 1 FROM pg_locks l WHERE l.pid=a.pid))
                FROM pg_stat_activity a JOIN pg_stat_ssl USING(pid)
                WHERE usename='posql_reader';
            """) == "t", "expected one idle TLS session without locks")
            if sql:
                g4.check(owner(f"BEGIN; SET LOCAL lock_timeout='2s'; {sql}; COMMIT; SELECT 1;") == "1",
                         "fixture change failed")
            g4.send(process, step)

        change("right_oid", RIGHT)
        change("left_oid", LEFT)
        for step, (damage, repair) in CHANGES.items():
            change(step, damage)
            change("restore", repair)
        change("done", None)
        g4.check(process.wait(timeout=15) == 0, "Rust catalog tests failed")
    g4.connections(cid, 0)


def run():
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, *_ = g7_lab.secure_pg(cid, pg, Path(tmp))
        declare_schema(cid)
        admin(cid, """
            ALTER TABLE public.regions RENAME TO "A.Region";
            ALTER TABLE public.customers ADD COLUMN other_id integer;
            INSERT INTO public.customers (customer_id,customer_name)
                SELECT i, CASE i WHEN 4 THEN '' WHEN 5 THEN repeat('🌏', 25)
                    WHEN 6 THEN 'Huế  ' WHEN 7 THEN repeat('A', 50)
                    WHEN 8 THEN 'Huế' || chr(9) END
                FROM generate_series(4,1001) i;
        """)
        exercise(cid, pg)
        print("PASS COUNT-92 PG-92 CACHE-92 Rust executor, TLS, live changes and cleanup")
        return {
            "version": admin(cid, "SHOW server_version"),
            "tls": True, "sessions_after": 0, "rust": TEST,
            "sha256": hashes(dict(runner=Path(__file__), fixture=HERE / "g91.py",
                                  rust=ROOT / "crates/posql-postgres/src/catalog_lab.rs",
                                  catalog=ROOT / "crates/posql-catalog/src/lab-v2.toml")),
            "COUNT-92": dict(counts=[0, 1, 1001], cast="22003", overflow="simulated",
                             invalid_rejected=["NULL", "negative", "physical_origin"]),
            "CACHE-92": dict(reuse=True, types=["INT4", "TEXT"], units=[50, 4000],
                             epochs=[1, 2], stale_rejected=True, text_truncation=False),
            "PG-92": dict(replaced=["right", "left"], reversed_lock_order=True,
                          invalid_then_restored=list(CHANGES), empty_origin_checks=True),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = run()
    if args.out:
        save(args.out, report)
