#!/usr/bin/env python3
"""G8.1 exact direct SQL fingerprints and disposable TLS PostgreSQL checks."""
import argparse
import hashlib
import math
import os
from pathlib import Path
import re
import subprocess as sp
import tempfile
import time

from g4 import check, connections
from g5_load import fixture, hashes, save
from g7_pg import (PG_DIGEST, PG_SETTINGS, check_page, copy_with_test, git, lab_tls,
                   plan_environment, sales_command, summarize)
from smoke import ROOT, admin, postgres, running

G8 = "b5d09333349d1d09e833607ef3f2cfa738d90a37"
LIMITS_MODULE = Path("crates/posql-postgres/src/sales/limits.rs")
ROWS = 5_000_000
TOPS = (0, 1, 256, 999, 1000, 1001, 1002, 2147483647)
CASES = ("plain", "id", "sort_key", "tail1000", "tail1001", *(f"top{n}" for n in TOPS), "rpc")
TRANSACTIONS = {"tail0": 0, "tail1": 1, "tail999": 999, "tail1000": 1000, "tail1001": 1001,
                "plain": ROWS, "id": ROWS, "sort_key": ROWS, "top1001": 1001,
                "top1002": 1002, "top2147483647": ROWS}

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


def limit_expectation(side, label):
    """Independent literal SQL and cardinality oracle for the fixed fixture."""
    check(side in ("before", "after") and label in CASES, "unexpected LIMIT-81 case")
    sql = 'SELECT customer_id AS "Id", customer_name AS "Name" FROM ONLY public.customers'
    matches = ROWS
    params = []
    if label.startswith("tail"):
        params = ["int4"]
        sql += " WHERE customer_id > $1::integer"
        matches = int(label[4:])
    if label == "sort_key":
        sql += " ORDER BY sort_key ASC NULLS FIRST"
    elif label != "plain":
        sql += " ORDER BY customer_id ASC"
    if label == "rpc":
        sql += " LIMIT $1::integer"
        params, matches = ["int4"], 1000
    elif label.startswith("top") or side == "after":
        limit = int(label[3:]) if label.startswith("top") else 1001
        if side == "after":
            limit = min(limit, 1001)
        sql += f" LIMIT {limit}"
        matches = min(matches, limit)
    return dict(label=label, expected_rows=matches, bind_types=params,
                sql_sha256=hashlib.sha256(sql.encode()).hexdigest(), limited=" LIMIT " in sql)


def records(output, tag):
    return [line.split(tag, 1)[1].split() for line in output.splitlines() if tag in line]


def limit_pages(folder, output, side):
    plans = []
    cases = records(output, "G81PLAN ")
    check([case[0] for case in cases] == list(CASES), "missing or duplicate LIMIT-81 page")
    for label, arity in cases:
        expected = limit_expectation(side, label)
        digest = hashlib.sha256((folder / (label+".sql")).read_bytes()).hexdigest()
        check(expected["sql_sha256"] == digest and len(expected["bind_types"]) == int(arity),
              "unexpected Customers SQL or bind count for " + label)
        summary = summarize(folder, label, expected["expected_rows"],
                            require_limit=expected["limited"], scan_costs=True)
        plans.append(expected | summary)
    return plans


def expected_transactions():
    return [dict(profile=profile, label=label, rows=min(n, 1000),
                 outcome="TOO_LARGE" if n > 1000 else "OK",
                 transaction="ROLLBACK" if n > 1000 else "COMMIT",
                 recovery="new" if n > 1000 else "same")
            for profile in ("customers-v1", "sales-v2") for label, n in TRANSACTIONS.items()]


def transactions(output):
    actual = records(output, "G81TX ")
    expected = expected_transactions()
    check(actual == [[e["profile"], e["label"], str(e["rows"]), e["transaction"]]
                     for e in expected], "unexpected idle PG transaction or row count")
    return expected


def verify_limits(data, overflow, revision, *, require_clean=True):
    """Check stored evidence independently, including the pre-V2 control."""
    for doc in (data, overflow):
        check(doc["revision"] == revision and doc["passed"] is True
              and (not require_clean or doc["dirty"] is False), "wrong or incomplete PG run")
    env = data["environment"]
    check(data["customers"] == ROWS and data["baseline"] == G8 and env["digest"] == PG_DIGEST
          and PG_SETTINGS.items() <= env["settings"].items(), "unexpected 5M fixture or baseline")
    for side in ("before", "after"):
        result = data[side]
        check(result["sessions_after"] == result["locks_after"] == 0 and result["tls"] is True
              and math.isfinite(result["cleanup_ms"]) and 0 <= result["cleanup_ms"] <= 5000,
              "unclean LIMIT-81 session")
        check([p["label"] for p in result["explain"]] == list(CASES), "wrong LIMIT-81 cases")
        for page in result["explain"]:
            expected = limit_expectation(side, page["label"])
            check(all(page[k] == v for k, v in expected.items()), "wrong plan for " + page["label"])
            check_page(page, expected["expected_rows"], limited=expected["limited"], scan_costs=True)
    check(overflow["transactions"] == expected_transactions(), "missing overflow transaction")
    return True


