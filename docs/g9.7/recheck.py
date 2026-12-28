#!/usr/bin/env python3
"""Read the G9.7 synthetic fixture in PostgreSQL, independently of EF, TDS and the compiler."""
from hashlib import sha256
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "tests/clients/orm"))
import fixture95
from g91 import require
from smoke import admin, postgres

SHA256 = "b02cca0146ec8e79080751e536750382b49478b31c8d4c3813aba8c409ff6370"

# $1 is the array of logical application inputs, before SQL parameter expansion.
# In particular, compare literal text prefixes, independent of the SQL LIKE escape
# strategy. R49 and R51 return all ordered rows, sliced outside PostgreSQL below.
READS = {
    "R43": """
        SELECT json_build_array(customer_id, region_id) FROM customers
        WHERE customer_id IN (SELECT value::int4 FROM jsonb_array_elements_text($1->0))
        ORDER BY customer_id""",
    "R44": """
        SELECT json_build_array(customer_id, customer_name) FROM customers
        WHERE starts_with(customer_name COLLATE "C", $1->>0)
        ORDER BY customer_id""",
    "R45": """
        SELECT json_build_array(customer_id, region_id) FROM customers
        WHERE region_id IS DISTINCT FROM ($1->>0)::int4 ORDER BY customer_id""",
    "R46": """
        SELECT json_build_array(count(*) > 0) FROM orders
        WHERE customer_id = ($1->>0)::int4""",
    "R47": """
        SELECT json_build_array(count(*)::int4) FROM order_lines
        WHERE order_id IN (SELECT order_id FROM orders WHERE customer_id = ($1->>0)::int4)""",
    "R48": """
        SELECT json_build_array(order_id, coalesce(
            1 + (previous_order_id >= ($1->>1)::int4)::int4, 0))
        FROM orders WHERE order_id <= ($1->>0)::int4 ORDER BY order_id""",
    "R49": """
        WITH per_order AS (
            SELECT order_id, count(*) AS lines FROM order_lines GROUP BY order_id
        )
        SELECT json_build_array(customer_id, sum(lines)::int4)
        FROM orders JOIN per_order USING (order_id)
        GROUP BY customer_id HAVING sum(lines) >= ($1->>0)::int4 ORDER BY customer_id""",
    "R50": """
        SELECT json_build_array(c.customer_id, (
            SELECT count(*)::int4 FROM orders o WHERE o.customer_id = c.customer_id
        ))
        FROM customers c WHERE c.customer_id <= ($1->>0)::int4 ORDER BY c.customer_id""",
    "R51": """
        SELECT json_build_array(customer_id, order_id) FROM orders
        WHERE customer_id IN (
            SELECT customer_id FROM customers WHERE starts_with(customer_name COLLATE "C", $1->>0)
        ) ORDER BY customer_id, order_id""",
    "R52": """
        SELECT json_build_array(order_id, line_no, product_id) FROM order_lines
        WHERE order_id = ($1->>0)::int4 AND product_id IN (
            SELECT product_id FROM products WHERE price >= ($1->>1)::numeric(12,2)
        ) ORDER BY line_no""",
    "R53": """
        SELECT json_build_array(order_id, previous_order_id) FROM orders
        WHERE order_id = (SELECT max(order_id) FROM orders WHERE customer_id = ($1->>0)::int4)""",
    "R54": """
        SELECT json_build_array(customer_id, customer_name, region_id) FROM customers
        WHERE customer_id = ($1->>0)::int4""",
}


def inventory():
    raw = (HERE / "cases.json").read_bytes()
    require(sha256(raw).hexdigest() == SHA256, "changed G9.7 oracle")
    cases = json.loads(raw)["cases"]
    ids = [f"R{i}.{j:02}" for i in range(43, 55) for j in range(1, 5)]
    require(ids == [row["id"] for row in cases], "missing or reordered G9.7 cases")
    return cases


def compare(cid, code, cases):
    commands = ["BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
                "SET LOCAL ROLE posql_reader",
                "SET LOCAL search_path=pg_catalog,public",
                f"PREPARE reference(jsonb) AS {READS[code]}"]
    for case in cases:
        # Send the pinned fixture as hex data only, including Unicode and special characters.
        args = json.dumps(case["args"], ensure_ascii=False).encode().hex()
        commands += [f"EXECUTE reference(convert_from(decode('{args}', 'hex'), 'UTF8')::jsonb)",
                     "SELECT '#'"]
    commands.append("ROLLBACK")
    lines = admin(cid, ";\n".join(commands) + ";").splitlines()
    groups, current = [], []
    for line in lines:
        if line == "#":
            groups.append(current)
            current = []
        else:
            current.append(json.loads(line))
    require(not current and len(groups) == len(cases), f"wrong number of results for {code}")
    for case, rows in zip(cases, groups, strict=True):
        if code in ("R49", "R51"):
            _, skip, take = case["args"]
            rows = rows[skip:skip + take]
        # True == 1 in Python. Compare JSON to preserve bit, int, null and string types.
        require(json.dumps(rows) == json.dumps(case["rows"]), f"row mismatch {case['id']}")
    print(code, "PASS", [len(case["rows"]) for case in cases])


def check():
    cases = inventory()
    print("SHA256", SHA256)
    with postgres() as (cid, _):
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PostgreSQL 17.12")
        fixture95.install(cid)
        for i, code in enumerate(READS):
            group = cases[i * 4:i * 4 + 4]
            require(all(case["id"].startswith(code + ".") for case in group), "wrong reference")
            compare(cid, code, group)
        require(4 * len(READS) == len(cases), "missing reference")
    print("PASS", len(cases), "cases,", sum(len(row["rows"]) for row in cases), "rows,",
          sum(not row["rows"] for row in cases), "empty")


if __name__ == "__main__":
    check()
