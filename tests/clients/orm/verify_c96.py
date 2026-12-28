#!/usr/bin/env python3
"""Verify the PG-96 evidence and all 16 PLAN-96 trees without a database."""
from hashlib import sha256
import json
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
RUST = ROOT / "crates/posql-postgres/src"
CHANGES = ["key_reordered", "fk_not_valid", "hidden_write", "wrong_typmod",
           "hidden_nullable", "child_select", "child_fk"]
SCALES = {"S": (1000, 800, 1600), "M": (10_000, 8000, 15_800), "L": (100_000, 80_000, 159_800)}


def require(condition, message):
    if not condition:
        raise ValueError("PG-96 " + message)


def unique(items):
    result = dict(items)
    require(len(items) == len(result), "duplicate JSON key")
    return result


def exact(actual, expected, message):
    # 0, 0.0 and false are different evidence values.
    require(json.dumps(actual, sort_keys=True, allow_nan=False)
            == json.dumps(expected, sort_keys=True, allow_nan=False), message)


def sources(plans):
    files = dict(runner=HERE / "pg96.py", fixture=HERE / "fixture95.py", ddl=HERE / "shipments.sql",
                 orders=HERE / "orders.sql", rust=RUST / "catalog_lab/paging.rs",
                 common=RUST / "catalog_lab.rs", stream=RUST / "catalog_lab/relational.rs",
                 proof=RUST / "catalog/paging.rs", catalog=ROOT / "crates/posql-catalog/src/lab-v6.toml",
                 queries=ROOT / "docs/g9.6/linq.md", cases=ROOT / "docs/g9.6/cases.json")
    if plans:
        files.update(diagnostics=RUST / "catalog_lab/paging/plans.rs",
                     scale=ROOT / "tests/performance/fixtures/scale95.sql")
    return {key: sha256(path.read_bytes()).hexdigest() for key, path in files.items()}


def load(path, plans):
    data = json.loads(path.read_text(), object_pairs_hook=unique)
    require(data.pop("version").split()[0] == "17.12", "unexpected PostgreSQL version")
    exact(data.pop("sha256"), sources(plans), "changed input files")
    exact(data.pop("sessions_after"), 0, "reader session leaked")
    require(data.pop("tls") is True and data.pop("rust") == "catalog_lab::paging::postgres_format_six",
            "wrong adapter or transport")
    return data


def functional(data):
    before = data["PG-96"]["before"]["oid"]
    after = data["PG-96"]["after"]["oid"]
    require(before != after and all(type(i) is int and 0 < i < 2**32 for i in (before, after)),
            "missing table replacement")
    checkpoints = [item for name in CHANGES for item in (name, "restore")]
    exact(data, {
        "PG-96": dict(invalid_then_restored=CHANGES, attempts_per_change=2,
                      before=dict(oid=before, attnum=4, storage="integer"),
                      widened=dict(oid=before, attnum=4, storage="bigint"),
                      restored=dict(oid=before, attnum=4, storage="integer"),
                      after=dict(oid=after, attnum=4, storage="integer"),
                      moved=dict(oid=after, attnum=6, storage="integer"), inherited_row_excluded=True,
                      origin_rejections=True, simulated_count_overflow="22003",
                      empty=["top_zero", "offset_int_max"]),
        "STREAM-96": dict(page_sizes=[1000, 1, 0], unpaged_overflow=1001,
                          saturated_consumer_disconnect=True, recovered=True),
        "CACHE-96": dict(bind_hits=2, generic_plans=3, custom_plans=0, slot_sequence=[2, 1, 2],
                         distinct_forms_separate=True, changed_oid=True,
                         stale_epoch_rejected=True, insert_and_delete_visible=True),
        "idle_without_locks": checkpoints + ["quantity_bigint", "quantity_int", "replace", "insert",
                                             "delete", "attnum", "add", "many", "done"],
    }, "missing or altered checks")


COUNTERS = {"Actual Rows", "Actual Loops", "Shared Hit Blocks", "Shared Read Blocks",
            "Temp Read Blocks", "Temp Written Blocks"}
OPTIONAL = {"Rows Removed by Filter", "Rows Removed by Join Filter", "Rows Removed by Index Recheck",
            "Sort Space Used", "Hash Batches"}
LABELS = {"Node Type", "Parent Relationship", "Join Type", "Strategy", "Scan Direction",
          "Relation Name", "Index Name", "Sort Method", "Sort Space Type"}


def nodes(node):
    require(COUNTERS <= node.keys() <= COUNTERS | OPTIONAL | LABELS | {"Plans"},
            "missing buffers or unexpected plan details")
    require(node["Node Type"] and type(node["Plans"]) is list, "invalid plan node")
    for key in node.keys() & (COUNTERS | OPTIONAL):
        require(type(node[key]) is int and node[key] >= 0, "invalid plan counter")
    for key in node.keys() & LABELS:
        require(type(node[key]) is str, "invalid node label")
    yield node
    for child in node["Plans"]:
        yield from nodes(child)


def diagnostic(data, scale):
    orders, anchor, skip = SCALES[scale]
    require(set(data) == {"orders", "idle_without_locks", "plans"}, "unexpected diagnostic fields")
    exact(data["orders"], orders, "wrong scale")
    exact(data["idle_without_locks"], ["done"], "missing plan cleanup")
    pages = {"deep": (anchor, skip)}
    if scale == "L":
        pages["first"] = (0, 0)
    require(data["plans"].keys() == pages.keys(), "wrong page set")
    for page, (after, skipped) in pages.items():
        codes = data["plans"][page]
        require(set(codes) == {"R42", "O42"}, "missing continuation or offset plan")
        for code, args in (("R42", [100, after, 2]), ("O42", [skipped, 100])):
            require(set(codes[code]) == {"generic", "custom"}, "missing execution mode")
            for report in codes[code].values():
                require(set(report) == {"binds", "types", "plan", "planning_ms", "execution_ms"},
                        "incomplete EXPLAIN")
                exact(report["binds"], args, "changed bind values or slot order")
                exact(report["types"], ["int4"] * len(args), "wrong bind types")
                for key in ("planning_ms", "execution_ms"):
                    t = report[key]
                    require(type(t) in (float, int) and math.isfinite(t) and t >= 0, "invalid timing")
                root = report["plan"]
                tree = list(nodes(root))
                require(root["Node Type"] == "Limit" and root["Actual Loops"] == 1
                        and root["Actual Rows"] == 100 and len(root["Plans"]) == 1,
                        "expected 100 rows at the root")
                child = root["Plans"][0]
                require(child["Actual Rows"] == 100 + (skipped if code == "O42" else 0)
                        and child["Actual Loops"] == 1, "wrong row count before LIMIT")
                # Do not pin a physical scan or join algorithm.
                require({node["Relation Name"] for node in tree if "Relation Name" in node}
                        == {"orders", "order_lines"} and any(node.get("Join Type") == "Inner" for node in tree),
                        "missing join or wrong physical inputs")


def check(folder):
    functional(load(folder / "pg96.json", False))
    for scale in SCALES:
        diagnostic(load(folder / f"plan-96-{scale}.json", True), scale)


if __name__ == "__main__":
    import sys
    check(Path(sys.argv[1]))
    print("PASS PG-96, CACHE-96, STREAM-96 and 16 PLAN-96 trees")
