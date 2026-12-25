#!/usr/bin/env python3
"""Unscored screening of the three workloads which missed PERF-08 on G8."""
import argparse
from contextlib import redirect_stdout
import json
from pathlib import Path
import sys

import g8_load as perf
from g5_load import exact, hashes, require, save

PLAN = "d601ffd30f1efee84bd48c2fef3efdb4b839f529"
TARGETS = {("customers", 1000, 1), ("sales", 256, 1), ("sales", 256, 10)}


def schedule(work):
    require(work in ("customers", "sales"), "unknown screen")
    for index, step in enumerate(perf.schedule("perf", (work,)), 1):
        if step["calibration"] or (work, step["rows"], step["clients"]) in TARGETS:
            yield dict(step, source_index=index)


def evaluate(work, rows):
    steps = list(schedule(work))
    require(len(steps) == len(rows), "partial screen")
    for row, step in zip(rows, steps):
        perf.validate("perf", step, row)
    require(perf.calibrated(rows[:6]), "unstable G7/G7")
    pairs = []
    for i in range(6, len(rows), 2):
        r, t = perf.ratios(*rows[i:i+2])
        step = steps[i]
        pairs.append(dict(rows=step["rows"], clients=step["clients"], trial=step["trial"],
                          first=step["path"], source_index=step["source_index"],
                          p95=float(r), rate=float(t), passed=r <= exact(1.1) and t >= exact(.9)))
    return dict(scored=False, passed=all(pair["passed"] for pair in pairs), pairs=pairs,
                criteria=PLAN, workload=work, paths=len(steps))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--g7", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--workload", choices=("customers", "sales"), required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=False)
    args.mode = "perf"
    progress = perf.Progress(args.out, "perf", (args.workload,))
    progress.steps = list(schedule(args.workload))
    progress.mode = "screen"
    progress.update("setup", 75)
    save(args.out/"screen.json", dict(scored=False, criteria=PLAN,
                                      tool_sha256=hashes({"g81_diagnose.py": Path(__file__)})))
    rows = []
    try:
        with redirect_stdout(sys.stderr):
            perf.run(args, progress, rows)
        result = evaluate(args.workload, rows)
    except BaseException as exc:
        progress.update("error")
        save(args.out/"result.json", dict(passed=False, scored=False,
                                          error=type(exc).__name__, completed=len(rows)))
        raise
    save(args.out/"result.json", result)
    progress.update("passed" if result["passed"] else "rejected")
    print(json.dumps(result, allow_nan=False))
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
