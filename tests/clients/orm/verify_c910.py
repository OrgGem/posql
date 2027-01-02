#!/usr/bin/env python3
"""Verify PG-910 evidence and reject altered checkpoints, array OIDs or NULL semantics."""
import argparse
from pathlib import Path

import verify_c99


def verify(path, sha=None):
    verify_c99.check(path, sha, "910")


def mutations(path, sha=None):
    verify_c99.mutations(path, sha, "910")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--sha")
    parser.add_argument("--mutations", "--negative", action="store_true")
    args = parser.parse_args()
    (mutations if args.mutations else verify)(args.report, args.sha)
    print("PASS PG-910 CACHE-910 LIFE-910 SNAP-910")
