#!/usr/bin/env python3
"""Check the planned G9.6 reads against a disposable PostgreSQL, without using TDS."""
from hashlib import sha256
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "tests/clients/orm"))
import fixture95
from g91 import require
from smoke import admin, postgres

SHA256 = "e2c32ac85f2bf53a3a4b6df6c8cd3a111208ada50a3485769b17e51c6fe6c4a2"

# Logical argument order follows cases.json, independent of TDS slot reuse.
# These queries are written directly for PG, never obtained from the compiler.
READS = {
    "R35": ("n take", "OrderId LineNo Quantity", """
        SELECT o.order_id, l.line_no, l.quantity
        FROM orders o JOIN order_lines l USING (order_id)
        WHERE o.order_id <= $1
        ORDER BY l.quantity DESC, o.order_id, l.line_no"""),
    "R36": ("n skip take", "CustomerId OrderId", """
        SELECT c.customer_id, o.order_id
        FROM customers c LEFT JOIN orders o USING (customer_id)
        WHERE c.customer_id <= $1
        ORDER BY o.order_id NULLS FIRST, c.customer_id"""),
    "R37": ("skip take", "OrderId PriorId", """
        SELECT o.order_id, prior.order_id
        FROM orders o LEFT JOIN orders prior ON prior.order_id = o.previous_order_id
        ORDER BY prior.order_id DESC NULLS LAST, o.order_id"""),
    "R38": ("skip take", "OrderId LineNo PaymentId", """
        SELECT o.order_id, l.line_no, a.payment_id
        FROM orders o JOIN order_lines l USING (order_id)
        LEFT JOIN payments a ON a.order_id = o.order_id
        ORDER BY o.order_id, l.line_no, a.payment_id NULLS FIRST"""),
    "R39": ("n skip take", "CustomerId Orders", """
        SELECT customer_id, count(*)::int4 FROM orders
        GROUP BY customer_id HAVING count(*) >= $1
        ORDER BY customer_id"""),
    "R40": ("skip take", "PreviousOrderId", """
        SELECT DISTINCT previous_order_id FROM orders
        ORDER BY previous_order_id NULLS FIRST"""),
    "R41": ("n skip take", "OrderId", """
        SELECT DISTINCT o.order_id FROM orders o JOIN shipments s USING (order_id)
        WHERE s.delivered_day <= $1
        ORDER BY o.order_id"""),
    "R42": ("afterId afterLine take", "OrderId LineNo Quantity", """
        SELECT o.order_id, l.line_no, l.quantity
        FROM orders o JOIN order_lines l USING (order_id)
        WHERE (o.order_id, l.line_no) > ($1, $2)
        ORDER BY o.order_id, l.line_no"""),
}

# Extra navigation checks, outside the 32 client cases. Fixed parameters and
# expected sizes for a complete ordered scan plus the first empty page.
WALKS = {
    "R36": ([9], 11), "R37": ([], 6), "R38": ([], 9),
    "R39": ([1], 4), "R40": ([], 4), "R41": ([9], 3),
}
CURSORS = [[100, 0], [101, 2], [103, 1], [105, 1], [106, 1]]


def inventory():
    path = HERE / "cases.json"
    source = path.read_bytes()
    require(sha256(source).hexdigest() == SHA256, "changed G9.6 oracle")
    data = json.loads(source)
    for old in data["existing"]:
        original = (HERE / old["file"]).read_bytes()
        require(sha256(original).hexdigest() == old["sha256"], f"changed {old['file']}")
        rows = json.loads(original)
        require(old["cases"] == len(rows if isinstance(rows, list) else rows["cases"]), "legacy count")
    ids = [f"R{i}.{j:02}" for i in range(35, 43) for j in range(1, 5)]
    require(ids == [row["id"] for row in data["cases"]], "missing or reordered G9.6 cases")
    require(list(READS) == list(data["queries"]), "missing or reordered queries")
    total = sum(old["cases"] for old in data["existing"]) + len(ids)
    require(data["targets"] == dict(combinations=42 * 3, variants_per_client=total, variants=3 * total),
            "matrix targets")
    return data


def compare(cid, code, query, rows):
    params, columns, sql = READS[code]
    names = params.split()
    require(query == dict(params=names, columns=columns.split(), comparison="ordered"), code)
    prefix = len(names) - (2 if "skip" in names else 1)
    page = sql + f" LIMIT ${len(names)}"
    if "skip" in names:
        page += f" OFFSET ${len(names) - 1}"
    commands = ["BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
                "SET LOCAL ROLE posql_reader", "SET LOCAL search_path=pg_catalog,public"]
    for label, text, width in (("whole", sql, prefix), ("page", page, len(names))):
        signature = "(" + ",".join(["int4"] * width) + ")" if width else ""
        commands.append(f"PREPARE {label}{signature} AS {text}")

    def add(label, args):
        require(all(type(v) is int and 0 <= v <= 2**31 - 1 for v in args), "invalid input")
        values = "(" + ",".join(map(str, args)) + ")" if args else ""
        commands.extend([f"EXECUTE {label}{values}", "SELECT '#'"])

    for row in rows:
        args = row["args"]
        require(len(args) == len(names) and args[-1] > 0, "wrong arity or page size")
        add("whole", args[:prefix])
        add("page", args)
    walk = []
    if code in WALKS:
        fixed, size = WALKS[code]
        add("whole", fixed)
        walk = [fixed + [start, 2] for start in range(0, size + 2, 2)]
    elif code == "R42":
        add("whole", CURSORS[0])
        walk = [cursor + [2] for cursor in CURSORS]
    for args in walk:
        add("page", args)
    commands.append("ROLLBACK")
    # A one-column NULL (R40) is a row. Never let whitespace trimming drop it.
    output = admin(cid, "\\pset null NULL\n" + ";\n".join(commands) + ";")

    groups, result = [], []
    for line in output.splitlines():
        if line == "#":
            groups.append(result)
            result = []
        else:
            result.append([None if v == "NULL" else int(v) for v in line.split("|")])
    require(not result and len(groups) == 8 + len(walk) + int(bool(walk)), "missing page")
    for row, whole, observed in zip(rows, groups[:8:2], groups[1:8:2], strict=True):
        args = row["args"]
        start = args[-2] if "skip" in names else 0
        require(observed == row["rows"] == whole[start:start + args[-1]], row["id"])
    if walk:
        whole, *pages = groups[8:]
        require(len(whole) == (7 if code == "R42" else WALKS[code][1]), f"{code} full count")
        require(not pages[-1] and all(pages[:-1]), f"{code} missing terminal page")
        require([row for part in pages for row in part] == whole, f"{code} gap or duplicate")
        for i, part in enumerate(pages):
            require(part == whole[2*i:2*i+2], f"{code} page {i}")
            if i and code == "R42":
                require(pages[i-1][-1][:2] == CURSORS[i], f"{code} wrong continuation")
    print(code, "PASS", [len(row["rows"]) for row in rows], "walk", len(walk))
    return len(walk)


def check():
    data = inventory()
    print("SHA256", SHA256)
    with postgres() as (cid, _):
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PostgreSQL 17.12")
        fixture95.install(cid)
        cases = data["cases"]
        pages = sum(compare(cid, code, data["queries"][code], cases[4*i:4*i+4])
                    for i, code in enumerate(READS))
    print("PASS", len(cases), "cases,", sum(len(row["rows"]) for row in cases), "rows,",
          sum(not row["rows"] for row in cases), "empty,", pages, "extra pages")


if __name__ == "__main__":
    check()
