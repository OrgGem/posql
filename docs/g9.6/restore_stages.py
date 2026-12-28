"""Recreate the detached lab merges from a complete clone. Never update a ref or checkout."""
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
EVIDENCE = ROOT / "docs/evidence/g9/b33ee2c/g9.6"
DIGEST = "e25fddb6c247cfc0b5fc212e9abeb365a4fec1ffd544c692946bec90dc86a12c"


def git(*args, data=None):
    return subprocess.check_output(["git", *args], cwd=ROOT, input=data).decode().strip()


def restore():
    raw = (EVIDENCE / "development/merges.json").read_bytes()
    if hashlib.sha256(raw).hexdigest() != DIGEST:
        raise ValueError("changed lab merge inventory")
    for record in json.loads(raw):
        commit = record["raw"].encode()
        expected = record["revision"]
        tree, left, right = (line.split()[1] for line in record["raw"].splitlines()[:3])
        # This also reproduces the intermediate PG merge between S0 and S1.
        if git("merge-tree", "--write-tree", left, right) != tree:
            raise ValueError(f"different merge tree at {expected}")
        args = ("hash-object", "-t", "commit", "--stdin")
        if git(*args, data=commit) != expected:
            raise ValueError("altered Git commit")
        if git(*args, "-w", data=commit) != expected:
            raise ValueError("commit could not be written")
    for step in json.loads((EVIDENCE / "steps.json").read_text()):
        ref = step["revision"]
        if git("rev-parse", "--verify", "--end-of-options", ref+"^{tree}") != step["tree"]:
            raise ValueError(f"tree mismatch at {ref}")
        print("S" + str(step["stage"]), ref)


if __name__ == "__main__":
    restore()
