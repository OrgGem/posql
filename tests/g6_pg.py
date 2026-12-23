#!/usr/bin/env python3
"""PLAN-06, LIVE-06 and six EXPLAINs on a disposable loopback PostgreSQL."""
import argparse
import json
import os
from pathlib import Path
import select
import tempfile

import g4
from smoke import ROOT, admin, monitor, postgres, running

# Only the fixture owner can change data. Each step runs between requests on
# the same Rust reader. Empty pages must still revalidate the entire mapping.
CHANGES = {
    "revoke": ("REVOKE SELECT ON public.customers FROM posql_reader",
               "GRANT SELECT ON public.customers TO posql_reader"),
    "write": ("GRANT UPDATE(customer_name) ON public.customers TO posql_reader",
              "REVOKE UPDATE(customer_name) ON public.customers FROM posql_reader"),
    "type": ("ALTER TABLE public.customers ALTER COLUMN sort_key TYPE bigint",
             "ALTER TABLE public.customers ALTER COLUMN sort_key TYPE int"),
    "key": ("ALTER TABLE public.customers DROP CONSTRAINT customers_pkey",
            "ALTER TABLE public.customers ADD PRIMARY KEY (customer_id)"),
    "invalid_table": ("""
        ALTER TABLE public.customers RENAME TO previous;
        CREATE TABLE public.customers(customer_id integer PRIMARY KEY,
                                      customer_name varchar(49), sort_key integer);
        GRANT SELECT ON public.customers TO posql_reader""",
        "DROP TABLE public.customers; ALTER TABLE public.previous RENAME TO customers")
}


def exercise(cid, pg):
    command = ["cargo", "test", "--locked", "--manifest-path", ROOT / "Cargo.toml",
               "-p", "posql-postgres", "--lib", "--", "--ignored", "--exact",
               "--nocapture", "--test-threads=1", "pagination::postgres_pages"]
    with monitor(cid) as owner, running(command, pg) as process:
        def change(step, sql):
            # The child prints one marker and waits for a reply. It never
            # receives owner credentials or SQL to run on the fixture's behalf.
            marker = f"G6PG {step}\n".encode()
            message = b""
            while marker not in message:
                if not select.select([process.stdout], [], [], 120)[0]:
                    raise RuntimeError("PG fixture timed out at " + step)
                chunk = os.read(process.stdout.fileno(), 4096)
                if not chunk:
                    raise RuntimeError("PG fixture stopped before " + step)
                message += chunk
            if step != "restore":
                g4.eventually(lambda: owner("""
                    SELECT count(*) = 1 AND bool_and(ssl AND state='idle' AND xact_start IS NULL
                        AND NOT EXISTS (SELECT 1 FROM pg_locks l WHERE l.pid=a.pid))
                    FROM pg_stat_activity a JOIN pg_stat_ssl USING (pid)
                    WHERE usename='posql_reader';
                """) == "t", "expected an idle TLS reader without locks")
            g4.check(owner(f"BEGIN; SET LOCAL lock_timeout='2s'; {sql}; COMMIT; SELECT 1;") == "1",
                     "could not update isolated PG fixture")
            g4.send(process, step)

        change("live", """
            DELETE FROM ONLY public.customers WHERE customer_id NOT IN (1,3,5,7);
            UPDATE ONLY public.customers SET customer_name='old' WHERE customer_id=5""")
        change("commit", """
            INSERT INTO public.customers VALUES (2,'Huế',2), (4,'customer-4',4);
            UPDATE ONLY public.customers SET customer_name='customer-5' WHERE customer_id=5;
            DELETE FROM ONLY public.customers WHERE customer_id=7""")
        change("replace", """
            ALTER TABLE public.customers RENAME TO archived;
            ALTER INDEX public.customers_pkey RENAME TO archived_pkey;
            CREATE TABLE public.customers (LIKE public.archived INCLUDING ALL);
            GRANT SELECT ON public.customers TO posql_reader;
            INSERT INTO public.customers VALUES (2,'Huế',2)""")
        for step, (modify, restore) in CHANGES.items():
            change(step, modify)
            change("restore", restore)
        g4.check(process.wait(timeout=10) == 0, "Rust page tests failed")
    g4.connections(cid, 0)


def summarize(path, size, position):
    # Never export raw plans, filters, parameter values or relation names.
    node = json.loads((path / f"{size}-{position}.json").read_text())[0]["Plan"]
    count = 2501 % size if position == "last" else size
    g4.check(node["Node Type"] == "Limit" and node["Actual Rows"] == count,
             "EXPLAIN returned an unexpected number of rows")
    summary = dict(size=size, position=position, rows=count, hits=node["Shared Hit Blocks"],
                   reads=node["Shared Read Blocks"], nodes=[])
    while node:
        summary["nodes"].append(node["Node Type"])
        if "Sort Method" in node:
            summary.update(sort=node["Sort Method"], sort_kib=node["Sort Space Used"])
        node = node.get("Plans", [None])[0]
    return summary


def run():
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        root = Path(tmp)
        ca, other = root / "trusted", root / "other"
        g4.identity(ca)
        g4.identity(other)
        g4.install_pg_certs(cid, ca, other)
        g4.tls_profile(cid, "good")
        admin(cid, """
            INSERT INTO public.customers
                SELECT i, 'customer-' || i, i FROM generate_series(4,2501) i;
            CREATE TABLE public.child () INHERITS (public.customers);
            INSERT INTO public.child VALUES (1, 'not-in-mapping', NULL);
            ANALYZE public.customers;
        """)
        exercise(cid, pg | dict(POSQL_PG_CA=str(ca / "ca.pem"), POSQL_G6_EXPLAIN=tmp))
        plans = [summarize(root, size, position) for size in (256, 1000)
                 for position in ("first", "middle", "last")]
        print("PASS PLAN-06 prepared statement reuse, eviction, 6 EXPLAINs")
        print("PASS LIVE-06 commits, OID replacement, 7 empty-page failures, TLS cleanup")
        return dict(version=admin(cid, "SHOW server_version"), explain=plans, tls=True,
                    reuse=True, reprepare=True, live=True, sessions_after=0,
                    prepared_checks=dict(top=["literal", "parameter"], sizes=[256, 1000],
                                         walks_per_session=2, selects_per_session=4,
                                         catalogs_per_session=1),
                    empty_rejections=["mapping", "metadata", *CHANGES])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    result = json.dumps(run(), indent=2) + "\n"
    if args.out:
        args.out.write_text(result)
    else:
        print(result)
