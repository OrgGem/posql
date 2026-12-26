"""Seven table disposable fixture for scoped reads, separate from scale94."""
import json
from pathlib import Path

import fixture94
from g91 import ROOT, hashes, require
from smoke import admin

CASES = ROOT / "docs/g9.5/cases.json"
CATALOG = fixture94.CATALOG.with_name("lab-v5.toml")
FIXTURES = fixture94.FIXTURES
DDL = Path(__file__).with_name("shipments.sql")
SHA256 = "eaf0f7be3fe91a937642fa6d3932ecc61c15cbff1dbeb1f3905d2d9a81e9b598"


def inventory():
    require(hashes({"cases": CASES})["cases"] == SHA256, "changed scoped oracle")
    data = json.loads(CASES.read_text())
    for item in data["existing"]:
        require(hashes({"old": CASES.parent / item["file"]})["old"] == item["sha256"],
                "changed compatibility cases")
    ids = [f"R{i}.{j:02}" for i in range(27, 35) for j in range(1, 5)]
    require(ids == [row["id"] for row in data["cases"]], "incomplete scoped oracle")
    return data


def extend(cid, small=False):
    admin(cid, DDL.read_text())
    if not small:
        rows = inventory()["fixture"]["Shipments"]["rows"]
        require(all(x is None or type(x) is int for row in rows for x in row), "expected int")
        values = ",".join("(" + ",".join("NULL" if x is None else str(x) for x in row)
                          + ")" for row in rows)
        admin(cid, f"INSERT INTO public.shipments VALUES {values}")


def install(cid, *, small=False, orders=None):
    require(orders is None or not small and orders in (1000, 10_000, 100_000), "invalid scale")
    fixture94.install(cid, small=small)
    extend(cid, small)
    if orders is not None:
        sql = (FIXTURES / "scale95.sql").read_text()
        admin(cid, sql.replace(":orders", str(orders)))
