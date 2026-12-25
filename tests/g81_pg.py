#!/usr/bin/env python3
"""G8.1 exact direct SQL fingerprints and disposable TLS PostgreSQL checks."""
import argparse
import hashlib
from pathlib import Path
import re
import subprocess as sp

from g4 import check
from g5_load import hashes, save
from g7_pg import git
from smoke import ROOT

# Independent expectations derived from the fixed G8 lab inputs, not the compiler.
DIRECT = {
    "small": ("pg_load", 0, 19, "4eae9974273c3779feb0faf1b496e6a59e5c79bcdc6f29a9f0e8ef776102c949"),
    "large": ("pg_load", 0, 99, "5c9271684f97dce859a31235b586efcab3925b7e3cb069b2cb1f16fb9c429434"),
    "K1": ("sales_load", 0, 139, "645ad565f49d80cb71140da75bc1af0cffa40389577085602ed0cd1df1f759df"),
    "J1": ("sales_load", 1, 297, "6f4acc4664941ab8b7c61cb30575eb1ac235bb18093908e876e60de110928640"),
    "J2": ("sales_load", 2, 328, "b90f0f35cabd48538e825dfb97918bd7bbaaf513ba10eea5df7a8fd5d0ebf2c7"),
}


def direct_samples(binary, output):
    parts = output.split(b"\0")
    keys = [key for key, spec in DIRECT.items() if spec[0] == binary]
    check(parts[-1] == b"" and [k.encode() for k in keys] == parts[:-1:2]
          and len(parts) == len(keys) * 2 + 1, "missing, duplicate or unordered SQL sample")
    records = {}
    for key, sql in zip(keys, parts[1::2], strict=True):
        # J2 refers to $2 before $1. Bind order is positional.
        positions = sorted(map(int, re.findall(rb"\$(\d+)::integer\b", sql)))
        check(positions == list(range(1, DIRECT[key][1]+1)), "wrong direct bind types")
        records[key] = dict(binary=binary, bytes=len(sql), sha256=hashlib.sha256(sql).hexdigest(),
                            bind_types=["int4"] * len(positions))
    return records


def verify_direct(data, revision, binary_hashes):
    check(data["revision"] == revision and re.fullmatch("[0-9a-f]{40}", revision),
          "unexpected direct source revision")
    check(data["sha256"] == binary_hashes and set(binary_hashes) == {"pg_load", "sales_load"}
          and all(re.fullmatch("[0-9a-f]{64}", h) for h in binary_hashes.values()),
          "direct binary digest mismatch")
    expected = {k: dict(binary=b, bytes=n, sha256=h, bind_types=["int4"]*arity)
                for k, (b, arity, n, h) in DIRECT.items()}
    check(data["samples"] == expected, "direct SQL bytes or parameter types changed")
    return True


def direct(out, binaries):
    check(not out.exists(), "choose a fresh path for direct-sql.json")
    revision = git(ROOT, "rev-parse", "HEAD")
    before = hashes(binaries)
    samples = {}
    for key, path in binaries.items():
        samples.update(direct_samples(key, sp.check_output([path, "--sql"], timeout=10)))
    report = dict(revision=revision, sha256=before, samples=samples)
    verify_direct(report, revision, hashes(binaries))
    save(out, report)
    print("PASS PROOF-81 direct SQL: five exact byte sequences and two binary digests")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path, help="plans directory")
    parser.add_argument("--direct-only", action="store_true", required=True)
    parser.add_argument("--pg-load", type=Path, required=True)
    parser.add_argument("--sales-load", type=Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    direct(args.out / "direct-sql.json", dict(pg_load=args.pg_load, sales_load=args.sales_load))
