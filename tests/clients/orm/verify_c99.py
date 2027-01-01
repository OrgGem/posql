#!/usr/bin/env python3
"""Check PG-99 evidence against local inputs and the ordered lock checkpoints."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
RUST = ROOT / "crates/posql-postgres/src"
CHANGES = ["select", "write", "numeric", "timestamp", "fk", "pk"]


def unique(pairs):
    result = dict(pairs)
    if len(pairs) != len(result):
        raise ValueError("PG-99 duplicate JSON key")
    return result


def verify(path, sha=None):
    raw = json.loads(Path(path).read_text(), object_pairs_hook=unique)
    candidate = raw["sha"]
    if not re.fullmatch(r"[0-9a-f]{40}", candidate) or (sha is not None and candidate != sha):
        raise ValueError("PG-99 unexpected source revision")
    version = raw["version"]
    if version.split()[0] != "17.12":
        raise ValueError("PG-99 expected PostgreSQL 17.12")
    before, replaced, _ = raw["CACHE-99"]["physical"]
    reader = raw["LIFE-99"]["reader"]
    if (before[0] == replaced[0] or not all(type(n) is int and 0 < n < 2**32
                                          for n in (before[0], replaced[0], reader))):
        raise ValueError("PG-99 invalid reader or relation identity")
    files = dict(runner=HERE / "pg99.py", helpers=HERE / "pg96.py", move=HERE / "pg97.py",
                 fixture=HERE / "fixture95.py", ddl=HERE / "shipments.sql", orders=HERE / "orders.sql",
                 rust=RUST / "catalog_lab/expressions.rs", common=RUST / "catalog_lab.rs",
                 proof=RUST / "catalog/read.rs", scalar=RUST / "catalog/read/scalar.rs",
                 adapter=RUST / "catalog.rs", cache=RUST / "prepared.rs", lifecycle=RUST / "transaction.rs",
                 session=RUST / "lib.rs", numeric=RUST / "codec/numeric.rs",
                 catalog=ROOT / "crates/posql-catalog/src/lab-v9.toml")
    events = ["dates", "move", "undo", "exact", "typmods"]
    events.extend(event for name in CHANGES for event in (name, "restore"))
    events.extend(["oid", "attnum", "remap", "unmap",
                   "lock", "BEGIN", "cancel", "ROLLBACK", "unlock",
                   "lock", "BEGIN", "timeout", "ROLLBACK", "unlock", "many",
                   "BEGIN", "LOCKED", "COMMIT",
                   "BEGIN", "LOCKED", "ROLLBACK",
                   "BEGIN", "LOCKED", "FULL", "ROLLBACK",
                   "BEGIN", "LOCKED", "FULL", "PENDING", "waiting", "CLEANED",
                   "BEGIN", "LOCKED", "COMMIT", "idle", "done"])
    expected = {
        "sha": candidate, "version": version, "tls": True, "rust": "catalog_lab::expressions::postgres_format_nine",
        "sha256": {k: sha256(file.read_bytes()).hexdigest() for k, file in files.items()},
        "PG-99": dict(invalid=CHANGES, attempts=2, empty_typmod_mutations=9,
                      zones=["UTC", "Asia/Ho_Chi_Minh"], max_square="99999999999800000000.0001"),
        "CACHE-99": dict(physical=[[before[0], 4], [replaced[0], 4], [replaced[0], 6]], generic=4, custom=0),
        "LIFE-99": dict(reader=reader, events=events, nowait_sqlstate="55P03",
                        locked=["orders", "payments"], row_cap=1000, overflow=1001),
        "SNAP-99": dict(stale_epoch_rejected=True, cross_format_rejected=True, rollback=8),
        "sessions_after": 0,
    }
    if json.dumps(raw, sort_keys=True, allow_nan=False) != json.dumps(expected, sort_keys=True):
        raise ValueError("PG-99 evidence or event order mismatch")


def mutations(path, sha=None):
    """Prove the offline checker rejects missing and out-of-order releases."""
    verify(path, sha)
    with tempfile.TemporaryDirectory() as tmp:
        bad = Path(tmp) / "corrupt.json"
        for kind in ("missing", "duplicate", "early", "hash", "permission"):
            raw = json.loads(Path(path).read_text())
            events = raw["LIFE-99"]["events"]
            index = events.index("CLEANED")
            if kind == "missing":
                events.pop(index)
            elif kind == "duplicate":
                events.insert(index, "CLEANED")
            elif kind == "early":
                events[index:index + 2] = ["BEGIN", "CLEANED"]
            elif kind == "hash":
                raw["sha256"]["lifecycle"] = "0" * 64
            else:
                raw["PG-99"]["invalid"].remove("write")
            bad.write_text(json.dumps(raw))
            try:
                verify(bad, sha)
            except ValueError:
                continue
            raise AssertionError("accepted corrupt evidence: " + kind)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--sha")
    parser.add_argument("--mutations", action="store_true")
    args = parser.parse_args()
    (mutations if args.mutations else verify)(args.report, args.sha)
    print("PASS PG-99 CACHE-99 LIFE-99 SNAP-99")
