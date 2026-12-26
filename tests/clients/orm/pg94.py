#!/usr/bin/env python3
"""Run the Rust format 4 lab as the TLS reader. Only the fixture owner applies DDL."""
import argparse
import os
from pathlib import Path
import select
import tempfile

import fixture94 as fx
from g91 import ROOT, g4, g7_lab, hashes, save
from smoke import admin, monitor, postgres, running

TEST = "catalog_lab::relational::postgres_format_four"
REPLACE = """
    ALTER TABLE public.payments RENAME TO payments_old;
    CREATE TABLE public.payments (LIKE public.payments_old INCLUDING ALL);
    ALTER TABLE public.payments ADD FOREIGN KEY (order_id) REFERENCES public.orders;
    INSERT INTO public.payments SELECT * FROM public.payments_old;
    GRANT SELECT ON public.payments TO posql_reader;
    CREATE TABLE public.child_payments () INHERITS (public.payments);
    INSERT INTO public.child_payments VALUES (1,101,1.00);
"""


def replace_constraint(name, table, wanted, broken):
    prefix = f"ALTER TABLE public.{table} DROP CONSTRAINT {name}, ADD CONSTRAINT {name} "
    return prefix + broken, prefix + wanted


CHANGES = {
    "key_removed": ("ALTER TABLE public.order_lines DROP CONSTRAINT order_lines_pkey",
                    "ALTER TABLE public.order_lines ADD PRIMARY KEY (order_id,line_no)"),
    "key_order": replace_constraint("order_lines_pkey", "order_lines",
                                    "PRIMARY KEY (order_id,line_no)", "PRIMARY KEY (line_no,order_id)"),
    "not_valid": replace_constraint("order_lines_order_id_fkey", "order_lines",
                                    "FOREIGN KEY (order_id) REFERENCES public.orders",
                                    "FOREIGN KEY (order_id) REFERENCES public.orders NOT VALID"),
    "false_self": replace_constraint("orders_previous_order_id_fkey", "orders",
                                     "FOREIGN KEY (previous_order_id) REFERENCES public.orders",
                                     "FOREIGN KEY (order_id) REFERENCES public.orders"),
    "wrong_target": replace_constraint("payments_order_id_fkey", "payments",
                                       "FOREIGN KEY (order_id) REFERENCES public.orders",
                                       "FOREIGN KEY (order_id) REFERENCES public.payments"),
    "wrong_check": replace_constraint("payments_amount_check", "payments",
                                      "CHECK (amount > '-Infinity'::numeric AND amount < 'Infinity'::numeric)",
                                      "CHECK (payment_id > 0)"),
    "scale": ("ALTER TABLE public.payments ALTER COLUMN amount TYPE numeric(13,3)",
              "ALTER TABLE public.payments ALTER COLUMN amount TYPE numeric(12,2)"),
    "select_revoked": ("REVOKE SELECT ON public.payments FROM posql_reader",
                       "GRANT SELECT ON public.payments TO posql_reader"),
    "inherited_write": ("CREATE ROLE writer94; GRANT UPDATE(amount) ON public.payments TO writer94; "
                        "GRANT writer94 TO posql_reader", "REVOKE writer94 FROM posql_reader"),
}


def exercise(cid, pg):
    cmd = ["cargo", "test", "--locked", "--manifest-path", ROOT / "Cargo.toml",
           "-p", "posql-postgres", "--features", "catalog-lab", "--lib", TEST,
           "--", "--ignored", "--exact", "--nocapture", "--test-threads=1"]
    with monitor(cid) as owner, running(cmd, pg) as process:
        def change(step, sql):
            marker = f"G94PG {step}\n".encode()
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

        for name, (broken, repaired) in CHANGES.items():
            change(name, broken)
            change("restore", repaired)
        change("replace", REPLACE)
        change("add", "ALTER TABLE public.payments ADD COLUMN extra int")
        change("done", None)
        g4.check(process.wait(timeout=15) == 0, "Rust TLS lab failed")
    g4.connections(cid, 0)


def run():
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, *_ = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid)
        exercise(cid, pg)
        print("PASS PG-94 CACHE-94 Rust reader, permissions, constraint drift, inheritance and OID changes")
        return {
            "version": admin(cid, "SHOW server_version"), "tls": True, "sessions_after": 0, "rust": TEST,
            "sha256": hashes(dict(runner=Path(__file__), fixture=Path(fx.__file__), ddl=fx.DDL, cases=fx.CASES,
                                  rust=ROOT / "crates/posql-postgres/src/catalog_lab/relational.rs",
                                  catalog=fx.CATALOG)),
            "PG-94": dict(concurrent_reverse=True, self_reference=True, replaced=True, inherited_row_excluded=True,
                          invalid_then_restored=list(CHANGES), origin_rejections=True, empty_results=True),
            "CACHE-94": dict(reuse_with_null=True, changed_oid=True, oversized_bypass=True, stale_epoch_rejected=True),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = run()
    if args.out:
        save(args.out, report)
