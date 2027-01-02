#!/usr/bin/env python3
"""One unscored comparison of statement reuse, excluding warmup and setup."""
import argparse
from pathlib import Path
import secrets
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tests"))
import g7_diagnose as diag
from g5_load import DOTNET, certs, fixture, hashes, require, save
from g81_checks import revision


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("baseline", "candidate", "out"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    require(not args.out.exists(), "output exists")
    binaries = dict(baseline=args.baseline, candidate=args.candidate, client=DOTNET)
    locked = hashes(binaries)
    require(locked["baseline"] != locked["candidate"], "need different binaries")
    config = ("reg", 10, 256)
    report = dict(revision=revision(), sha256=locked, scored=False, warmup_s=3, duration_s=8)
    with tempfile.TemporaryDirectory() as tmp, diag.postgres() as (cid, pg), diag.monitor(cid) as observer:
        folder = Path(tmp)
        creds = certs(folder) | dict(POSQL_USER="lab", POSQL_PASSWORD=secrets.token_hex(24))
        fixture(cid, 256)
        for name in ("baseline", "candidate"):
            reuse = {rows: dict(hits=0, prepares=0) for rows in (1, 256)}
            trial = diag.measure(observer, pg, creds, folder, binaries[name], config,
                                 warmup=report["warmup_s"], duration=report["duration_s"], reuse=reuse)
            require(all(sum(counts.values()) == trial["n"] for counts in reuse.values()),
                    "incomplete SQL statement counts")
            report[name] = dict(trial, reuse=reuse)
            print(name, reuse, flush=True)
    require(hashes(binaries) == locked and revision() == report["revision"], "input changed")
    save(args.out, report)


if __name__ == "__main__":
    main()