def customers_5m(cid):
    fixture(cid, ROWS)
    details = admin(cid, """
        SELECT count(*) = 1 AND bool_and(indisprimary AND indisvalid AND indnkeyatts=1
            AND indoption[0]=0 AND amname='btree')
        FROM pg_index i JOIN pg_class c ON i.indexrelid=c.oid JOIN pg_am m ON c.relam=m.oid
        WHERE indrelid='public.customers'::regclass;
        SET ROLE posql_reader;
        SELECT count(*), min(customer_id), max(customer_id) FROM ONLY public.customers;
        SELECT customer_id, customer_name, sort_key FROM ONLY public.customers
            WHERE customer_id <= 3 ORDER BY customer_id;
    """).splitlines()
    check(details == ["t", f"{ROWS}|1|{ROWS}", "1||", "2|Huế|2", "3|Đà Nẵng|1"],
          "expected Customers with one primary index and the exact fixture")


def run_limits(out, baseline_target=None):
    paths = [out / "limits.json", out / "overflow.json"]
    check(not any(p.exists() for p in paths), "choose fresh paths for LIMIT-81")
    revision = git(ROOT, "rev-parse", "HEAD")
    common = dict(revision=revision, dirty=bool(git(ROOT, "status", "--porcelain")), passed=False)
    report, overflow = dict(**common, baseline=G8, customers=ROWS), common.copy()
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        root = Path(tmp)
        control = root / "g8"
        report["test_patch_sha256"] = copy_with_test(ROOT, control, G8, LIMITS_MODULE)
        target = (baseline_target or root / "target").resolve()
        check(target != Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")).resolve()
              and not target.is_relative_to(ROOT), "use a separate G8 build directory")
        pg.update(lab_tls(cid, root))
        customers_5m(cid)
        report["environment"] = plan_environment(cid, customers_only=True)
        try:
            for side, source in (("before", control), ("after", ROOT)):
                folder = root / side
                folder.mkdir()
                env = pg | dict(POSQL_G7_EXPLAIN=str(folder), POSQL_G81_SIDE=side)
                if side == "before":
                    env.update(CARGO_TARGET_DIR=str(target), CARGO_PROFILE_DEV_DEBUG="0",
                               CARGO_INCREMENTAL="0")
                cmd = sales_command(source, "limits::postgres_customer_limits")
                with running(cmd, env) as process:
                    output, _ = process.communicate(timeout=300)
                    check(process.returncode == 0 and "1 passed" in output,
                          "LIMIT-81 test failed or skipped on " + side)
                start = time.monotonic()
                connections(cid, 0, seconds=5)
                check(admin(cid, """SELECT count(*) FROM pg_locks
                    WHERE relation='public.customers'::regclass AND mode='AccessShareLock'
                """) == "0", "reader kept a Customers lock")
                cleanup = (time.monotonic()-start)*1000
                check(plan_environment(cid, customers_only=True) == report["environment"],
                      "PG environment changed")
                report[side] = dict(explain=limit_pages(folder, output, side), sessions_after=0,
                                    locks_after=0, cleanup_ms=cleanup, tls=True)
                if side == "after":
                    overflow.update(transactions=transactions(output), scope="executor")
            verify_limits(report | {"passed": True}, overflow | {"passed": True},
                          revision, require_clean=False)
            report["passed"] = overflow["passed"] = True
        finally:
            save(paths[0], report)
            save(paths[1], overflow)
    print("PASS LIMIT-81 G8 and candidate on 5M Customers, 22 TLS transactions, rollback and cleanup")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path, help="plans directory")
    parser.add_argument("--direct-only", action="store_true")
    parser.add_argument("--pg-load", type=Path)
    parser.add_argument("--sales-load", type=Path)
    parser.add_argument("--baseline-target", type=Path, help="separate reusable G8 Cargo target")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    if args.direct_only:
        if not args.pg_load or not args.sales_load or args.baseline_target:
            parser.error("--direct-only expects --pg-load and --sales-load")
        direct(args.out / "direct-sql.json", dict(pg_load=args.pg_load, sales_load=args.sales_load))
    else:
        if args.pg_load or args.sales_load:
            parser.error("binary options require --direct-only")
        run_limits(args.out, args.baseline_target)
