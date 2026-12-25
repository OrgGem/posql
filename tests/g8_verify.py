#!/usr/bin/env python3
"""Recompute G8 load decisions from complete, immutable trial series. Never mix revisions."""
import argparse
import json
from pathlib import Path

import g6_load
import g7_load
import g8_load
from g5_load import require, save
from g8_lab import CRITERIA, G7


def read(folder, name):
    return json.loads((folder/name).read_text())


def check_run(folder, module, mode, revision, digest, workloads=None, *, criteria=None):
    m = read(folder, "manifest.json")
    progress = read(folder, "progress.json")
    extra = (workloads,) if workloads else ()
    expected = list(module.schedule(mode, *extra))
    revisions = {g6_load: g6_load.G5, g7_load: g7_load.G6, g8_load: G7}
    require(m["revision"] == revision and m["baseline"] == revisions[module]
            and m["criteria"] == (criteria or module.CRITERIA) and not m["dirty"] and not m["profile"],
            "wrong revision or unlocked measurements")
    require(m["sha256"] == digest, "binary or client mismatch")
    require(m["mode"] == mode and m["schedule"] == expected
            and (m["warmup_s"], m["duration_s"]) == module.PROFILES[mode][:2], "changed schedule")
    require(progress["completed"] == progress["total"] == len(expected), "interrupted run")
    rows = [json.loads(line) for line in (folder/"trials.jsonl").read_text().splitlines()]
    result = module.evaluate(mode, rows, *extra)
    if module == g8_load:
        result.update(workloads=list(workloads), complete_perf=workloads == module.WORKLOADS)
        if "million" in workloads:
            require(m["verified_pages"] == dict.fromkeys(("g7", "g8"), g8_load.g7_pg.MILLION_SHA256),
                    "unverified pages")
    require(result == read(folder, "result.json")
            and progress["phase"] == ("passed" if result["passed"] else "rejected"),
            "inconsistent decision")
    return m, rows, dict(paths=len(rows), passed=result["passed"], violations=result["violations"])


# Preserve independent replay of the archived v0.7 score.
G8_CRITERIA = "f8a4a66073f72bd949982721ad41db5ec5fe468c"


def verify(root, perf, *, criteria=G8_CRITERIA):
    require(criteria in (CRITERIA, G8_CRITERIA), "unknown plan")
    lab = read(root/"functional", "lab.json")
    revision, files = lab["revision"], lab["sha256"]
    require(lab["passed"] and lab["baseline"] == G7 and lab["criteria"] == criteria,
            "functional run missing")
    results = {}
    for module, prefix, modes, slot in (
        (g6_load, root/"legacy", ("reg", "pages"), "g6"),
        (g7_load, root, ("compat", "sales"), "g7"),
    ):
        baseline = read(prefix/modes[0], "manifest.json")["sha256"]
        require(baseline[slot] == files["g8"] and baseline["client"] == files["client"],
                "different legacy candidate")
        for mode in ("calibration", *modes):
            digest = baseline.copy()
            if module == g6_load and mode == "calibration":
                digest["g6"] = digest["g5"]
            manifest, _, decision = check_run(prefix/mode, module,
                                              "calibrate" if mode == "calibration" else mode,
                                              revision, digest)
            if mode != "calibration":
                require(module.control(prefix/"calibration", manifest) == manifest["control"],
                        "calibration record mismatch")
            results[str((prefix/mode).relative_to(root))] = decision
    require(len(perf) in (1, 3), "expected a full PERF series or three independent groups")
    controls = None
    records = []
    for i, folder in enumerate(perf):
        tasks = g8_load.WORKLOADS if len(perf) == 1 else (g8_load.WORKLOADS[i],)
        digest = {key: files[key] for key in ("g7", "g8", "client")}
        manifest, rows, decision = check_run(folder, g8_load, "perf", revision, digest, tasks, criteria=criteria)
        common = {k: manifest[k] for k in (
            "cpu", "cpu_count", "cpu_max", "memory_max", "kernel", "image", "postgres", "pg_settings",
            "tool_sha256", "shm_mib", "max_sessions", "max_preauth", "per_ip", "tls", "dotnet_sdk", "mapping")}
        require(controls is None or common == controls, "PERF environment changed")
        controls = common
        results["perf/"+",".join(tasks)] = decision
        records.extend(rows)
    combined = g8_load.evaluate("perf", records)
    require(sum(v["paths"] for v in results.values()) == 207, "wrong total")
    gates = {"REG-08": all(results[k]["passed"] for k in (
        "legacy/calibration", "legacy/reg", "legacy/pages", "calibration", "compat")),
             "LOAD-08": results["sales"]["passed"], "PERF-08": combined["passed"]}
    return dict(revision=revision, criteria=criteria, sha256=files, paths=207, series=results,
                gates=gates, passed=all(gates.values()), median_p95=combined["median_p95"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--perf", type=Path, nargs="+", help="full folder or customers, sales, million")
    parser.add_argument("--criteria", choices=(CRITERIA, G8_CRITERIA), help="require this plan revision")
    args = parser.parse_args()
    report = verify(args.root, args.perf or [args.root/"perf"],
                    criteria=args.criteria or read(args.root/"functional", "lab.json")["criteria"])
    save(args.root/"load-result.json", report)
    print(json.dumps(report, indent=2))
    raise SystemExit(0 if report["passed"] else 1)
