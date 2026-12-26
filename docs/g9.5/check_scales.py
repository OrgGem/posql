#!/usr/bin/env python3
"""Validate the BENCH-95 proposal. One isolated PG read per case and scale, no load."""
from hashlib import sha256
import json
from pathlib import Path
import tomllib

from recheck import CTES, READS, admin, lab, require

HERE = Path(__file__).resolve().parent
FIXTURES = HERE.parents[1] / "tests/performance/fixtures"
TABLES = "customers regions products orders order_lines payments shipments".split()
SCHEDULE = {
    "control": [27, 0, 0, 0, 0, 0, 27],
    "quick": [9, 12, 15, 17, 20, 20, 20],
    "regression": [54, 80, 106, 132, 158, 158, 158],
    "full": [0, 0, 0, 0, 0, 0, 476],
}


def check_schedule():
    raw = (HERE / "bench.toml").read_bytes()
    require(sha256(raw).hexdigest() == "2497923bd26454a4ff7c05214e69d0eee7f88cd88dc4cb46478fc97f0ffd3069",
            "changed BENCH-95 schedule")
    bench = tomllib.loads(raw.decode())
    manifest = HERE.parent / "evidence/g9/4183949/g9.4/bench/full6/manifest.json"
    inputs = json.loads(manifest.read_text())["inputs"]
    require(bench["reference_gateway"] == inputs["revisions"]["B"] and
            bench["reference_sha256"] == inputs["hashes"]["B"], "wrong G9.4 baseline")
    for name, profile in bench["profiles"].items():
        runs = [0] * 7
        for stage in profile["stages"]:
            # The first verified binary for each stage is its own baseline.
            cells = [(client, sessions, case["format"], case["stage"])
                     for client, codes in profile["cases_by_client"].items()
                     for sessions in profile["sessions"]
                     for code in codes if (case := bench["cases"][code])["stage"] <= stage]
            runs[stage] = len(cells)
            if profile["paired"]:
                runs[stage] += 2 * len(bench["comparison_order"]) * len(cells)
                runs[stage] += 2 * bench["calibration_pairs"] * len(set(cells))
        require(runs == SCHEDULE[name], f"{name} S0-S6 counts {runs}")
        print(name, "S0-S6", runs)
    return bench


def seed(cid, n):
    # Only the disposable container created by lab() is used. Pin the SQL
    # fragment so that a documentation edit cannot change the lab commands.
    data = (HERE / "performance.md").read_text().split("```sql\n")[1].split("```")[0]
    require(sha256(data.encode()).hexdigest() == "09ad6ebb53746b8980aae5f15b8f7acd8d071d166f5bc3257b82062584ffcf55",
            "changed proposed SQL")
    old = (FIXTURES / "scale94.sql").read_text()
    customers_orders = old[:old.index("INSERT INTO public.order_lines")]
    payments = old[old.index("INSERT INTO public.payments"):old.index("ANALYZE public.")]
    sql = """
        TRUNCATE orders, order_lines, payments, shipments;
        DROP INDEX IF EXISTS shipments_order_id;
        DELETE FROM customers WHERE customer_id > 9;
    """ + customers_orders + payments + data + "ANALYZE " + ",".join(TABLES)
    admin(cid, sql.replace(":orders", str(n)))
    counts = admin(cid, "SELECT " + ",".join(f"(SELECT count(*) FROM {t})" for t in TABLES))
    require(list(map(int, counts.split("|"))) == [109, 2, 6, n, 2*n-200, 2*n, n], f"fixture {counts}")


def invoice():
    region = [None, 10, 20, 10, 10, 20, None, 10]
    for i in range(1, 251):
        for k in (1, 2):
            for p in ((2*i-1, 2*i) if i % 5 else (None,)):
                cents = p % 101 if p and p % 11 else None
                amount = None if cents is None else f"{cents // 100}.{cents % 100:02}"
                yield [i, k, (i+k-2) % 6 + 1, region[(i-1) % 8], p, amount]


def expected():
    # Independent, ordered answers for the fixed thresholds in bench.toml.
    old = json.loads((HERE.parent / "g9.3/cases.json").read_text())
    customers = [[i] for i in range(1, 110) if i != 9]
    orders = range(1, 1001)
    latest = [[i, i + (i % 4 == 1) if i % 2 and i % 5 else None] for i in orders]
    return {
        "R12": next(row["rows"] for row in old["cases"] if row["id"] == "R12.04"),
        "R16": [[c, i] for c in range(1, 9) for i in range(c, 501, 8)] + [[9, None]],
        "R17": list(invoice()),
        "R27": customers,
        "R28": [[i] for i in range(901, 1001)],
        "R29": [[i] for i in range(1, 7)],
        "R30": customers,
        "R31": [[i, 2 if i <= 900 else 0] for i in orders],
        "R32": [[i] for i in range(301, 801)],
        "T1": [row for row in latest if row[0] % 5],
        "T2": [[i, 2 if i % 4 == 1 else 1] for i, day in latest if day is not None],
        "R33": [[i] for i, day in latest if day is not None],
        "R34": latest,
    }


def check():
    bench = check_schedule()
    cases = {name.removesuffix("v5"): case for name, case in bench["cases"].items() if case["format"] == 5}
    queries = {code: (FIXTURES / f"{code.lower()}.sql").read_text() for code in ("R12", "R16", "R17")}
    queries.update({code: sql for code, (_, _, sql) in READS.items()})
    queries.update({code: sql for code, (sql, _) in CTES.items()})
    answers = expected()
    require(queries.keys() == answers.keys() == cases.keys(), "incomplete format 5 inventory")
    with lab() as cid:
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PG 17.12")
        for scale in ("S", "M", "L"):
            seed(cid, bench["orders"][scale])
            for code, case in cases.items():
                types, args = ("smallint,int", "-32768,6") if code == "R12" else ("int", str(case["n"]))
                result = admin(cid, f"""
                    BEGIN READ ONLY;
                    SET LOCAL ROLE posql_reader;
                    SET LOCAL search_path=pg_catalog,public;
                    SET LOCAL statement_timeout='5s';
                    PREPARE q({types}) AS {queries[code]};
                    EXECUTE q({args});
                    ROLLBACK;
                """)
                rows = [line.split("|") for line in result.splitlines()]
                target = [["" if v is None else str(v) for v in row] for row in answers[code]]
                require(len(rows) == case["rows"] and rows == target, f"{scale} {code} reference mismatch")
                print(scale, code, len(rows))
    print("PASS 39 PostgreSQL references, no load")


if __name__ == "__main__":
    check()
