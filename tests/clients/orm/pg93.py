#!/usr/bin/env python3
"""Run the Rust format 3 adapter under TLS. Only this lab owner changes DDL."""
import argparse
import os
from pathlib import Path
import select
import tempfile

import fixture93 as fx
from g91 import ROOT, declare_schema, g4, g7_lab, hashes, save
from smoke import admin, monitor, postgres, running


TEST = "catalog_lab::typed::postgres_format_three"
TABLE = 'public."Products.3"'
REPLACE = f"""
    ALTER TABLE {TABLE} RENAME TO products_old;
    CREATE TABLE {TABLE} (LIKE public.products_old INCLUDING ALL);
    INSERT INTO {TABLE} SELECT * FROM public.products_old;
    UPDATE {TABLE} SET tier = 2 WHERE product_id=1;
    GRANT SELECT ON {TABLE} TO posql_reader;
"""
# 256 rows of 32 copies of a 63-unit string, four units shorter in
# row one. The exact ROW bytes are 256*(1 + 32*(2+126)) - 32*2*4.
WIDE = f"""
    INSERT INTO {TABLE}(product_id,sku,tier,price,updated_at,label,ratio)
    SELECT i,i,1,0,'2000-01-01',repeat('X', CASE WHEN i=7 THEN 59 ELSE 63 END),0
    FROM generate_series(7,1007) i;
"""


def alter(field, action):
    return f'ALTER TABLE {TABLE} ALTER COLUMN {field} {action}'


def constraint(column, expected, damaged):
    name = f'products_{column}_check'
    prefix = f'ALTER TABLE {TABLE} DROP CONSTRAINT {name}, ADD CONSTRAINT {name} CHECK '
    return (prefix + damaged, prefix + expected)


TIER = "(tier >= 0 AND tier <= 255)"
CHANGES = {
    "not_valid": constraint("tier", TIER, TIER + " NOT VALID"),
    "other_column": constraint("tier", TIER, "(product_id >= 0 AND product_id <= 255)"),
    "weakened": constraint("tier", TIER, f"({TIER} OR TRUE)"),
    "length": constraint("tag", "(octet_length(tag) <= 16)", "(octet_length(tag) <= 17)"),
    "utf16": constraint("label", r"""(char_length(label) + regexp_count(label COLLATE "C",
        U&'[\+010000-\+10FFFF]') <= 80)""", "(char_length(label) <= 80)"),
    "scale": (alter("price", "TYPE numeric(13,3)"), alter("price", "TYPE numeric(12,2)")),
    "timestamp_precision": (alter("updated_at", "TYPE timestamp(6)"), alter("updated_at", "TYPE timestamp(3)")),
    "nullable": (alter("tier", "DROP NOT NULL"), alter("tier", "SET NOT NULL")),
    "select_revoked": (f"REVOKE SELECT ON {TABLE} FROM posql_reader",
                       f"GRANT SELECT ON {TABLE} TO posql_reader"),
    "inherited_write": (f"CREATE ROLE writer93; GRANT UPDATE(extra) ON {TABLE} TO writer93; "
                        "GRANT writer93 TO posql_reader", "REVOKE writer93 FROM posql_reader"),
}


def exercise(cid, pg):
    cmd = ["cargo", "test", "--locked", "--manifest-path", ROOT / "Cargo.toml",
           "-p", "posql-postgres", "--features", "catalog-lab", "--lib", TEST,
           "--", "--ignored", "--exact", "--nocapture", "--test-threads=1"]
    with monitor(cid) as owner, running(cmd, pg) as process:
        def change(step, sql):
            marker = f"G93PG {step}\n".encode()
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

        change("replace", REPLACE)
        for name, (broken, repaired) in CHANGES.items():
            change(name, broken)
            change("restore", repaired)
        change("wide", WIDE)
        change("done", None)
        g4.check(process.wait(timeout=15) == 0, "Rust TLS lab failed")
    g4.connections(cid, 0)


def run():
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, *_ = g7_lab.secure_pg(cid, pg, Path(tmp))
        # Verify connection-level server_encoding even before schema validation.
        admin(cid, "CREATE DATABASE latin93 TEMPLATE template0 ENCODING 'LATIN1' LOCALE 'C';")
        declare_schema(cid)
        fx.products(cid)
        admin(cid, f"""ALTER TABLE public.products RENAME TO "Products.3";
            ALTER TABLE {TABLE} ADD COLUMN extra int;""")
        exercise(cid, pg)
        print("PASS PG-93 CACHE-93 typed Rust adapter, guarded DDL, numeric/time boundaries, row budget")
        return {
            "version": admin(cid, "SHOW server_version"), "tls": True, "sessions_after": 0, "rust": TEST,
            "sha256": hashes(dict(runner=Path(__file__), fixture=Path(fx.__file__), ddl=fx.DDL, cases=fx.CASES,
                                  rust=ROOT / "crates/posql-postgres/src/catalog_lab/typed.rs",
                                  catalog=fx.CATALOG)),
            "PG-93": dict(non_utf8_rejected=True, replaced=True, dotted_name=True, invalid_then_restored=list(CHANGES),
                          origin_rejections=True, empty_results=True),
            "CACHE-93": dict(reuse_with_null=True, invalidated=["n", "p", "s", "tinyint/smallint", "OID", "computed_origin", "epoch"]),
            "compiler_pg": dict(conditional_overflow_checked=True, three_valued_logic=True, nullable_arms_on_empty=True, cast_overflow=True,
                                decimal_rounding=True, integer_overflow=True, stale_epoch_rejected=True),
            "adapter": dict(max_decimal_precision=38, datetime2_scales=list(range(7)),
                            timezones=["UTC", "Asia/Ho_Chi_Minh"], rows=[1000,1001],
                            exact_row_bytes=1 << 20, projection_width=32),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = run()
    if args.out:
        save(args.out, report)
