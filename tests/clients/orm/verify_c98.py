#!/usr/bin/env python3
"""Check PG-98 evidence offline against the candidate and fixture sources."""
from hashlib import sha256
import json
from pathlib import Path
import re

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
RUST = ROOT / "crates/posql-postgres/src"
CHANGES = ["empty_select", "type", "scalar_select", "hidden_write", "pk_reordered", "fk_unvalidated", "hidden_nullable"]


def unique(pairs):
    data = dict(pairs)
    if len(data) != len(pairs):
        raise ValueError("PG-98 duplicate key")
    return data


def verify(path, sha=None):
    raw = json.loads(Path(path).read_text(), object_pairs_hook=unique)
    candidate = raw["sha"]
    if not re.fullmatch(r"[0-9a-f]{40}", candidate) or (sha is not None and sha != candidate):
        raise ValueError("PG-98 unexpected source revision")
    before, after = (raw["PG-98"][k]["oid"] for k in ("before", "replaced"))
    if before == after or any(type(x) is not int or not 0 < x < 2**32 for x in (before, after)):
        raise ValueError("PG-98 missing relation replacement")
    version = raw["version"]
    if version.split()[0] != "17.12":
        raise ValueError("PG-98 expected PostgreSQL 17.12")
    files = dict(runner=HERE / "pg98.py", helpers=HERE / "pg96.py", move=HERE / "pg97.py",
                 fixture=HERE / "fixture95.py", ddl=HERE / "shipments.sql", orders=HERE / "orders.sql",
                 rust=RUST / "catalog_lab/blocks.rs", common=RUST / "catalog_lab.rs",
                 proof=RUST / "catalog/blocks.rs", shape=RUST / "catalog/blocks/shape.rs",
                 adapter=RUST / "catalog.rs", cache=RUST / "prepared.rs",
                 catalog=ROOT / "crates/posql-catalog/src/lab-v8.toml")
    checks = ["metadata", "move_child", "undo_child", "proofs"]
    checks.extend(item for k in CHANGES for item in (k, "restore"))
    checks.extend(["oid", "attnum", "extra", "count_routes", "scalars", "lock", "unlock",
                   "lock", "unlock", "many", "row_limit", "byte_limit", "disconnect", "done"])
    expected = {
        "PG-98": dict(invalid_then_restored=CHANGES, attempts_per_change=2, empty_page_mutations=12,
                      before=dict(oid=before, attnum=4, storage="integer"),
                      replaced=dict(oid=after, attnum=4, storage="integer"),
                      moved=dict(oid=after, attnum=6, storage="integer"),
                      count_overflow="22003", unbounded_scalar="21000"),
        "CACHE-98": dict(parent_generic_plans=4, parent_custom_plans=0, data_changes_visible=True,
                         changed_oid=True, changed_hidden_attnum=True, returned_after_eviction=True,
                         count_route_rows=[6, 6, 1, 6, 6], count_route_prepares=5, count_route_hits=5,
                         order_101=dict(id_desc=None, id_asc=5, day_asc=None, day_desc=5)),
        "LIFE-98": dict(waiting=["cancel", "timeout"], rows=1000, child_count=1001,
                        wide_row_bytes=2048, wide_rows=512, consumer_disconnect=True),
        "SNAP-98": dict(stale_epoch_rejected=True, cross_format_rejected=True, rollback=7),
        "idle_without_locks": checks, "sessions_after": 0, "version": version, "sha": candidate,
        "tls": True, "rust": "catalog_lab::blocks::postgres_format_eight",
        "sha256": {k: sha256(p.read_bytes()).hexdigest() for k, p in files.items()},
    }
    if json.dumps(raw, sort_keys=True, allow_nan=False) != json.dumps(expected, sort_keys=True):
        raise ValueError("PG-98 missing or altered evidence")


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--sha")
    args = parser.parse_args()
    verify(args.report, args.sha)
    print("PASS PG-98 CACHE-98 LIFE-98 SNAP-98")
