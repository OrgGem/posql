#!/usr/bin/env python3
"""Sequential G8.1 load groups, with an atomic, cross-group progress report."""
import argparse
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import time

import g4
import g6_load
import g7_load
import g8_load
from g5_load import RELEASE, ROOT, hashes, iso, require, save
from g8_verify import check_run, read
from load import DOTNET


def groups():
    for prefix, mod, modes in (("legacy/", g6_load, ("calibrate", "reg", "pages")),
                               ("", g7_load, ("calibrate", "compat", "sales"))):
        for mode in modes:
            name = prefix + ("calibration" if mode == "calibrate" else mode)
            args = [mode] if mode == "calibrate" else [mode, "--calibration", prefix+"calibration"]
            yield name, mod, args, len(list(mod.schedule(mode))), sum(mod.PROFILES[mode][:2])
    for work in g8_load.WORKLOADS:
        count = len(list(g8_load.schedule("perf", (work,))))
        yield "perf/"+work, g8_load, ["perf", "--workload", work], count, sum(g8_load.PROFILES["perf"])


def pin_binaries(args):
    return hashes({"g5": args.g5, "g6": args.g6, "g7": args.g7, "g8": RELEASE/"posql-server",
                   "client": DOTNET, "debug": g4.PROBE[1], "pg_load": RELEASE/"examples/pg_load",
                   "sales_load": RELEASE/"examples/sales_load",
                   "compiler_sql": RELEASE/"examples/compiler_sql"})


def group_digest(module, mode, files):
    if module is g6_load:
        candidate = "g5" if mode == "calibrate" else "g8"
        return dict(g5=files["g5"], g6=files[candidate], direct=files["pg_load"], client=files["client"])
    if module is g7_load:
        return dict(g6=files["g6"], g7=files["g8"], direct=files["sales_load"], client=files["client"])
    return {key: files[key] for key in ("g7", "g8", "client")}


def update(root, group, status, start, reason=None):
    preceding = 0
    remaining = 0
    found = False
    for name, _, _, count, duration in groups():
        if group == name:
            found = True
            remaining += max(0, count-status["completed"]-1)*duration
            remaining += status.get("remaining_step_s", 0)
        elif found:
            remaining += count*duration
        else:
            preceding += count
    require(found, "unknown load group")
    doc = dict(group=group, updated_utc=iso(), total=207, completed=preceding+status["completed"],
               group_completed=status["completed"], group_total=status["total"],
               current=status.get("current", {}), phase=status["phase"], reason=reason,
               elapsed_s=round(time.monotonic()-start, 1), remaining_s=round(remaining),
               estimated_end_utc=iso(time.time()+remaining) if not reason else None)
    save(root/"progress.json", doc)


def unstable(folder, mode):
    # A failed *comparison* is final. Only a failed six-path A/A is eligible
    # to be archived and re-calibrated before any comparison has started.
    rows = [json.loads(line) for line in (folder/"trials.jsonl").read_text().splitlines()]
    if len(rows) != 6:
        return False
    if mode == "calibrate":
        return read(folder, "progress.json")["phase"] == "rejected"
    if mode != "perf":
        return False
    return all(r["calibration"] for r in rows) and not g8_load.calibrated(rows)


def run(args):
    root = args.out.resolve()
    root.mkdir(parents=True, exist_ok=True)
    start = time.monotonic()
    revision = sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    binaries = pin_binaries(args)
    # Defer the import so the replay CLI can also enumerate the same schedule.
    from g81_verify import preflight
    lock, _ = preflight(root)
    require((lock["revision"], lock["criteria"], lock["sha256"]) == (revision, g8_load.CRITERIA, binaries),
            "expected sealed candidate, plan and release binaries")
    require(lock["cpu_affinity"] == sorted(os.sched_getaffinity(0))
            and lock["pg_same_affinity"] == (os.environ.get("POSQL_LAB_PIN_PG") == "1"),
            "CPU placement changed")
    paths = {g6_load: ("--g5", args.g5), g7_load: ("--g6", args.g6), g8_load: ("--g7", args.g7)}
    failed = []
    for group, module, options, count, _ in groups():
        folder = root/group
        if args.resume and (folder/"result.json").is_file():
            digest = group_digest(module, options[0], binaries)
            extra = (options[-1],) if module is g8_load else None
            _, _, decision = check_run(folder, module, options[0], revision, digest, extra)
            if not decision["passed"]:
                require(options[0] != "calibrate", "unstable calibration must be preserved separately")
                failed.append(group)
            print("REUSED complete group", group, flush=True)
            continue
        require(not folder.exists(), f"{group} already has data, refusing to replace")
        if "--calibration" in options:
            options[-1] = root/options[-1]
        cmd = [sys.executable, "-u", module.__file__, *options, *paths[module], "--out", folder]
        for attempt in range(1, args.calibrations+1):
            require(pin_binaries(args) == binaries, "binary changed")
            require(not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT)
                    and sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip() == revision,
                    "source changed")
            state = dict(total=count, completed=0, phase="setup")
            update(root, group, state, start)
            print(f"START {group} {iso()}", flush=True)
            with sp.Popen(cmd, cwd=ROOT, stdout=sp.DEVNULL) as process:
                try:
                    while process.poll() is None:
                        if (folder/"progress.json").exists():
                            latest = read(folder, "progress.json")
                            if latest != state:
                                state = latest
                                update(root, group, state, start)
                        time.sleep(1)
                except BaseException:
                    if process.poll() is None:
                        process.terminate()
                    update(root, group, state, start, "interrupted")
                    raise
            state = read(folder, "progress.json")
            update(root, group, state, start, None if process.returncode == 0 else state["phase"])
            if process.returncode == 0:
                break
            if process.returncode == 1 and (folder/"trials.jsonl").exists() and unstable(folder, options[0]):
                if attempt == args.calibrations:
                    raise RuntimeError(f"unstable control {group}")
                archive = root/"interrupted"/group/str(time.time_ns())
                archive.parent.mkdir(parents=True, exist_ok=True)
                folder.rename(archive)
                print(f"Unstable A/A preserved in {archive}, pausing for 30 seconds", flush=True)
                time.sleep(30)
                continue
            require(state["phase"] == "rejected" and state["completed"] == count,
                    f"{group} incomplete, see group log")
            failed.append(group)
            break
        print(f"FINISH {group} {state['phase']} {iso()}", flush=True)
    require(pin_binaries(args) == binaries, "changed release binaries")
    if failed:
        status = read(root, "progress.json")
        status.update(phase="rejected", reason=", ".join(failed), estimated_end_utc=None)
        save(root/"progress.json", status)
    return int(bool(failed))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("series", choices=("all",), help="entire 207-path campaign")
    for version in (5, 6, 7):
        parser.add_argument(f"--g{version}", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--resume", action="store_true", help="replay and preserve completed groups")
    parser.add_argument("--calibrations", type=int, choices=range(1, 7), default=1,
                        help="A/A attempts before any scored comparisons, preserve every attempt")
    raise SystemExit(run(parser.parse_args()))
