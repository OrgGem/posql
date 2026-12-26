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


BOUNDARIES = """
    INSERT INTO public.orders VALUES (201,1,NULL),(202,1,NULL),(203,2,NULL);
    INSERT INTO public.order_lines VALUES (201,1,1,-2,0),(201,2,1,-1,0),
        (202,1,1,2147483647,0),(202,2,1,1,0);
    ALTER TABLE public.payments ADD COLUMN huge numeric(38,2)
        CHECK (huge > '-Infinity'::numeric AND huge < 'Infinity'::numeric);
    INSERT INTO public.payments(payment_id,order_id,amount,huge)
        SELECT i+1000,201,CASE WHEN i=1 THEN 0.01 ELSE 0 END, 5e31
        FROM generate_series(1,20000) AS i;
    INSERT INTO public.payments(payment_id,order_id,amount,huge)
        SELECT i+21000,202,CASE WHEN i=1 THEN -0.01 ELSE 0 END, CASE WHEN i=1 THEN 1e32 END
        FROM generate_series(1,20000) AS i;
    INSERT INTO public.payments(payment_id,order_id,amount) VALUES (41001,203,-10.01),(41002,203,0),(41003,203,0);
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
        change("boundaries", BOUNDARIES)
        change("done", None)
        g4.check(process.wait(timeout=15) == 0, "Rust TLS lab failed")
    g4.connections(cid, 0)


def run():
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, *_ = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid)
        exercise(cid, pg)
        print("PASS PG-94 CACHE-94 Rust reader and AGG-94 SET-94 STREAM-94 adapter checks")
        return {
            "version": admin(cid, "SHOW server_version"), "tls": True, "sessions_after": 0, "rust": TEST,
            "sha256": hashes(dict(runner=Path(__file__), fixture=Path(fx.__file__), ddl=fx.DDL, cases=fx.CASES,
                                  rust=ROOT / "crates/posql-postgres/src/catalog_lab/relational.rs",
                                  catalog=fx.CATALOG)),
            "PG-94": dict(concurrent_reverse=True, self_reference=True, replaced=True, inherited_row_excluded=True,
                          invalid_then_restored=list(CHANGES), origin_rejections=True, empty_results=True),
            "CACHE-94": dict(reuse_with_null=True, changed_oid=True, oversized_bypass=True,
                             stale_epoch_rejected=True, alternating_r12=7, generic_plan_scoped=True,
                             skipped_and_selected_case_overflow=True),
            "AGG-94": dict(null_group=True, empty_having=True, decimal_half_both_signs=20000,
                           integer_average_toward_zero=True, count_overflow="simulated",
                           real_overflows=["sum_int", "avg_int", "sum_bigint", "avg_bigint",
                                           "sum_decimal", "avg_sum_decimal", "avg_result_decimal"]),
            "SET-94": dict(integer_widening=True, repeated_table=True, left_labels=True,
                           operators=["UNION", "UNION ALL", "EXCEPT", "INTERSECT"],
                           both_empty=True, asymmetric_nulls=True, large_operands=True),
            "STREAM-94": dict(adapter=["JOIN", "UNION ALL"], rows=[1000, 1001],
                              saturated_consumer_disconnect=True, session_reused=True),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = run()
    if args.out:
        save(args.out, report)
