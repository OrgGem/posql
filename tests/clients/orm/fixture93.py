"""The application oracle is frozen separately from the PG schema and drivers."""
import json
from pathlib import Path

from g91 import ROOT, hashes, require
from smoke import admin

CASES = ROOT / "docs/g9.3/cases.json"
CATALOG = ROOT / "crates/posql-catalog/src/lab-v3.toml"
DDL = Path(__file__).with_name("products.sql")
SHA256 = "d4e34a6deca955e2bcf8a5716c8c8e898c440e2d8636cedfece8edd032688630"


def inventory():
    require(hashes({"new": CASES})["new"] == SHA256, "changed G9.3 inventory")
    data = json.loads(CASES.read_text())
    for item in data["existing"]:
        source = CASES.parent / item["file"]
        require(hashes({"old": source})["old"] == item["sha256"], "changed historical inventory")
    ids = [f"R{i:02}.{j:02}" for i in range(7, 15) for j in range(1, 5)]
    require(ids == [x["id"] for x in data["cases"]], "incomplete G9.3 inventory")
    return data


def products(cid):
    rows = inventory()["fixture"]["rows"]
    # Only the pinned, synthetic JSON is loaded as data by the disposable admin.
    payload = json.dumps(rows, ensure_ascii=False)
    require("$rows$" not in payload, "unexpected delimiter")
    admin(cid, DDL.read_text() + """
      INSERT INTO public.products SELECT
        (v->>0)::int, (v->>1)::bigint, (v->>2)::smallint, (v->>3)::smallint,
        (v->>4)::bool, (v->>5)::numeric, (v->>6)::date, (v->>7)::timestamp,
        (v->>8)::uuid, decode(v->>9, 'hex'), v->>10, (v->>11)::real, (v->>12)::float8
        FROM json_array_elements($rows$""" + payload + "$rows$::json) AS t(v);")
    observed = admin(cid, """
        SELECT json_agg(json_build_array(product_id,sku::text,tier,stock,is_active,price::text,
          published_on,to_char(updated_at,'YYYY-MM-DD"T"HH24:MI:SS.MS'),external_id,
          encode(tag,'hex'),label,weight,ratio) ORDER BY product_id) FROM public.products
    """)
    require(json.loads(observed) == rows, "Products fixture differs from the oracle")
