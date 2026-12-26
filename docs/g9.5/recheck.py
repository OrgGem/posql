#!/usr/bin/env python3
"""Check the proposed G9.5 answers against an isolated PostgreSQL, without TDS."""
from contextlib import contextmanager
from hashlib import sha256
import json
from pathlib import Path
import secrets
import sys
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "tests/clients/orm"))

import fixture94
from g91 import require
from smoke import IMAGE, admin, docker

# Independent references: join/group instead of correlated subqueries.
READS = {
    "R27": (["CustomerId"], [0, 1, 4, 9], """
        SELECT DISTINCT c.customer_id FROM customers c JOIN orders USING (customer_id)
        WHERE c.customer_id <= $1 ORDER BY c.customer_id"""),
    "R28": (["OrderId"], [100, 103, 104, 106], """
        SELECT o.order_id FROM orders o LEFT JOIN order_lines l USING (order_id)
        WHERE o.order_id <= $1 AND l.line_no IS NULL ORDER BY o.order_id"""),
    "R29": (["ProductId"], [0, 1, 5, 6], """
        SELECT DISTINCT p.product_id FROM products p JOIN order_lines USING (product_id)
        WHERE p.product_id <= $1 ORDER BY p.product_id"""),
    "R30": (["CustomerId"], [1, 2, 3, 4], """
        SELECT DISTINCT c.customer_id FROM customers c JOIN orders USING (customer_id)
        JOIN order_lines USING (order_id) WHERE quantity >= $1 ORDER BY c.customer_id"""),
    "R31": (["OrderId", "LineCount"], [100, 101, 104, 106], """
        SELECT o.order_id, count(l.line_no)::int FROM orders o
        LEFT JOIN order_lines l USING (order_id) WHERE o.order_id <= $1
        GROUP BY o.order_id ORDER BY o.order_id"""),
    "R32": (["OrderId"], [1, 2, 3, 4], """
        SELECT order_id FROM order_lines GROUP BY order_id
        HAVING max(quantity) >= $1 ORDER BY order_id"""),
    "R33": (["OrderId"], [3, 4, 5, 9], """
        SELECT DISTINCT o.order_id FROM orders o JOIN shipments USING (order_id)
        WHERE delivered_day <= $1 ORDER BY o.order_id"""),
    "R34": (["OrderId", "LastDay"], [100, 101, 104, 106], """
        SELECT o.order_id, max(delivered_day) FROM orders o
        LEFT JOIN shipments USING (order_id) WHERE o.order_id <= $1
        GROUP BY o.order_id ORDER BY o.order_id"""),
}

CTES = {
    "T1": ("""
        WITH latest AS (SELECT order_id, max(delivered_day) AS last_day
                        FROM shipments GROUP BY order_id)
        SELECT order_id, last_day FROM latest WHERE order_id <= $1 ORDER BY order_id""",
        [[101, 5], [102, None], [104, 9], [106, 4]]),
    "T2": ("""
        WITH delivered AS (SELECT order_id, delivered_day FROM shipments
                           WHERE delivered_day IS NOT NULL),
             totals AS (SELECT order_id, count(*)::int AS delivered_count
                        FROM delivered GROUP BY order_id)
        SELECT order_id, delivered_count FROM totals WHERE order_id <= $1 ORDER BY order_id""",
        [[101, 1], [104, 1], [106, 1]]),
}


@contextmanager
def lab():
    # Keep this oracle offline, including on hosts without a loopback PG port.
    cid = docker("run", "-d", "--pull=never", "--network=none", "-e", "POSTGRES_PASSWORD",
                 IMAGE, POSTGRES_PASSWORD=secrets.token_hex(24))
    try:
        for _ in range(60):
            if "accepting connections" in docker(
                "exec", cid, "sh", "-c", "pg_isready -h 127.0.0.1 -U postgres || true"
            ):
                break
            time.sleep(1)
        else:
            raise RuntimeError("Isolated PG did not start")
        print("PG", admin(cid, "SHOW server_version"))
        admin(cid, """
            CREATE ROLE posql_reader;
            CREATE TABLE customers (
                customer_id integer PRIMARY KEY, customer_name varchar(50), sort_key integer
            );
            INSERT INTO customers VALUES (1,NULL,NULL),(2,'Huế',2),(3,'Đà Nẵng',1);
            GRANT USAGE ON SCHEMA public TO posql_reader;
            GRANT SELECT ON customers TO posql_reader;
        """)
        fixture94.install(cid)
        admin(cid, """
            CREATE TABLE public.shipments (
                shipment_id int4 PRIMARY KEY,
                order_id int4 NOT NULL REFERENCES public.orders(order_id),
                delivered_day int4
            );
            INSERT INTO public.shipments VALUES
                (201,101,5),(202,101,NULL),(203,102,NULL),(204,104,9),(205,106,4);
            GRANT SELECT ON public.shipments TO posql_reader;
        """)
        yield cid
    finally:
        docker("rm", "-fv", cid)


def evaluate(cid, query, args):
    # Every SQL expression and integer parameter here is a local constant.
    sql = """
        BEGIN READ ONLY;
        SET LOCAL ROLE posql_reader;
        SET LOCAL search_path=pg_catalog,public;
        PREPARE q(int) AS """ + query + ";\n"
    sql += "".join(f"EXECUTE q({n});\nSELECT '#';\n" for n in args)
    text = admin(cid, sql + "ROLLBACK;")
    groups = []
    rows = []
    for line in text.splitlines():
        if line == "#":
            groups.append(rows)
            rows = []
        else:
            rows.append([int(v) if v else None for v in line.split("|")])
    require(not rows and len(groups) == len(args), "missing result boundary")
    return groups


def check():
    source = (HERE / "cases.json").read_bytes()
    data = json.loads(source)
    digest = sha256(source).hexdigest()
    print("SHA256", digest)
    require(digest == "eaf0f7be3fe91a937642fa6d3932ecc61c15cbff1dbeb1f3905d2d9a81e9b598",
            "G9.5 cases changed")
    for item in data["existing"]:
        content = (HERE / item["file"]).read_bytes()
        require(sha256(content).hexdigest() == item["sha256"], f"changed {item['file']}")
    ids = [f"{code}.{i:02}" for code in READS for i in range(1, 5)]
    require(ids == [row["id"] for row in data["cases"]], "incomplete G9.5 inventory")
    cases = {row["id"]: row for row in data["cases"]}
    with lab() as cid:
        actual = evaluate(cid, "SELECT * FROM shipments WHERE shipment_id >= $1 ORDER BY shipment_id", [0])
        require(actual == [data["fixture"]["Shipments"]["rows"]], "Shipments mismatch")
        for code, (columns, args, query) in READS.items():
            require(data["queries"][code]["columns"] == columns, f"{code} columns")
            groups = evaluate(cid, query, args)
            for i, (n, rows) in enumerate(zip(args, groups, strict=True), 1):
                key = f"{code}.{i:02}"
                require(cases[key]["args"] == [n] and cases[key]["rows"] == rows, f"{key} mismatch")
            print(code, "PASS", [len(rows) for rows in groups])
        for code, (query, expected) in CTES.items():
            args = [100, 101, 104, 106]
            groups = evaluate(cid, query, args)
            require(groups == [[row for row in expected if row[0] <= n] for n in args], code)
            print(code, "PASS", [len(rows) for rows in groups])


if __name__ == "__main__":
    check()
