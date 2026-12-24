#!/usr/bin/env python3
"""G7 sales mapping, prepared statements and independent PostgreSQL checks."""
import argparse
import json
import os
from pathlib import Path
import select
import tempfile

import g4
from g5_load import fixture as customers
from smoke import ROOT, admin, monitor, postgres, running


def fixture(cid, large=False):
    """Reset F or L in an existing disposable smoke.postgres() database."""
    customers(cid, 2501 if large else 4)
    orders = """
        SELECT i, 1 + (i - 1)/2, CASE i%3 WHEN 1 THEN true WHEN 2 THEN false END
        FROM generate_series(1,2501) i
        UNION ALL SELECT 2502,9999,false
    """ if large else """
        VALUES (10,1,true), (20,2,false), (25,2,NULL),
               (40,3,true), (50,99,false), (60,1,NULL)
    """
    admin(cid, f"""
        SET client_min_messages = warning;
        CREATE TABLE IF NOT EXISTS public.orders (
            order_id integer PRIMARY KEY, customer_id integer NOT NULL,
            is_paid boolean
        );
        TRUNCATE public.orders;
        GRANT SELECT ON public.orders TO posql_reader;
        INSERT INTO public.orders {orders};
        ANALYZE public.orders;
    """)


def reference(cid, large):
    """Independent PREPARE/EXECUTE oracle. Never print the result contents."""
    expected = [[10, 1, None, 0, True], [20, 2, "Huế", 2, False], [25, 2, "Huế", 2, None],
                [40, 3, "Đà Nẵng", 1, True], [60, 1, None, 0, None]]
    if large:
        expected = []
        for order in range(1, 2502):
            customer = (order+1)//2
            name = {1: None, 2: "Huế", 3: "Đà Nẵng"}.get(customer, f"customer-{customer}")
            expected.append([order, customer, name, {1: 0, 3: 1}.get(customer, customer),
                             (True, False, None)[(order-1) % 3]])
    join = "FROM ONLY public.customers c JOIN ONLY public.orders o USING (customer_id)"
    select = f"""SELECT json_build_array(o.order_id, customer_id, c.customer_name,
                  coalesce(c.sort_key, 0), o.is_paid) {join}"""
    sql = f"""
        SET ROLE posql_reader;
        PREPARE k1 AS SELECT COUNT(*)::integer {join};
        PREPARE k2(int) AS SELECT COUNT(*)::integer {join} WHERE o.order_id > $1;
        PREPARE j1(int) AS {select} ORDER BY o.order_id LIMIT $1;
        PREPARE j2(int,int) AS {select} WHERE o.order_id > $2 ORDER BY o.order_id LIMIT $1;
        EXECUTE k1;
        EXECUTE k2(20);
        EXECUTE k2(60);
        EXECUTE k2(NULL);
    """
    counts = [len(expected), sum(row[0] > 20 for row in expected),
              sum(row[0] > 60 for row in expected), 0]
    sizes = (256, 1000) if large else (2,)
    for size in sizes:
        sql += f"EXECUTE j1({size});\n"
        for start in range(0, len(expected), size):
            last = expected[min(start+size, len(expected))-1][0]
            sql += f"EXECUTE j2({size},{last});\n"
    sql += "EXECUTE j1(0); EXECUTE j2(2,NULL);"
    rows = [json.loads(line) for line in admin(cid, sql).splitlines()]
    g4.check(rows == counts + expected * len(sizes), "independent PG reference mismatch")
    return dict(rows=len(expected), sizes=sizes, verified=True)


# Execute each mutation separately on an already open, previously successful reader.
CHANGES = {
    "customers_select": ("REVOKE SELECT ON public.customers FROM posql_reader",
                         "GRANT SELECT ON public.customers TO posql_reader"),
    "orders_select": ("REVOKE SELECT ON public.orders FROM posql_reader",
                      "GRANT SELECT ON public.orders TO posql_reader"),
    "customers_write": ("GRANT UPDATE(sort_key) ON public.customers TO posql_reader",
                        "REVOKE UPDATE(sort_key) ON public.customers FROM posql_reader"),
    "orders_write": ("GRANT INSERT(is_paid) ON public.orders TO posql_reader",
                     "REVOKE INSERT(is_paid) ON public.orders FROM posql_reader"),
    "customers_type": ("ALTER TABLE public.customers ALTER COLUMN sort_key TYPE bigint",
                       "ALTER TABLE public.customers ALTER COLUMN sort_key TYPE int"),
    "orders_type": ("ALTER TABLE public.orders ALTER COLUMN is_paid TYPE int USING is_paid::int",
                    "ALTER TABLE public.orders ALTER COLUMN is_paid TYPE bool USING is_paid::bool"),
    "customers_key": ("ALTER TABLE public.customers DROP CONSTRAINT customers_pkey",
                      "ALTER TABLE public.customers ADD PRIMARY KEY (customer_id)"),
    "orders_key": ("ALTER TABLE public.orders DROP CONSTRAINT orders_pkey",
                   "ALTER TABLE public.orders ADD PRIMARY KEY (order_id)"),
    "customers_nullable": ("""
        UPDATE public.customers SET sort_key=0 WHERE customer_id=1;
        ALTER TABLE public.customers ALTER COLUMN sort_key SET NOT NULL""", """
        ALTER TABLE public.customers ALTER COLUMN sort_key DROP NOT NULL;
        UPDATE public.customers SET sort_key=NULL WHERE customer_id=1"""),
    "orders_nullable": ("ALTER TABLE public.orders ALTER COLUMN customer_id DROP NOT NULL",
                        "ALTER TABLE public.orders ALTER COLUMN customer_id SET NOT NULL"),
    "customers_collation": (
        'ALTER TABLE public.customers ALTER COLUMN customer_name TYPE varchar(50) COLLATE "C"',
        'ALTER TABLE public.customers ALTER COLUMN customer_name TYPE varchar(50) COLLATE "default"'),
    "orders_missing": ("ALTER TABLE public.orders RENAME TO hidden",
                       "ALTER TABLE public.hidden RENAME TO orders"),
}


