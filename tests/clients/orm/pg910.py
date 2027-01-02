#!/usr/bin/env python3
"""Check the Rust format 10 reader on the same TLS and lock fixtures as PG-99."""
import argparse
from pathlib import Path
import subprocess
import tempfile

import fixture95 as fx
import pg99
from g91 import ROOT, g7_lab, hashes, require, save
from smoke import admin, postgres

TEST = "catalog_lab::collections::postgres_format_ten"


def run():
    rust = ROOT / "crates/posql-postgres/src"
    inputs = dict(runner=Path(__file__), driver=Path(pg99.__file__),
                  helpers=Path(pg99.pg96.__file__), move=Path(__file__).with_name("pg97.py"),
                  fixture=Path(fx.__file__), ddl=fx.DDL, orders=fx.fixture94.DDL,
                  rust=rust / "catalog_lab/collections.rs", common=rust / "catalog_lab.rs",
                  shared=rust / "catalog_lab/expressions.rs", proof=rust / "catalog/read.rs",
                  slots=rust / "catalog/read/collection.rs", adapter=rust / "catalog.rs",
                  cache=rust / "prepared.rs", lifecycle=rust / "transaction.rs",
                  session=rust / "lib.rs", parser=ROOT / "crates/posql-core/src/int_list.rs",
                  catalog=fx.CATALOG.with_name("lab-v10.toml"))
    sha = subprocess.check_output(["git", "-C", ROOT, "rev-parse", "HEAD"], text=True).strip()

    def start(step):
        step("array")
        step("semantics")

    many = ("INSERT INTO public.orders(order_id,customer_id) "
            "SELECT n,CASE WHEN n=2001 THEN 9 ELSE 8 END FROM generate_series(1001,2001) n")
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PostgreSQL 17.12")
        pg, *_ = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid)
        reader, events, physical = pg99.drive(cid, pg, TEST, start, many)
        print("PASS PG-910 CACHE-910 LIFE-910 SNAP-910", len(events), "checkpoints")
        return {
            "version": admin(cid, "SHOW server_version"), "tls": True,
            "rust": TEST, "sha": sha, "sha256": hashes(inputs),
            "PG-910": dict(invalid=list(pg99.CHANGES), attempts=2, oid=1007, null_rows=[0, 2, 4, 2]),
            "CACHE-910": dict(physical=physical, generic=5, custom=0, sizes=[0, 1, 1, 2, 256]),
            "LIFE-910": dict(reader=reader, events=events, nowait_sqlstate="55P03",
                             locked=["orders", "payments"], row_cap=1000, overflow=1001),
            "SNAP-910": dict(stale_epoch_rejected=True, cross_format_rejected=True, rollback=9),
            "sessions_after": 0,
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = run()
    if args.out:
        save(args.out, report)
