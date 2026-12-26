"""Disposable six-table lab only. Never use data from a user-supplied file as DDL."""
import json
import re
from pathlib import Path

import g91
import g92
import fixture93
from g91 import ROOT, hashes, require
from smoke import admin

CASES = ROOT / "docs/g9.4/cases.json"
CATALOG = g91.CATALOG.with_name("lab-v4.toml")
DDL = Path(__file__).with_name("orders.sql")
FIXTURES = ROOT / "tests/performance/fixtures"
SHA256 = "3fe061421febc4c3bdfc57ac959110c1ed9459e9bb313ff482faef2f5e94cbcd"


def inventory():
    require(hashes({"input": CASES})["input"] == SHA256, "changed G9.4 oracle")
    data = json.loads(CASES.read_text())
    for old in data["existing"]:
        require(hashes({"x": CASES.parent / old["file"]})["x"] == old["sha256"],
                "changed compatibility cases")
    ids = [f"R{i:02}.{j:02}" for i in range(15, 27) for j in range(1, 5)]
    require(ids == [row["id"] for row in data["cases"]], "missing planned reads")
    return data


def install(cid, *, small=False, orders=None):
    data = inventory()
    g91.declare_schema(cid)
    if not small:
        g92.extend_fixture(cid, g92.inventory())
    fixture93.products(cid)
    admin(cid, DDL.read_text())
    if small:
        require(orders is None, "scaled reads require the separate fixture")
        return
    if orders is not None:
        require(orders in (1000, 100_000, 1_000_000), "unknown scale")
        admin(cid, (FIXTURES / "scale94.sql").read_text().replace(":orders", str(orders)))
        return

    def literal(value):
        if value is None:
            return "NULL"
        require(re.fullmatch(r"-?[0-9]+(\.[0-9]+)?", str(value)), "unexpected fixture value")
        return str(value)

    for source, table in (("Orders", "orders"), ("OrderLines", "order_lines"), ("Payments", "payments")):
        rows = data["fixture"][source]["rows"]
        values = ",".join("(" + ",".join(map(literal, row)) + ")" for row in rows)
        admin(cid, f"INSERT INTO public.{table} VALUES {values}")
