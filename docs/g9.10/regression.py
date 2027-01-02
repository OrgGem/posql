#!/usr/bin/env python3
"""Run the original 53 steps. Pause before timing-sensitive checks, keep every failure."""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path.cwd() / "tests"))
import g81_checks as suite


class Incomplete(Exception):
    """Do not let the original runner seal coverage after a partial run."""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("out", "logs", "g4", "g5", "g6", "g7", "g8", "old", "g7src", "g7target", "g8target"):
        parser.add_argument("--" + key, type=Path, required=True)
    parser.add_argument("--ca", default="/etc/ssl/certs/ca-certificates.crt")
    parser.add_argument("--prepare", action="store_true", help="stop before g5-lab and isolated jobs")
    parser.add_argument("--resume", action="store_true", help="continue, preserving all prior outcomes")
    args = parser.parse_args()
    original = dict(suite.checks())
    steps = {name:cmd for name,cmd in original.items() if name not in ("ci","default")}
    steps.update((name,original[name]) for name in ("ci","default"))
    if steps!=original or len(steps)!=53:
        raise RuntimeError("inventory changed")
    history = args.out/"checks.json"
    if history.exists() and not args.resume:
        raise RuntimeError("need a new folder or --resume")

    def failures():
        if not history.exists():
            return set()
        checks = json.loads(history.read_text())["checks"]
        if not set(checks) <= set(steps) or any(a[-1]["exit"] is None for a in checks.values()):
            raise RuntimeError("interrupted or unexpected check, inspect original log")
        return {k for k, attempts in checks.items() if attempts[-1]["exit"] != 0}

    # Never silently retry a failed timing sample. Resume only independent jobs.
    while True:
        blocked = failures()

        def selected():
            for name,command in steps.items():
                if name == "g5-lab" and args.prepare:
                    raise Incomplete
                if name not in blocked:
                    yield name,command
            if blocked:
                raise Incomplete

        suite.checks = selected
        try:
            suite.run(args)
            return
        except Incomplete:
            if blocked:
                raise SystemExit("REG-910 remains open for " + ", ".join(sorted(blocked)))
            print("Prepared. Resume on the same SHA with the lab isolated.")
            return
        except RuntimeError:
            fresh = failures() - blocked
            if not fresh or not fresh <= {"g5-lab", "g8-quick", "g8-lab", "g81-lab", "quick", "ci", "default"}:
                raise
            print("Preserving failure and continuing independent steps", sorted(fresh), flush=True)
            args.resume = True


if __name__ == "__main__":
    main()
