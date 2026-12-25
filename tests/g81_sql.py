#!/usr/bin/env python3
"""PROOF-81. Check the compiler's fixed lab requests before running a load series."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess


ROOT = Path(__file__).resolve().parents[1]
G8 = "b5d09333349d1d09e833607ef3f2cfa738d90a37"
CUSTOMERS, SALES = "customers-v1", "sales-v2"

# Independent PostgreSQL expectations. Whitespace is significant. The direct
# benchmark's JOINs have different spacing and get their own fingerprints.
READ = b'SELECT customer_id AS "Id", customer_name AS "Name" FROM ONLY public.customers'
ORDER = b' ORDER BY customer_id ASC'
FIRST = READ + ORDER + b' LIMIT $1::integer'
NEXT = READ + b' WHERE customer_id > $2::integer' + ORDER + b' LIMIT $1::integer'
JOIN = b' FROM ONLY public.customers AS c INNER JOIN ONLY public.orders AS o ON c.customer_id = o.customer_id'
COUNT = b'SELECT count(*)::integer AS "Total"' + JOIN
PAGE = (b'SELECT o.order_id AS "OrderId", c.customer_id AS "CustomerId", c.customer_name AS "Name", '
        b'COALESCE(c.sort_key, 0) AS "RankKey", o.is_paid AS "Paid"' + JOIN)
PAGE_END = b' ORDER BY o.order_id ASC LIMIT $1::integer'


def expected(revision):
    large = READ + ORDER + (b'' if revision == G8 else b' LIMIT 1001')
    return {
        # profile, source, positional names, exact PostgreSQL text
        "small": (CUSTOMERS, "NoTable", [], b'SELECT 1 AS "Value"'),
        "large": (CUSTOMERS, "Customers", [], large),
        "first": (CUSTOMERS, "Customers", ["@take"], FIRST),
        "next": (CUSTOMERS, "Customers", ["@take", "@last"], NEXT),
        "compat_first": (SALES, "Customers", ["@take"], FIRST),
        "compat_next": (SALES, "Customers", ["@take", "@last"], NEXT),
        "J1": (SALES, "CustomersOrders", ["@take"], PAGE + PAGE_END),
        "J2": (SALES, "CustomersOrders", ["@take", "@after"],
               PAGE + b' WHERE o.order_id > $2::integer' + PAGE_END),
        "K1": (SALES, "CustomersOrders", [], COUNT),
        "K2": (SALES, "CustomersOrders", ["@after"], COUNT + b' WHERE o.order_id > $1::integer'),
    }


def parse_samples(raw):
    """Consume only the exporter framing. Never strip or normalize SQL bytes."""
    if not raw.endswith(b"\n"):
        raise ValueError("incomplete compiler export")
    samples = {}
    for line in raw[:-1].split(b"\n"):
        label, profile, mapping, source, names, sql = line.split(b"\t")
        key = label.decode("ascii")
        if key in samples:
            raise ValueError("repeated compiler sample")
        binds = names.decode("ascii").split(",") if names else []
        # QueryPlan.params contains only Option<i32> in both profiles.
        samples[key] = dict(profile=profile.decode("ascii"), mapping=mapping.decode("ascii"),
                            source=source.decode("ascii"), bind_names=binds,
                            bind_types=["int4"] * len(binds), bytes=len(sql), sha256=sha256(sql).hexdigest())
    return samples


def verify_compiler(report, revision, binary_sha256):
    """Match a trusted source revision and binary hash, then check each compiled plan."""
    if (not isinstance(report, dict) or set(report) != {"revision", "sha256", "samples"}
            or not isinstance(revision, str) or not re.fullmatch("[0-9a-f]{40}", revision)
            or not isinstance(binary_sha256, str) or not re.fullmatch("[0-9a-f]{64}", binary_sha256)
            or report["revision"] != revision or report["sha256"] != binary_sha256):
        raise ValueError("unexpected compiler revision or binary")
    samples, cases = report["samples"], expected(revision)
    if not isinstance(samples, dict) or samples.keys() != cases.keys():
        raise ValueError("missing or unexpected compiler samples")
    for key, (profile, source, names, sql) in cases.items():
        reference = dict(profile=profile, mapping=SALES if source == "CustomersOrders" else CUSTOMERS,
                         source=source, bind_names=names, bind_types=["int4"] * len(names),
                         bytes=len(sql), sha256=sha256(sql).hexdigest())
        if samples[key] != reference or type(samples[key]["bytes"]) is not int:
            raise ValueError("compiler plan mismatch for " + key)


def collect(binary, checkout):
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=checkout, text=True).strip()

    revision = git("rev-parse", "HEAD")
    if git("status", "--porcelain"):
        raise ValueError("dirty compiler checkout")
    digest = sha256(binary.read_bytes()).hexdigest()
    samples = parse_samples(subprocess.check_output([binary.resolve()]))
    report = dict(revision=revision, sha256=digest, samples=samples)
    verify_compiler(report, git("rev-parse", "HEAD"), sha256(binary.read_bytes()).hexdigest())
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True, help="compiler_sql release example")
    parser.add_argument("--checkout", type=Path, default=ROOT, help="source tree used to build the compiler")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    result = collect(args.binary, args.checkout)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print("PASS PROOF-81 compiler SQL", len(result["samples"]), "samples", result["revision"])
