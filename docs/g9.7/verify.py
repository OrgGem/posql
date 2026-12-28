#!/usr/bin/env python3
"""Offline replay of the frozen G9.7 evidence. No network or installed drivers required."""
import argparse
from functools import cache
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

if not __debug__:
    raise RuntimeError("verification requires assertions enabled")

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
REV = "226528c7160b77ceb41da6c3e57de531cf5cb4db"
PLAN = "5c7e8befebb7f5c84fac0aeda1c601156a644f39"
GATEWAY = "f0eeddce5ad76d11e18d1ca7bd681eb51a72923f6c7a4f097e0c59a93d787665"
LAB = "633c79e844f96c2339371b0be867e79596f7d7cb1ac0b42b08fe1d1072b17b60"
BASE = "886f10f4a4607d20cae90280d54db5448d52c3dea535b8f1ea8964a0b67469d6"
HERE = ROOT / "docs/evidence/g9" / REV[:7] / "g9.7"
MANIFEST = "2fe214857dbbceac29efab61936cfa7ffba7866c39a0353a0fb6a746ca16bbdd"


def unique(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("duplicate JSON key")
    return obj


@cache
def read(key):
    return json.loads((HERE / (key + ".json")).read_bytes(), object_pairs_hook=unique)


def digest(path):
    assert path.is_file() and path.resolve() == path
    return sha256(path.read_bytes()).hexdigest()


def inventory():
    assert digest(HERE / "manifest.json") == MANIFEST
    doc = read("manifest")
    assert (doc["revision"], doc["plan"], doc["release"], doc["observer"], doc["baseline"]) == (
        REV, PLAN, GATEWAY, LAB, BASE)
    assert doc["staging"] == "open" and doc["perf08"] == "deferred"
    assert doc["client"] == read("matrix96")["sha256"]["client"]
    reports = {p.relative_to(HERE).as_posix(): digest(p) for p in HERE.rglob("*")
               if p.is_file() and p != HERE / "manifest.json"}
    assert reports == doc["reports"], "missing, extra or changed report"
    for name, expected in doc["sources"].items():
        path = ROOT / name
        assert path.is_relative_to(ROOT) and digest(path) == expected, name


def features():
    checks = json.loads((HERE.parent / "regression/checks.json").read_bytes(), object_pairs_hook=unique)["checks"]
    plain = checks["rust"][-1]
    assert len(plain["passed"]) == 353 and checks["python"][-1]["passed"] == 77
    extra = {"orm_lab::compares_all_wire_names_types_lengths_and_values_without_coercion",
             "orm_lab::role_mismatch_fails_even_with_equal_bind_values",
             "paging_lab::compare_each_wire_name_and_slot_even_when_values_match"}
    full = read("features")
    assert full["revision"] == REV and full["passed"] == sorted(set(plain["passed"]) | extra)
    assert len(full["passed"]) == 356 and full["failed"] == 0
    ignored = {name.split("::")[-1] for name in full["ignored"]}
    assert len(ignored) == 14 and ignored == set(plain["ignored"]) | {
        "postgres_format_" + name for name in ("two", "three", "four", "five", "six", "seven")}
    assert full["commands"] == [
        "cargo fmt --all --check",
        "cargo clippy --locked --workspace --all-targets --all-features -- -D warnings",
        "cargo test --locked --workspace --all-targets --all-features",
        "cargo test --locked --workspace --doc --all-features"]
    assert all(re.fullmatch("[a-f0-9]{64}", h) for h in full["log_sha256"].values())
    print("PASS Rust 353 default / 356 all features, 14 separately exercised, Python 77")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence-only", action="store_true", help="check the records including recorded failures")
    args = parser.parse_args()
    import verify_history97
    inventory()
    lock = verify_history97.check(ROOT, HERE, REV)
    assert lock["sha256"]["g8"] == GATEWAY
    assert read("rpc96")["sha256"]["gateway"] == LAB
    features()
    print("REG-97 51/53 steps, unsealed. PASS v1–v6 applications")
    sys.path.insert(0, str(ROOT / "tests/clients/orm"))
    import verify_apps97
    import rejections
    verify_apps97.check(HERE, REV, GATEWAY, BASE, LAB, lock["images"], read)
    verify_apps97.identical(read("summary97"), verify_apps97.summarize(read), "case or link summary")
    assert read("rejections")["revision"] == REV and read("rejections")["sha256"]["gateway"] == GATEWAY
    rejections.verify(read("rejections"))
    print("PASS G9.7 application evidence", REV, "two images x seven formats. PERF-08 deferred, staging open.")
    if not args.evidence_only:
        raise SystemExit("REG-97 remains open: LOAD-01 default and ci exceeded 10 ms")


if __name__ == "__main__":
    main()
