#!/usr/bin/env python3
"""Check the BENCH-96 reference rows once per scale. No TDS or timing."""
from hashlib import sha256
import tomllib

from recheck import HERE, READS, admin, fixture95, postgres, require

SCALES = {"S": 1_000, "M": 10_000, "L": 100_000}
TABLES = "customers regions products orders order_lines payments shipments".split()
SCALE_SQL = fixture95.FIXTURES / "scale95.sql"
SCALE_HASH = "7ae1d78b1bfc3acf0a609803821f37675d9d8159a2c3467beefad1de684230ce"
OFFSET_LINES = """
    SELECT o.order_id, l.line_no, l.quantity
    FROM orders o JOIN order_lines l USING (order_id)
    ORDER BY o.order_id, l.line_no LIMIT $2 OFFSET $1"""


def arguments(n):
    anchor = 4 * n // 5
    # Orders 901 to 1000 have no lines. The anchor is either before or after this gap.
    skip = 2 * (anchor - (0 if n == 1000 else 100))
    return {
        "R16v5": [9], "R16v6": [9], "R35": [1000, 100], "R36": [9, 0, 100],
        "R37": [0, 100], "R38": [500, 100], "R39": [1, 0, 8], "R40": [0, 100],
        "R41": [1000, 0, 100], "R42": [anchor, 2, 100], "O42": [skip, 100],
    }


def expected(n):
    # Closed-form answers from the fixture, independent of PG query text.
    by_customer = [[c, i] for c in range(1, 9) for i in range(c, 501, 8)] + [[9, None]]
    payments = [[i, line, p] for i in range(1, 201) for line in (1, 2)
                for p in ((2*i-1, 2*i) if i % 5 else (None,))]
    anchor = 4 * n // 5
    page = [[i, line, line] for i in range(anchor + 1, anchor + 51) for line in (1, 2)]
    return {
        "R16v5": by_customer, "R16v6": by_customer,
        "R35": [[i, 2, 3] for i in range(301, 401)],
        "R36": [[9, None]] + [[1 + (i-1) % 8, i] for i in range(1, 100)],
        "R37": [[i, i-1] for i in range(n, n-100, -1)],
        "R38": payments[500:600],
        "R39": [[c, 63 if c <= 4 else 62] for c in range(1, 9)],
        "R40": [[None]] + [[i] for i in range(1, 100)],
        "R41": [[i] for i in range(1, 1001, 2) if i % 5][:100],
        "R42": page, "O42": page,
    }


def reference(code):
    if code in ("R16v5", "R16v6"):
        return (fixture95.FIXTURES / "r16.sql").read_text()
    if code == "O42":
        return OFFSET_LINES
    params, _, sql = READS[code]
    names = params.split()
    suffix = f" LIMIT ${len(names)}"
    if "skip" in names:
        suffix += f" OFFSET ${len(names)-1}"
    return sql + suffix


def execute(cid, code, args):
    require(all(type(v) is int and 0 <= v <= 2**31-1 for v in args), "invalid input")
    # Guard both ends of the result. admin() strips whitespace and R40 starts
    # with a one-column NULL row, rendered as a single blank line by psql.
    output = admin(cid, f"""
        BEGIN READ ONLY;
        SET LOCAL ROLE posql_reader;
        SET LOCAL search_path=pg_catalog,public;
        SET LOCAL statement_timeout='5s';
        PREPARE q({','.join(['int4'] * len(args))}) AS {reference(code)};
        SELECT '#';
        EXECUTE q({','.join(map(str, args))});
        SELECT '#';
        ROLLBACK;
    """).splitlines()
    require(len(output) >= 2 and output[0] == output[-1] == "#", "incomplete result")
    return [[None if v == "" else int(v) for v in line.split("|")] for line in output[1:-1]]


def check():
    schedule = tomllib.loads((HERE / "bench.toml").read_text())
    require(schedule["workload"] == "g96" and schedule["version"] == 1 and
            schedule["orders"] == SCALES, "unexpected BENCH-96 workload or scales")
    cases = schedule["cases"]
    require(sha256(SCALE_SQL.read_bytes()).hexdigest() == SCALE_HASH, "changed scale95.sql")
    for scale, n in SCALES.items():
        args, answers = arguments(n), expected(n)
        require(args.keys() == answers.keys() == cases.keys(), "incomplete schedule")
        for code, case in cases.items():
            require(("args" in case) != ("by_scale" in case), f"{code} parameter source")
            if "by_scale" in case:
                require(case["by_scale"].keys() == SCALES.keys(), f"{code} parameter scales")
            values = case["args"] if "args" in case else case["by_scale"][scale]
            require(all(type(v) is int for v in values) and values == args[code],
                    f"{scale} {code} planned arguments")
            require(case["format"] == (5 if code == "R16v5" else 6)
                    and len(answers[code]) == case["rows"], f"{scale} {code} format or count")
        with postgres() as (cid, _):
            require(admin(cid, "SHOW server_version_num") == "170012", "expected PostgreSQL 17.12")
            fixture95.install(cid, orders=n)
            counts = admin(cid, "SELECT " + ",".join(f"(SELECT count(*) FROM {t})" for t in TABLES))
            require(list(map(int, counts.split("|"))) == [109, 2, 6, n, 2*n-200, 2*n, n],
                    f"unexpected fixture {counts}")
            rows = {}
            for code, values in args.items():
                rows[code] = execute(cid, code, values)
                size = cases[code]["rows"]
                require(len(rows[code]) == size and rows[code] == answers[code],
                        f"{scale} {code} reference mismatch")
                print(scale, code, values, size)
            require(rows["O42"] == rows["R42"], f"{scale} continuation page mismatch")
    print("PASS 33 PostgreSQL references, no load")


if __name__ == "__main__":
    check()
