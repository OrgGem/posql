#!/usr/bin/env python3
"""Exercise the format 5 reader using disposable PostgreSQL and a private CA."""
import argparse
import os
from pathlib import Path
import select
import tempfile

import fixture95 as fx
from g91 import ROOT, g4, g7_lab, hashes, save
from smoke import admin, monitor, postgres, running

TEST = "catalog_lab::scoped::postgres_format_five"


def exercise(cid, pg):
    cmd = ["cargo", "test", "--locked", "--manifest-path", ROOT / "Cargo.toml",
           "-p", "posql-postgres", "--features", "catalog-lab", "--lib", TEST,
           "--", "--ignored", "--exact", "--nocapture", "--test-threads=1"]
    with monitor(cid) as owner, running(cmd, pg) as process:
        def change(step, sql):
            marker = f"G95PG {step}\n".encode()
            data = b""
            while marker not in data:
                if not select.select([process.stdout], [], [], 180)[0]:
                    raise RuntimeError("Rust TLS lab timed out before " + step)
                chunk = os.read(process.stdout.fileno(), 4096)
                if not chunk:
                    raise RuntimeError("Rust TLS lab stopped before " + step)
                data += chunk
            g4.eventually(lambda: owner("""
                SELECT count(*)=1 AND bool_and(ssl AND state='idle' AND xact_start IS NULL
                    AND NOT EXISTS (SELECT 1 FROM pg_locks l WHERE l.pid=a.pid))
                FROM pg_stat_activity a JOIN pg_stat_ssl USING(pid)
                WHERE usename='posql_reader';
            """) == "t", "expected one idle TLS reader without transaction or locks")
            if sql:
                g4.check(owner(f"BEGIN; SET LOCAL lock_timeout='2s'; {sql}; COMMIT; SELECT 1;") == "1",
                         "fixture change failed")
            g4.send(process, step)

        change("done", None)
        g4.check(process.wait(timeout=15) == 0, "Rust TLS lab failed")
    g4.connections(cid, 0)


def run(describe):
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, *_ = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid)
        exercise(cid, pg | {"G95_DESCRIBE": str(int(describe))})
        print("PASS PG-95 Rust reader RowDescription and probe")
        return {
            "version": admin(cid, "SHOW server_version"), "tls": True, "sessions_after": 0, "rust": TEST,
            "sha256": hashes(dict(runner=Path(__file__), fixture=Path(fx.__file__), ddl=fx.DDL, cases=fx.CASES,
                                  rust=ROOT / "crates/posql-postgres/src/catalog_lab/scoped.rs",
                                  catalog=fx.CATALOG)),
            "RowDescription": dict(rows=[[0, 5], [0, 4], [0, 3]], oid=23, typmod=-1,
                                   base=["orders.1", "shipments.2"], no_origin=["scalar", "count", "max"]),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--describe", action="store_true", help="S0 metadata and reader checks only")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = run(args.describe)
    if args.out:
        save(args.out, report)