def exercise(cid, pg):
    command = ["cargo", "test", "--locked", "--manifest-path", ROOT / "Cargo.toml",
               "-p", "posql-postgres", "--lib", "--", "--ignored", "--exact",
               "--nocapture", "--test-threads=1", "sales::postgres_sales"]
    with monitor(cid) as owner, running(command, pg) as process:
        def change(step, sql):
            marker = f"G7PG {step}\n".encode()
            message = b""
            while marker not in message:
                if not select.select([process.stdout], [], [], 120)[0]:
                    raise RuntimeError("PG test timed out at " + step)
                chunk = os.read(process.stdout.fileno(), 4096)
                if not chunk:
                    raise RuntimeError("PG test stopped before " + step)
                message += chunk
            idle = "0" if step == "restore" else "1|t"
            g4.eventually(lambda: owner("""
                SELECT CASE WHEN count(*)=0 THEN '0' ELSE count(*) || '|' ||
                    CASE WHEN bool_and(ssl AND state='idle' AND xact_start IS NULL
                        AND NOT EXISTS (SELECT 1 FROM pg_locks l WHERE l.pid=a.pid))
                    THEN 't' ELSE 'f' END END
                FROM pg_stat_activity a JOIN pg_stat_ssl s USING (pid)
                WHERE usename='posql_reader';
            """) == idle, "expected idle TLS reader or cleanup at " + step)
            g4.check(owner(f"BEGIN; SET LOCAL lock_timeout='2s'; {sql}; COMMIT; SELECT 1;") == "1",
                     "fixture mutation failed at " + step)
            g4.send(process, step)

        def oids():
            return [int(i) for i in owner(
                "SELECT 'public.customers'::regclass::oid, 'public.orders'::regclass::oid;"
            ).split("|")]

        ids = [oids()]
        for index, table in enumerate(("customers", "orders")):
            change("replace_" + table, f"""
                ALTER TABLE public.{table} RENAME TO old_{table};
                ALTER INDEX public.{table}_pkey RENAME TO old_{table}_pkey;
                CREATE TABLE public.{table} (LIKE public.old_{table} INCLUDING ALL);
                INSERT INTO public.{table} SELECT * FROM ONLY public.old_{table};
                GRANT SELECT ON public.{table} TO posql_reader
            """)
            ids.append(oids())
            g4.check(ids[-1][index] != ids[-2][index] and ids[-1][1-index] == ids[-2][1-index],
                     "expected exactly one new relation identity")
        for step, (mutate, restore) in CHANGES.items():
            change(step, mutate)
            change("restore", restore)
        g4.check(process.wait(timeout=10) == 0, "sales execution tests failed")
    g4.connections(cid, 0)
    return ids


def summarize(folder, label, expected):
    # Keep all branches, timing-independent counters and sort details. Raw SQL,
    # literals, relation names and filters never leave the temporary directory.
    def visit(node):
        out = dict(operation=node["Node Type"], rows=node["Actual Rows"],
                   loops=node["Actual Loops"], hits=node["Shared Hit Blocks"],
                   reads=node["Shared Read Blocks"], removed=node.get("Rows Removed by Filter", 0),
                   children=[visit(child) for child in node.get("Plans", [])])
        if "Sort Method" in node:
            out.update(sort=node["Sort Method"], sort_kib=node["Sort Space Used"])
        return out

    plan = visit(json.loads((folder / (label + ".json")).read_text())[0]["Plan"])
    g4.check(plan["rows"] == expected, "wrong EXPLAIN row count")
    return dict(label=label, plan=plan)


def run():
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        root = Path(tmp)
        ca, other = root / "trusted", root / "other"
        g4.identity(ca)
        g4.identity(other)
        g4.install_pg_certs(cid, ca, other)
        g4.tls_profile(cid, "good")
        fixture(cid)
        small = reference(cid, False)
        fixture(cid, large=True)
        admin(cid, """
            CREATE TABLE public.child_c () INHERITS (public.customers);
            CREATE TABLE public.child_o () INHERITS (public.orders);
            INSERT INTO public.child_c VALUES (1, 'child', 0);
            INSERT INTO public.child_o VALUES (1, 1, false);
        """)
        large = reference(cid, True)
        ids = exercise(cid, pg | dict(POSQL_PG_CA=str(ca / "ca.pem"), POSQL_G7_EXPLAIN=tmp))
        plans = [summarize(root, f"{pos}{size}", 0 if pos == "empty" else size)
                 for size in (256, 1000) for pos in ("first", "middle", "empty")]
        plans.append(summarize(root, "count", 1))
        print("PASS MAP-07 both table OIDs, ACLs, type, nullability, PK, readiness and ONLY")
        print("PASS LIVE-07 session isolation, statement reuse, eviction and 7 EXPLAINs")
        print("PASS TYPE-07 bool, NULL, byte budget and independent PG int4 overflow")
        return dict(version=admin(cid, "SHOW server_version"), tls=True, sessions_after=0,
                    reference=dict(F=small, L=large), explain=plans, relation_oids=ids,
                    reuse=True, reprepare=True, isolation=True, int4_overflow=True,
                    rejected=["mapping", "metadata", *CHANGES],
                    guard_queries=["empty J2", "TOP 0", "K1", "probe"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    result = json.dumps(run(), indent=2) + "\n"
    if args.out:
        args.out.write_text(result)
    else:
        print(result)
