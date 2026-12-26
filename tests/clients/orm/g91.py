#!/usr/bin/env python3
"""Execute G9.1 read acceptance on a disposable PostgreSQL and loopback Rust gateway."""
import argparse
import json
from pathlib import Path
import re
import select
import subprocess as sp
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1]))

import g4
import g7_lab
from g5_load import RELEASE, ROOT, hashes, require, save
from smoke import admin, lab_env, postgres

CASES = HERE / "cases.json"
CATALOG = ROOT / "crates/posql-catalog/src/lab.toml"
GATEWAY = RELEASE / "posql-server"
CLIENT = HERE / "efcore/bin/Release/net10.0/PoSQL.Orm.dll"
TEDIOUS = HERE / "tedious/g91.mjs"
FILES = dict(gateway=GATEWAY, catalog=CATALOG, cases=CASES, client=CLIENT, tedious=TEDIOUS,
             node_lock=TEDIOUS.with_name("package-lock.json"),
             dotnet_lock=HERE / "efcore/packages.lock.json", harness=Path(__file__))
EXPECTED = {"R01": [[2], [1], [99]], "R02": [[0], [1], [3]],
            "R03": [[0, 2], [1, 2], [2, 2], [3, 2]]}


def dotnet(mode):
    return ["dotnet", CLIENT, "g91", mode, CASES]


def declare_schema(cid):
    # Keep sort_key present but deliberately omit it from the logical catalog.
    admin(cid, """
        CREATE TABLE public.regions(
            region_id integer PRIMARY KEY, region_code varchar(50) NOT NULL, is_active boolean NOT NULL);
        INSERT INTO public.regions VALUES (10,'North',true), (20,'South',false);
        GRANT SELECT ON public.regions TO posql_reader;
        ALTER TABLE public.customers ADD COLUMN region_id integer REFERENCES public.regions;
        UPDATE public.customers SET region_id = 10 WHERE customer_id = 2;
        UPDATE public.customers SET region_id = 20 WHERE customer_id = 3;
    """)


def query_cases(cid, service, client):
    cases = json.loads(CASES.read_text())
    require(len(cases) == sum(map(len, EXPECTED.values())), "unrecognized test inventory")
    for code, expected in EXPECTED.items():
        require(expected == [item["args"] for item in cases if item["code"] == code],
                "incomplete matrix")
    if client == "tedious":
        command = ["node", TEDIOUS]
        cases.append(dict(code="Regions", args=[], rows=[[10], [20]]))
    else:
        command = dotnet(client)
    start = service.log.stat().st_size
    raw = sp.check_output(command, env=lab_env() | service.client, text=True, timeout=60)
    rows = [json.loads(line) for line in raw.splitlines()]
    require(len(rows) == len(cases), "missing client evidence")
    for row, expected in zip(rows, cases):
        require(row["code"] == expected["code"] and row["args"] == expected["args"]
                and row["verifiedRows"] == len(expected["rows"]) and row["metadata"] is True,
                "missing metadata, wrong arguments or row count")
        if client != "tedious":
            # EF 10 reuses one parameter when Skip and Take have the same
            # value. This changes the SQL shape and must miss the one-slot cache.
            binds = len(row["args"])
            if client == "linq" and row["code"] == "R03" and row["args"] == [2, 2]:
                require("OFFSET @p ROWS FETCH NEXT @p ROWS ONLY" in row["command"]["sql"],
                        "expected a repeated parameter for equal offsets and limits")
                binds = 1
            require(row["command"]["types"] == ["Int32"] * binds, "unexpected binds")
    g4.connections(cid, 0, seconds=5)
    # Each client uses one connection. First request of each shape prepares,
    # all successive variants reuse the statement with new bind values.
    def hits():
        text = service.log.read_bytes()[start:].decode()
        return [int(x) for x in re.findall(r"profile=pg [^\n]* select_hit=([01])", text)]

    g4.eventually(lambda: len(hits()) >= len(cases), "incomplete query diagnostics")
    shapes = [(row["code"], len(row.get("command", {}).get("types", row["args"]))) for row in rows]
    expected_hits = [int(i > 0 and shapes[i] == shapes[i - 1]) for i in range(len(shapes))]
    require(hits() == expected_hits, f"unexpected statement reuse for {client}: {hits()}")
    print(f"PASS {client} R01 R02 R03, {len(rows)} reads, {sum(expected_hits)} statement hits")
    return dict(reads=rows, select_hits=expected_hits)


def reject_startup(pg, tds, login):
    settings = pg | tds | login | dict(POSQL_MODE="staging", POSQL_PORT="0", POSQL_BIND=g4.HOST)
    failed = sp.run([GATEWAY], env=lab_env() | settings, text=True, capture_output=True, timeout=16)
    require(failed.returncode != 0 and "Catalog verification failed" in failed.stderr
            and not failed.stdout, "unverified catalog published at startup")


def remap(cid, pg, cert, tds, login, path):
    # Reopen on a different physical schema and column name without rebuilding.
    admin(cid, """
        CREATE SCHEMA "Lab.Office";
        GRANT USAGE ON SCHEMA "Lab.Office" TO posql_reader;
        ALTER TABLE public.regions SET SCHEMA "Lab.Office";
        ALTER TABLE "Lab.Office".regions RENAME TO "Service Areas";
        ALTER TABLE "Lab.Office"."Service Areas" RENAME COLUMN region_code TO "Area Code";
    """)
    reject_startup(pg, tds, login)
    path.write_text(CATALOG.read_text()
                    .replace('["public", "regions"]', '["Lab.Office", "Service Areas"]')
                    .replace('"region_code"', '"Area Code"'))
    with g4.gateway(cert, pg | dict(POSQL_CATALOG_FILE=str(path)), tds, login,
                    binary=GATEWAY) as service:
        service.get("/ready")
        reads = query_cases(cid, service, "tedious")
    return dict(stale_config_refused=True, sha256=hashes({"remapped": path}),
                checked_reads=len(reads["reads"]))


