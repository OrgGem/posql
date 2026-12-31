"""G9.8 plan: fixture graphs, independent PG rows and optional EF over G9.7 TLS."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import select
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ORM = HERE.parents[1] / "tests/clients/orm"
sys.path.insert(0, str(ORM))
import fixture94
import fixture95
import g92
from g91 import g4, g7_lab, require
from smoke import admin, lab_env, postgres

GATEWAY = "f0eeddce5ad76d11e18d1ca7bd681eb51a72923f6c7a4f097e0c59a93d787665"
CATALOG = fixture95.CATALOG.with_name("lab-v7.toml")
EF_CLIENT = "bin/Release/net10.0/PoSQL.Orm.dll"


def inventory():
    subprocess.run(["sha256sum", "--check", "--quiet", "inputs.sha256"], cwd=HERE, check=True)
    cases = json.loads((HERE / "cases.json").read_text())["cases"]
    verify_graphs(cases)
    return cases


def flatten(case):
    # Logical columns in EF projection order. No sorting, grouping or deduplication.
    code = case["id"][:3]
    for row in case["rows"]:
        if code == "R55":
            yield [*row[:3], *row[3]]
        elif code == "R60":
            customer, region, entity = row[3]
            yield [*row[:3], customer, region, *(entity if entity is not None else [None, None])]
        elif code in ("R61", "R62"):
            yield row
        else:
            customer, region, orders = row
            for order in orders or [[None, None, None]]:
                yield [customer, region, *order]


def expected_graph(case, customers, regions, orders):
    # Build relationships from source keys, independently of the flat SQL oracle.
    code = case["id"][:3]
    n, *extra = case["args"]
    if code in ("R55", "R60"):
        for order in orders:
            if order[0] > n:
                continue
            key = order[1]
            region = customers[key]
            customer = [key, region]
            if code == "R60":
                customer.append(None if region is None else [region, regions[region]])
            yield [*order, customer]
        return

    keys = sorted(customers)
    if code == "R57":
        keys = keys[:n]
    elif code == "R58":
        keys = keys[n:n + extra[0]]
    else:
        keys = [key for key in keys if key <= n]
    for key in keys:
        children = [order for order in orders if order[1] == key
                    and (code != "R59" or order[0] >= extra[0])]
        if code == "R61":
            yield [key, len(children)]
        elif code == "R62":
            yield [key, children[0][0] if children else None]
        else:
            yield [key, customers[key], children[::-1]]


def verify_graphs(cases):
    ids = [f"R{code}.{v:02}" for code in range(55, 63) for v in range(1, 5)]
    require([c["id"] for c in cases] == ids, "invalid case list")
    fixture = g92.inventory()["fixture"]
    customers = {key: region for key, _, region in fixture["Customers"]["rows"]}
    regions = {key: active for key, _, active in fixture["Regions"]["rows"]}
    orders = sorted(fixture94.inventory()["fixture"]["Orders"]["rows"])

    def matches(case):
        expected = list(expected_graph(case, customers, regions, orders))
        # Python equality treats false as 0 and true as 1.
        return json.dumps(case["rows"]) == json.dumps(expected)

    for case in cases:
        require(matches(case), f"wrong object graph {case['id']}")
    roots = sum(len(case["rows"]) for case in cases)
    require(roots == 91, "unexpected root count")

    # Both corruptions preserve the flat rows. Test each independently of totals.
    by_id = {case["id"]: case for case in cases}
    parent, region, children = by_id["R56.02"]["rows"][0]
    split = [[parent, region, [child]] for child in children]
    order, owner, previous, customer = by_id["R60.02"]["rows"][0]
    phantom = [[order, owner, previous, [*customer[:2], [None, None]]]]
    for key, rows in (("R56.02", split), ("R60.02", phantom)):
        original = by_id[key]
        mutated = original | {"rows": rows}
        require(list(flatten(original)) == list(flatten(mutated)), f"changed flat rows {key}")
        require(not matches(mutated), f"accepted corrupt graph {key}")
    print("Verified", len(cases), "graphs,", roots, "roots, rejected split parent and phantom region")


# Rank roots instead of limiting a JOIN. Count matching PKs and take MIN for the
# ascending first ID. These are references for this data, never compiler rules.
REFERENCE = {
    "R55": """SELECT json_build_array(o.order_id,o.customer_id,o.previous_order_id,
                        c.customer_id,c.region_id)
               FROM orders o JOIN customers c USING(customer_id)
               WHERE o.order_id <= $1 ORDER BY o.order_id""",
    "R60": """SELECT json_build_array(o.order_id,o.customer_id,o.previous_order_id,
                        c.customer_id,c.region_id,r.region_id,r.is_active)
               FROM orders o JOIN customers c USING(customer_id) LEFT JOIN regions r USING(region_id)
               WHERE o.order_id <= $1 ORDER BY o.order_id""",
}
for code, condition in [("R56", "c.customer_id <= $1"), ("R57", "c.seq <= $1"),
                        ("R58", "c.seq > $1 AND c.seq <= $1::bigint + $2"),
                        ("R59", "c.customer_id <= $1")]:
    child = "AND o.order_id >= $2" if code == "R59" else ""
    REFERENCE[code] = f"""
        WITH ranked AS (
            SELECT customer_id,region_id,row_number() OVER (ORDER BY customer_id) AS seq
            FROM customers
        )
        SELECT json_build_array(c.customer_id,c.region_id,o.order_id,o.customer_id,o.previous_order_id)
        FROM ranked c LEFT JOIN orders o ON c.customer_id=o.customer_id {child}
        WHERE {condition} ORDER BY c.customer_id,o.order_id DESC NULLS LAST"""
for code, agg in [("R61", "count(o.order_id)::int4"), ("R62", "min(o.order_id)")]:
    REFERENCE[code] = f"""
        SELECT json_build_array(c.customer_id,{agg})
        FROM customers c LEFT JOIN orders o USING(customer_id)
        WHERE c.customer_id <= $1 GROUP BY c.customer_id ORDER BY c.customer_id"""


def reference(cid, cases):
    total = 0
    for code in sorted(REFERENCE):
        group = [case for case in cases if case["id"].startswith(code + ".")]
        count = 2 if code in ("R58", "R59") else 1
        types = ",".join(["int4"] * count)
        queries = ["BEGIN READ ONLY", "SET LOCAL ROLE posql_reader",
                   "SET LOCAL search_path=pg_catalog,public",
                   f"PREPARE ref({types}) AS {REFERENCE[code]}"]
        for case in group:
            args = case["args"]
            require(len(args) == count and all(type(v) is int for v in args), "fixture binds")
            queries.extend([f"EXECUTE ref({','.join(map(str, args))})", "SELECT '#'"])
        lines = iter(admin(cid, ";\n".join(queries + ["ROLLBACK"]) + ";").splitlines())
        sizes = []
        for case in group:
            rows = []
            while (line := next(lines)) != "#":
                rows.append(json.loads(line))
            require(json.dumps(rows) == json.dumps(list(flatten(case))), case["id"])
            sizes.append(len(rows))
        require(next(lines, None) is None, "extra result")
        print(code, "roots", [len(c["rows"]) for c in group], "rows", sizes)
        total += sum(sizes)
    print("PG verified", len(cases), "cases,", sum(len(c["rows"]) for c in cases),
          "roots,", total, "rows,", sum(not c["rows"] for c in cases), "empty")


def native_references(cid):
    # Fixed queries only. Never execute T-SQL from the corpus in the PG reference.
    controls = [
        """SELECT json_build_array(a.order_id,d.line_no,d.quantity)
           FROM orders a LEFT JOIN order_lines d USING(order_id)
           WHERE a.order_id IN (103,104) ORDER BY a.order_id,d.line_no""",
        """SELECT json_build_array(a.order_id,count(b.shipment_id),
                    (array_agg(b.delivered_day ORDER BY b.shipment_id DESC))[1])
           FROM orders a LEFT JOIN shipments b USING(order_id)
           GROUP BY a.order_id ORDER BY a.order_id""",
        """SELECT json_build_array(a.order_id,a.previous_order_id,
                    (SELECT previous_order_id FROM orders b WHERE b.order_id=a.previous_order_id))
           FROM orders a ORDER BY a.order_id""",
        """SELECT json_build_array(a.order_id,b.shipment_id,b.delivered_day)
           FROM orders a LEFT JOIN shipments b ON a.order_id=b.order_id AND b.delivered_day>=9
           WHERE a.order_id BETWEEN 102 AND 104 ORDER BY a.order_id,b.shipment_id DESC""",
        """SELECT json_build_array(a.order_id,(array_agg(d.quantity ORDER BY d.line_no))[1])
           FROM orders a LEFT JOIN order_lines d USING(order_id)
           GROUP BY a.order_id ORDER BY a.order_id""",
        """SELECT json_build_array(c.customer_id,c.customer_name,c.region_id,r.is_active)
           FROM customers c LEFT JOIN regions r USING(region_id)
           WHERE c.customer_id <= 4 ORDER BY c.customer_id"""
    ]
    corpus = json.loads((HERE / "tsql.json").read_text())
    for i, (item, sql) in enumerate(zip(corpus, controls, strict=True), 1):
        require(item["id"] == f"T98.{i:02}", "T-SQL control order")
        data = admin(cid, "BEGIN READ ONLY; SET LOCAL ROLE posql_reader; "
                     "SET LOCAL search_path=pg_catalog,public; " + sql + "; ROLLBACK;")
        rows = [json.loads(line) for line in data.splitlines()]
        require(json.dumps(rows) == json.dumps(item["rows"]), item["id"])
    print("PG verified", len(corpus), "T-SQL references,", sum(len(c["rows"]) for c in corpus), "rows")


def build_client(folder):
    for name in ("PoSQL.Orm.csproj", "packages.lock.json"):
        shutil.copyfile(ORM / "efcore" / name, folder / name)
    for name in ("cases.json", "commands.jsonl"):
        shutil.copyfile(HERE / name, folder / name)
    shutil.copyfile(HERE / "linq.cs", folder / "Program.cs")
    (folder / "offline").mkdir()
    for cmd in (["dotnet", "restore", "--locked-mode", "--source", "offline", "-p:NuGetAudit=false"],
                ["dotnet", "build", "-c", "Release", "--no-restore"]):
        subprocess.run(cmd, cwd=folder, env=lab_env(), check=True, timeout=120)
    commands = subprocess.check_output(["dotnet", EF_CLIENT], cwd=folder, env=lab_env(), timeout=120)
    require(commands == (HERE / "commands.jsonl").read_bytes(), "offline EF command drift")
    (folder / "actual.jsonl").write_bytes(commands)


def probe(folder, binary, cid, pg, cases, client_dir):
    require(sha256(binary.read_bytes()).hexdigest() == GATEWAY, "expected G9.7 release 226528c")
    if client_dir is None:
        client_dir = folder
        build_client(client_dir)
    else:
        for name in ("cases.json", "commands.jsonl"):
            require((client_dir / name).read_bytes() == (HERE / name).read_bytes(), f"stale {name}")
    records = [json.loads(s) for s in (HERE / "compiler-v7.jsonl").read_text().splitlines()]
    pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
    pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(CATALOG))
    with g4.gateway(cert, pg, tds, login, binary=binary) as service:
        service.get("/ready")
        start = service.metric("queries_started_total")
        accepted = []
        with subprocess.Popen(["dotnet", EF_CLIENT, "--lab"],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                              cwd=client_dir, text=True, env=lab_env() | service.client) as client:
            try:
                for case, record in zip(cases, records, strict=True):
                    key = case["id"]
                    require(record["id"] == key, "case order")
                    require(select.select([client.stdout], [], [], 30)[0], f"timeout {key}")
                    line = client.stdout.readline()
                    require(line, f"EF failed {key}")
                    item = json.loads(line)
                    if record["v7"]["compiled"]:
                        expected = {"id": key, "result": case["rows"]}
                        accepted.append(key)
                    else:
                        expected = {"id": key, "error": 50001}
                    require(json.dumps(item, sort_keys=True) == json.dumps(expected, sort_keys=True),
                            f"unexpected EF outcome {key}")
                    require(service.metric("queries_started_total") == start + len(accepted),
                            f"unexpected executor count {key}")
                    print(key, file=client.stdin, flush=True)
                client.stdin.close()
                require(client.wait(timeout=15) == 0 and not client.stdout.read(), "extra EF calls")
            finally:
                if client.poll() is None:
                    client.kill()
        g4.connections(cid, 0, seconds=5)
        service.get("/ready")
        require(service.metric("queries_started_total") == start + len(accepted), "final PG count")
        print("G9.7 EF/TLS", len(accepted), "correct,", len(cases) - len(accepted), "rejected 50001")
        print("Accepted", accepted)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, help="Optional G9.7 release from 226528c")
    parser.add_argument("--origins", type=Path, help="Rust probe built by preflight.sh")
    parser.add_argument("--build-client", type=Path, help="Build and check EF offline, then exit")
    parser.add_argument("--client-dir", type=Path, help="Reuse the client built by preflight.sh")
    args = parser.parse_args()
    cases = inventory()
    if args.build_client:
        if args.origins or args.binary or args.client_dir:
            parser.error("--build-client is offline only")
        build_client(args.build_client)
        sys.exit(0)
    with postgres() as (cid, pg):
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PostgreSQL 17.12")
        fixture95.install(cid)
        reference(cid, cases)
        native_references(cid)
        if args.origins:
            subprocess.run([args.origins.resolve()], check=True, env=lab_env() | pg, timeout=25)
        if args.binary:
            with tempfile.TemporaryDirectory() as path:
                probe(Path(path), args.binary.resolve(), cid, pg, cases, args.client_dir)
