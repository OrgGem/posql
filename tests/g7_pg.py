#!/usr/bin/env python3
"""G7 sales mapping and G8 million-order plans on disposable PostgreSQL."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import select
import subprocess as sp
import tempfile
import zipfile

import g4
from g5_load import fixture as customers, save
from smoke import ROOT, admin, docker, monitor, postgres, running

G7 = "f31d5a7104647da5bb353f3414889f4907f4f028"
PG_DIGEST = "sha256:b05ed042e6779f57c6a9b67eb475035c254a7ac8b6dfb1280491aa5bd83da3b8"
PG_SETTINGS = {"server_version_num": "170012", "shared_buffers": "128MB",
               "work_mem": "4MB", "jit": "on", "plan_cache_mode": "auto"}
PLAN_MODULE = Path("crates/posql-postgres/src/sales/plans.rs")
MILLION_PAGES = {"first256": (256, None), "first1000": (1000, None),
                 "middle256": (256, 500_000), "middle1000": (1000, 500_000)}
# Independent expectations frozen in docs/g8/plans.md.
MILLION_SHA256 = {
    "first256": "e0fe73106609e17a59c923b5d2a314c9966d541d3f8e00c53e998d0c1ad72e48",
    "first1000": "6371a8b9d715d52ce942e4f54639794d2484d29e66df337a02b40e76efdbd9f4",
    "middle256": "81123456935b2de7b1347c4e98ecb3d5cd8aa9581c49b243067e60e7b95d54d5",
    "middle1000": "498e1dc23a75dfa0bdab068b5d9aa868049204ada1e4be01e0d8a292c7407d33",
}
SQL_SHA256 = {
    "before": {None: "ca08e7c1b5f8988e8369162801bd29e33a8d2af8b3e8c838dcd570f3df2ea6c2",
               500_000: "86a56daa043ac1b5fcc904b3d225f682f2c7a03cfadabd84447889d00470c0f2"},
    "after": {None: "1341cf42980064913dc8bc8d3e02275610cdc736f26a79ea851f3d9da642bc5b",
              500_000: "2a6471e7374f8f30f4c1575d2b38dce7b559bbb8958312fdb4e7472a15506bed"},
}


def million_fixture(cid):
    """Reset M on a disposable PG. Shared by PLAN-08 and PERF-08."""
    customers(cid, 500_000)
    checks = admin(cid, """
        SET client_min_messages = warning;
        CREATE TABLE IF NOT EXISTS public.orders (
            order_id integer PRIMARY KEY, customer_id integer NOT NULL, is_paid boolean
        );
        TRUNCATE public.orders;
        INSERT INTO public.orders
            SELECT i, 1 + (i - 1)/2, CASE i%3 WHEN 1 THEN true WHEN 2 THEN false END
            FROM generate_series(1,1000000) i;
        GRANT SELECT ON public.orders TO posql_reader;
        ANALYZE public.orders;
        SELECT count(*) = 2 AND bool_and(indisprimary AND indisvalid AND indnkeyatts = 1
                   AND indoption[0] = 0 AND amname = 'btree')
        FROM pg_index i JOIN pg_class c ON i.indexrelid = c.oid
        JOIN pg_am m ON c.relam = m.oid
        WHERE indrelid IN ('public.customers'::regclass,'public.orders'::regclass);
        SET ROLE posql_reader;
        SELECT count(*), min(customer_id), max(customer_id) FROM ONLY public.customers;
        SELECT count(*), min(order_id), max(order_id),
               bool_and(customer_id = 1 + (order_id - 1)/2)
        FROM ONLY public.orders;
        SELECT count(*), count(*) FILTER (WHERE order_id > 500000)
        FROM ONLY public.orders JOIN ONLY public.customers USING (customer_id);
    """).splitlines()
    # The unique consecutive keys and exact customer formula imply two orders each.
    g4.check(checks == ["t", "500000|1|500000", "1000000|1|1000000|t", "1000000|500000"],
             "M requires two default primary indexes, two orders per customer and exact counts")


def million_reference(cid):
    for label, (size, after) in MILLION_PAGES.items():
        where = "" if after is None else f"WHERE order_id > {after}"
        rows = admin(cid, f"""
            SET ROLE posql_reader;
            SELECT json_build_array(order_id, customer_id, customer_name,
                                    coalesce(sort_key,0), is_paid)
            FROM ONLY public.orders JOIN ONLY public.customers USING (customer_id)
            {where} ORDER BY order_id LIMIT {size};
        """).splitlines()
        data = "".join(json.dumps(json.loads(row), ensure_ascii=False, separators=(',', ':')) + "\n"
                       for row in rows)
        g4.check(len(rows) == size and hashlib.sha256(data.encode()).hexdigest() == MILLION_SHA256[label],
                 "independent PG page mismatch for " + label)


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


# Keep every mapped column intact except the property under test. The
# relations under test are disposable copies (see replace_* below).
for table, key in (("customers", "customer_id"), ("orders", "order_id")):
    alter = f"ALTER TABLE public.{table}"
    drop, restore = CHANGES[table + "_key"]
    CHANGES[table + "_unique"] = (
        f"{drop}; {alter} ADD CONSTRAINT lab_key UNIQUE ({key})",
        f"{alter} DROP CONSTRAINT lab_key; {restore}")
    CHANGES[table + "_composite"] = (
        f"{drop}; {alter} ADD COLUMN lab_part int NOT NULL DEFAULT 0, "
        f"ADD CONSTRAINT lab_key PRIMARY KEY ({key}, lab_part)",
        f"{alter} DROP CONSTRAINT lab_key, DROP COLUMN lab_part; {restore}")
    CHANGES[table + "_id_nullable"] = (
        f"{drop}; {alter} ALTER COLUMN {key} DROP NOT NULL",
        f"{alter} ALTER COLUMN {key} SET NOT NULL; {restore}")


def sales_command(source, test):
    return ["cargo", "test", "--locked", "--manifest-path", source / "Cargo.toml",
            "-p", "posql-postgres", "--lib", "--", "--ignored", "--exact",
            "--nocapture", "--test-threads=1", "sales::" + test]


def exercise(cid, pg):
    command = sales_command(ROOT, "postgres_sales")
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
            idle = "0" if step in ("restore", "nullable_sort") else "1|t"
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
        change("nullable_sort", """
            TRUNCATE public.customers;
            INSERT INTO public.customers (customer_id, customer_name, sort_key) VALUES
                (1,NULL,NULL),(2,NULL,2),(3,NULL,2),(4,NULL,-1),(5,NULL,NULL),(6,NULL,0)
        """)
        g4.check(process.wait(timeout=10) == 0, "sales execution tests failed")
    g4.connections(cid, 0)
    return ids


def summarize(folder, label, expected, *, require_limit=True, scan_costs=False):
    # Keep all branches, timing-independent counters and sort details. Raw SQL,
    # literals, relation names and filters never leave the temporary directory.
    def visit(node):
        out = dict(operation=node["Node Type"], rows=node["Actual Rows"],
                   loops=node["Actual Loops"], hits=node["Shared Hit Blocks"],
                   reads=node["Shared Read Blocks"], removed=node.get("Rows Removed by Filter", 0),
                   children=[visit(child) for child in node.get("Plans", [])])
        if "Sort Method" in node:
            out.update(sort=node["Sort Method"], sort_kib=node["Sort Space Used"])
        if scan_costs:
            out.update(temp_read=node["Temp Read Blocks"], temp_written=node["Temp Written Blocks"],
                       workers=node.get("Workers Launched", 0))
            if out["operation"].endswith(" Scan"):
                # Actual Rows is the average per loop, rounded by PostgreSQL.
                # Parallel participants are already reflected in Actual Loops.
                out.update(estimated_output=out["rows"]*out["loops"],
                           estimated_filtered=out["removed"]*out["loops"])
        return out

    [statement] = json.loads((folder / (label + ".json")).read_text())
    plan = visit(statement["Plan"])
    page = dict(label=label, plan=plan, sort_nodes=sort_count(plan))
    check_page(page, expected, limited=require_limit and label != "count", scan_costs=scan_costs)
    return page


def check_page(page, expected, *, limited=True, scan_costs=False):
    """Recheck an entire saved tree without trusting precomputed counts."""
    counters = ("rows", "loops", "hits", "reads", "removed")
    if scan_costs:
        counters += ("temp_read", "temp_written", "workers")

    def visit(node):
        g4.check(isinstance(node["operation"], str) and node["operation"]
                 and isinstance(node["children"], list)
                 and all(type(node[k]) is int and node[k] >= 0 for k in counters),
                 "invalid EXPLAIN counters")
        if scan_costs and node["operation"].endswith(" Scan"):
            g4.check(node["estimated_output"] == node["rows"] * node["loops"]
                     and node["estimated_filtered"] == node["removed"] * node["loops"],
                     "incorrect loop-adjusted scan count")
        for child in node["children"]:
            visit(child)

    plan = page["plan"]
    visit(plan)
    g4.check(plan["rows"] == expected and plan["loops"] == 1, "wrong EXPLAIN rows or loops")
    g4.check((plan["operation"] == "Limit") == limited and (not limited or len(plan["children"]) == 1),
             "unexpected page limit or child count")
    g4.check(page["sort_nodes"] == sort_count(plan), "inconsistent Sort count")


def sort_count(plan):
    return (int(plan["operation"] in ("Sort", "Incremental Sort"))
            + sum(sort_count(child) for child in plan["children"]))


def lab_tls(cid, root):
    ca, other = root / "trusted", root / "other"
    g4.identity(ca)
    g4.identity(other)
    g4.install_pg_certs(cid, ca, other)
    g4.tls_profile(cid, "good")
    return {"POSQL_PG_CA": str(ca / "ca.pem")}


def run():
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        root = Path(tmp)
        pg.update(lab_tls(cid, root))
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
        ids = exercise(cid, pg | dict(POSQL_G7_EXPLAIN=tmp))
        plans = [summarize(root, f"{pos}{size}", 0 if pos == "empty" else size)
                 for size in (256, 1000) for pos in ("first", "middle", "empty")]
        plans.append(summarize(root, "count", 1))
        print("PASS MAP-07 both table OIDs, ACLs, type, nullability, PK, readiness and ONLY")
        print("PASS LIVE-07 session isolation, statement reuse, eviction and 7 EXPLAINs")
        print("PASS TYPE-07 bool, NULL, byte budget and independent PG int4 overflow")
        print("PASS DATA-08 nullable SortKey ties on both profiles, invalid keys rejected")
        return dict(version=admin(cid, "SHOW server_version"), tls=True, sessions_after=0,
                    reference=dict(F=small, L=large), explain=plans, relation_oids=ids,
                    reuse=True, reprepare=True, isolation=True, int4_overflow=True,
                    rejected=["mapping", "metadata", *CHANGES],
                    guard_queries=["empty J2", "TOP 0", "nonempty J2", "K1", "probe"],
                    sort_key_profiles=["customers-v1", "sales-v2"], rollback=True)


def git(source, *args):
    return sp.check_output(["git", "-C", source, *args], text=True).strip()


def baseline_copy(source, dest):
    """Read only the pinned tree. The temporary copy gains one test module."""
    g4.check(git(source, "rev-parse", "HEAD") == G7 and not git(source, "status", "--porcelain"),
             "expected a clean G7 f31d5a7 checkout")
    return copy_with_test(source, dest, G7, PLAN_MODULE)


def copy_with_test(source, dest, revision, relative_module):
    """Apply exactly one additional test to a read-only archive of G7 or G8."""
    archive = sp.check_output(["git", "-C", source, "archive", "--format=zip", revision,
                               "Cargo.lock", "Cargo.toml", "rust-toolchain.toml", "crates"])
    with zipfile.ZipFile(io.BytesIO(archive)) as base:
        base.extractall(dest)
        module = dest / relative_module
        module.parent.mkdir(exist_ok=True)
        g4.check(not module.exists(), "expected a new test module")
        module.write_bytes((ROOT / relative_module).read_bytes())
        sales = module.parent.with_suffix(".rs")
        addition = f"\nmod {module.stem};\n".encode()
        with sales.open("ab") as stream:
            stream.write(addition)
        for name in base.namelist():
            path = dest / name
            if path.is_file():
                expected = base.read(name) + (addition if path == sales else b"")
                g4.check(path.read_bytes() == expected, "unexpected baseline source change")
    return hashlib.sha256(addition + module.read_bytes()).hexdigest()


def plan_environment(cid, *, customers_only=False):
    image = docker("inspect", "-f", "{{.Image}}", cid)
    digests = json.loads(docker("image", "inspect", "-f", "{{json .RepoDigests}}", image))
    g4.check(any(d.endswith("@" + PG_DIGEST) for d in digests), "unexpected PG image")
    fields = [*PG_SETTINGS, "server_version", "random_page_cost",
              "default_statistics_target", "max_parallel_workers_per_gather"]
    settings = dict(zip(fields, admin(cid, "".join(f"SHOW {key};" for key in fields)).splitlines(),
                        strict=True))
    settings["lc_collate"] = admin(cid,
        "SELECT datcollate FROM pg_database WHERE datname=current_database()")
    g4.check(PG_SETTINGS.items() <= settings.items(), "unexpected PG settings for PLAN-08")
    cgroup = Path("/sys/fs/cgroup")
    limits = {name: (cgroup / name).read_text().strip()
              for name in ("cpu.max", "memory.max") if (cgroup / name).is_file()}
    ids = admin(cid, "SELECT 'public.customers'::regclass::oid;" if customers_only else
                "SELECT 'public.customers'::regclass::oid, 'public.orders'::regclass::oid;")
    cpu = next((line.split(":", 1)[1].strip() for line in Path("/proc/cpuinfo").read_text()
                .splitlines() if line.startswith("model name")), None)
    return dict(version=settings["server_version"], settings=settings, image=image, cpu=cpu,
                digest=PG_DIGEST, machine=platform.machine(), cpu_count=os.cpu_count(),
                cgroup=limits, relation_oids=list(map(int, ids.split("|"))))


def verify_million_pages(plans, side, *, warm=False):
    prefix = "warm-" if warm else ""
    g4.check([p["label"] for p in plans] == [prefix + name for name in MILLION_PAGES],
             "expected four distinct pages in order")
    for page in plans:
        label = page["label"].removeprefix(prefix)
        size, after = MILLION_PAGES[label]
        check_page(page, size)
        g4.check(page["sql_sha256"] == SQL_SHA256[side][after], "wrong SQL digest for " + label)
        g4.check(page["page_sha256"] == MILLION_SHA256[label], "wrong result digest for " + label)
        custom, new_custom = page["custom_plans"]
        generic, new_generic = page["generic_plans"]
        previous = (1 if size == 256 else 3) + (10 if warm else 0)
        g4.check(all(type(n) is int and n >= 0 for n in (custom, generic, new_custom, new_generic))
                 and custom + generic == previous
                 and (new_custom - custom, new_generic - generic) in ((1, 0), (0, 1)),
                 "expected statement reuse and one EXPLAIN execution")


def verify_million(before, after, revision):
    """Replay PLAN-08 from saved reports. Warm diagnostics cannot stand in for M."""
    for field in ("settings", "image", "cgroup", "relation_oids", "driver_sha256", "test_patch_sha256"):
        g4.check(before[field] == after[field], "mismatched M " + field)
    for side, report, sha in (("before", before, G7), ("after", after, revision)):
        g4.check(report["revision"] == sha and report["dirty"] is False
                 and report["customers"] == 500_000 and report["orders"] == 1_000_000
                 and report["digest"] == PG_DIGEST and PG_SETTINGS.items() <= report["settings"].items(),
                 "unexpected M checkout, environment or fixture")
        verify_million_pages(report["explain"], side)
        no_sort = not any(p["sort_nodes"] for p in report["explain"])
        g4.check(report["no_sort"] is no_sort and (side == "before" or no_sort)
                 and all(report[k] is True for k in ("passed", "tls", "reuse", "rows_verified"))
                 and report["locks_after"] == report["sessions_after"] == 0,
                 "M plan, data or cleanup failed")
    return True


def million_pages(folder, output, side, *, warm=False):
    """Check actual statement executions, not just the number of EXPLAIN files."""
    tag = "G81WARM " if warm else "G8PLAN "
    records = [line.split(tag, 1)[1].split() for line in output.splitlines() if tag in line]
    g4.check([r[0] for r in records] == list(MILLION_PAGES),
             "expected four distinct pages in order")
    plans = []
    for label, sql_digest, page_digest, *counters in records:
        size, _ = MILLION_PAGES[label]
        custom, generic, new_custom, new_generic = map(int, counters)
        page = summarize(folder, "warm-" + label if warm else label, size)
        page.update(sql_sha256=sql_digest, page_sha256=page_digest,
                    custom_plans=[custom, new_custom], generic_plans=[generic, new_generic])
        plans.append(page)
    verify_million_pages(plans, side, warm=warm)
    no_sort = not any(p["sort_nodes"] for p in plans)
    if warm:
        return dict(scored=False, warmups_per_shape=10, explain=plans, no_sort=no_sort)
    return dict(explain=plans, no_sort=no_sort, passed=side == "before" or no_sort)


def run_million(baseline, out, baseline_target=None):
    """Capture G7 and G8 on the same PG statistics, outside the timed schedule."""
    out.mkdir(parents=True, exist_ok=True)
    files = {side: out / f"million-{side}.json" for side in ("before", "after")}
    files["warm"] = out / "warm.json"
    g4.check(not any(p.exists() for p in files.values()), "pick a fresh output directory")
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        root = Path(tmp)
        control = root / "g7"
        addition = baseline_copy(baseline, control)
        target = (baseline_target or root / "target").resolve()
        g4.check(target != Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")).resolve()
                 and not target.is_relative_to(baseline.resolve()), "use a separate G7 build directory")
        pg.update(lab_tls(cid, root))
        million_fixture(cid)
        million_reference(cid)
        metadata = plan_environment(cid)
        for side, source in (("before", control), ("after", ROOT)):
            folder = root / side
            folder.mkdir()
            env = pg | dict(POSQL_G7_EXPLAIN=str(folder))
            if side == "before":
                env.update(CARGO_TARGET_DIR=str(target), CARGO_PROFILE_DEV_DEBUG="0",
                           CARGO_INCREMENTAL="0")
            else:
                env["POSQL_G81_WARM"] = "1"
            report = dict(**metadata, revision=G7 if side == "before" else git(ROOT, "rev-parse", "HEAD"),
                          dirty=side == "after" and bool(git(ROOT, "status", "--porcelain")),
                          test_patch_sha256=addition, customers=500_000, orders=1_000_000,
                          driver_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                          passed=False)
            try:
                cmd = sales_command(source, "plans::postgres_sales_million")
                with running(cmd, env) as process:
                    output, _ = process.communicate(timeout=300)
                    g4.check(process.returncode == 0 and "1 passed" in output,
                             "million-order PG test failed or skipped")
                g4.connections(cid, 0, seconds=5)
                g4.check(plan_environment(cid) == metadata, "PG environment changed")
                locks = admin(cid, """
                    SELECT count(*) FROM pg_locks
                    WHERE relation IN ('public.customers'::regclass,'public.orders'::regclass)
                      AND mode = 'AccessShareLock';
                """)
                g4.check(locks == "0", "reader kept relation locks")
                report.update(million_pages(folder, output, side), tls=True,
                              sessions_after=0, locks_after=0, rows_verified=True, reuse=True)
                if side == "after":
                    diagnostic = million_pages(folder, output, side, warm=True)
                    diagnostic.update(revision=report["revision"], dirty=report["dirty"],
                                      plan_cache_mode=metadata["settings"]["plan_cache_mode"])
                    save(files["warm"], diagnostic)
            finally:
                save(files[side], report)
            print("PLAN-08", side, "Sort nodes", [p["sort_nodes"] for p in report["explain"]])
            g4.check(report["passed"], "Sort or Incremental Sort in a G8 million-order page")
    print("PASS DATA-08 and PLAN-08 on M, both compilers, 2512 rows each, 4 G8 pages without Sort")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--million", action="store_true", help="compare G7/G8 on PG 17.12")
    parser.add_argument("--baseline", type=Path, help="clean G7 checkout at f31d5a7")
    parser.add_argument("--baseline-target", type=Path, help="separate reusable G7 Cargo target")
    args = parser.parse_args()
    if args.million:
        if not args.out or not args.baseline:
            parser.error("--million requires --baseline and --out")
        run_million(args.baseline, args.out, args.baseline_target)
    else:
        if args.baseline or args.baseline_target:
            parser.error("baseline options require --million")
        result = json.dumps(run(), indent=2) + "\n"
        if args.out:
            args.out.write_text(result)
        else:
            print(result)
