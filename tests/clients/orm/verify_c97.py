#!/usr/bin/env python3
"""Check the full PG-97 report offline, including types and source hashes."""
from hashlib import sha256
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
RUST = ROOT / "crates/posql-postgres/src"
CHANGES = ["empty_select", "exists_select", "prefix_type", "prefix_collation",
           "pk_missing", "pk_order", "fk_missing", "fk_unvalidated", "hidden_write"]


def unique(pairs):
    data = dict(pairs)
    if len(data) != len(pairs):
        raise ValueError("PG-97 duplicate key")
    return data


def verify(path):
    raw = json.loads(Path(path).read_text(), object_pairs_hook=unique)
    before, after = (raw["PG-97"][k]["oid"] for k in ("before", "replaced"))
    if before == after or any(type(x) is not int or not 0 < x < 2**32 for x in (before, after)):
        raise ValueError("PG-97 missing relation replacement")
    version = raw["version"]
    if version.split()[0] != "17.12":
        raise ValueError("PG-97 expected PostgreSQL 17.12")
    files = dict(runner=HERE / "pg97.py", ddl_helpers=HERE / "pg96.py", fixture=HERE / "fixture95.py",
                 ddl=HERE / "shipments.sql", orders=HERE / "orders.sql", rust=RUST / "catalog_lab/reads.rs",
                 common=RUST / "catalog_lab.rs", stream=RUST / "catalog_lab/relational.rs",
                 proof=RUST / "catalog/read.rs", cache=RUST / "prepared.rs",
                 catalog=ROOT / "crates/posql-catalog/src/lab-v7.toml")
    checks = ["text", "rename", "undo"]
    checks.extend(item for k in CHANGES for item in (k, "restore"))
    checks.extend(["oid", "attnum", "extra", "lock", "unlock", "lock", "unlock", "many", "done"])
    expected = {
        "PG-97": dict(invalid_then_restored=CHANGES, attempts_per_change=2,
                      before=dict(oid=before, attnum=4, storage="integer"),
                      replaced=dict(oid=after, attnum=4, storage="integer"),
                      moved=dict(oid=after, attnum=6, storage="integer"), count_overflow="22003"),
        "CACHE-97": dict(prefix_reuse=True, stale_epoch_rejected=True, data_changes_visible=True,
                         changed_oid=True, changed_attnum=True, malformed_plan_rejected=True),
        "LIFE-97": dict(waiting=["cancel", "timeout"], row_limit=1000, byte_limit=1048576,
                        consumer_disconnect=True),
        "idle_without_locks": checks, "sessions_after": 0, "version": version,
        "tls": True, "rust": "catalog_lab::reads::postgres_format_seven",
        "sha256": {k: sha256(p.read_bytes()).hexdigest() for k, p in files.items()},
    }
    if json.dumps(raw, sort_keys=True, allow_nan=False) != json.dumps(expected, sort_keys=True):
        raise ValueError("PG-97 missing or altered evidence")


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    verify(parser.parse_args().report)
    print("PASS PG-97 CACHE-97 LIFE-97")