def live_checks(cid, service):
    def read(client, expected):
        client.stdin.write("read\n")
        client.stdin.flush()
        require(select.select([client.stdout], [], [], 15)[0], "missing application response")
        require(client.stdout.readline().strip() == expected, f"expected {expected} on warm connection")

    changes = [
        ("hidden_write", "GRANT UPDATE(sort_key) ON public.customers TO posql_reader",
         "REVOKE UPDATE(sort_key) ON public.customers FROM posql_reader"),
        ("missing_key", "ALTER TABLE public.customers DROP CONSTRAINT customers_pkey",
         "ALTER TABLE public.customers ADD PRIMARY KEY(customer_id)"),
        ("type", "ALTER TABLE public.customers ALTER COLUMN customer_name TYPE varchar(49)",
         "ALTER TABLE public.customers ALTER COLUMN customer_name TYPE varchar(50)"),
        ("select", "REVOKE SELECT ON public.customers FROM posql_reader",
         "GRANT SELECT ON public.customers TO posql_reader"),
    ]
    for label, invalidate, restore in changes:
        with sp.Popen(dotnet("change"), env=lab_env() | service.client, text=True,
                      stdin=sp.PIPE, stdout=sp.PIPE) as client:
            try:
                read(client, "original")
                admin(cid, invalidate)
                try:
                    service.get("/ready", 503)
                    read(client, "unavailable")
                finally:
                    admin(cid, restore)
                client.communicate("stop\n", timeout=10)
                require(client.returncode == 0, "client failed during catalog change")
            finally:
                if client.poll() is None:
                    client.kill()
        service.get("/ready")
        g4.connections(cid, 0, seconds=5)
        print("PASS warm schema check", label)
    with sp.Popen(dotnet("change"), env=lab_env() | service.client, text=True,
                  stdin=sp.PIPE, stdout=sp.PIPE) as client:
        try:
            read(client, "original")
            read(client, "original")
            admin(cid, """
                ALTER TABLE public.customers RENAME TO old_customers;
                CREATE TABLE public.customers (LIKE public.old_customers INCLUDING ALL);
                INSERT INTO public.customers(customer_id,customer_name) VALUES (2,'Replacement');
                GRANT SELECT ON public.customers TO posql_reader;
            """)
            read(client, "replaced")
            client.communicate("stop\n", timeout=10)
            require(client.returncode == 0, "client failed after OID change")
        finally:
            if client.poll() is None:
                client.kill()
    g4.connections(cid, 0, seconds=5)
    service.get("/ready")
    print("PASS replacement OID on warm connection")
    return dict(rejected=[c[0] for c in changes], replacement_oid=True, sessions_after=0)


def run(out):
    require(not out.exists(), "choose a fresh report path")
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  dirty=bool(sp.check_output(["git", "status", "--porcelain"], cwd=ROOT)),
                  sha256=hashes(FILES), profile="catalog-v1", scored_performance=False,
                  dotnet=sp.check_output(["dotnet", "--version"], text=True).strip(),
                  node=sp.check_output(["node", "--version"], text=True).strip())
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        report["postgres"] = admin(cid, "SHOW server_version")
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(CATALOG), POSQL_PROFILE="1")
        declare_schema(cid)
        admin(cid, "ALTER TABLE public.regions RENAME TO hidden_regions")
        reject_startup(pg, tds, login)
        admin(cid, "ALTER TABLE public.hidden_regions RENAME TO regions")
        alternate = Path(tmp) / "alternate.toml"
        alternate.write_text(CATALOG.read_text().replace('"posql_reader"', '"wrong_role"'))
        reject_startup(pg | dict(POSQL_CATALOG_FILE=str(alternate)), tds, login)
        report["startup_denied"] = ["missing_table", "wrong_role"]
        report["remap"] = remap(cid, pg, cert, tds, login, alternate)
        admin(cid, """
            ALTER TABLE "Lab.Office"."Service Areas" RENAME COLUMN "Area Code" TO region_code;
            ALTER TABLE "Lab.Office"."Service Areas" RENAME TO regions;
            ALTER TABLE "Lab.Office".regions SET SCHEMA public;
        """)
        with g4.gateway(cert, pg, tds, login, binary=GATEWAY) as service:
            service.get("/ready")
            report["clients"] = {client: query_cases(cid, service, client)
                                 for client in ("linq", "dapper", "tedious")}
            for counter, expected in (("queries_started", 31), ("queries_failed", 0),
                                      ("queries_rejected", 0), ("session_commands", 1)):
                require(service.metric(counter + "_total") == expected, "unexpected " + counter)
            report["guard"] = json.loads(sp.check_output(dotnet("guard"), text=True, timeout=45,
                                                        env=lab_env() | service.client))
            require(report["guard"] == dict(rejected=10, recovered=True)
                    and service.metric("queries_rejected_total") == 10
                    and service.metric("queries_started_total") == 32, "rejection accounting")
            g4.connections(cid, 0, seconds=5)
            report["live"] = live_checks(cid, service)
    require(hashes(FILES) == report["sha256"], "lab inputs changed during execution")
    report.update(passed=True, combinations=9, variants=30)
    save(out, report)
    print("PASS G9.1 9/9 combinations, 30/30 variants and separate checks")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args().out)
