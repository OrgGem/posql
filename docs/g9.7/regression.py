#!/usr/bin/env python3
"""Schedule both LOAD-01 checks last. Preserve G8.1 commands, history and failure behavior."""
import argparse
from pathlib import Path
import sys

sys.path.insert(0, str(Path.cwd() / "tests"))
import g81_checks as suite


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("out", "logs", "g4", "g5", "g6", "g7", "g8", "old", "g7src", "g7target", "g8target"):
        parser.add_argument("--" + key, type=Path, required=True)
    parser.add_argument("--ca", default="/etc/ssl/certs/ca-certificates.crt")
    parser.add_argument("--resume", action="store_true")
    parser.add_argument("--ci-first", action="store_true",
                        help="run ci before default if default failed on an earlier attempt")
    args = parser.parse_args()
    tail = ("ci", "default") if args.ci_first else ("default", "ci")
    original = list(suite.checks())
    order = {name: i for i, name in enumerate(tail, 1)}
    schedule = sorted(original, key=lambda pair: order.get(pair[0], 0))
    if len(schedule) != 53 or sorted(original) != sorted(schedule) or tuple(k for k, _ in schedule[-2:]) != tail:
        raise RuntimeError("the G9.7 inventory changed")
    suite.checks = lambda: iter(schedule)
    suite.run(args)


if __name__ == "__main__":
    main()
