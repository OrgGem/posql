"""Reproduce the G9.6 lab decision without starting any services."""
import argparse
from collections import Counter
from copy import deepcopy
from pathlib import Path
import re
import sys

if not __debug__:
    raise RuntimeError("verification requires assertions")
sys.dont_write_bytecode = True
import verify_bench96 as bench96
import verify_history96 as history
import verify_matrix96 as matrices
from verify_bench96 import load, same, sha

REV = "b33ee2cbcd3522b16ab60392056aafdc135633d8"
ROOT = Path(__file__).resolve().parents[2]
HERE = ROOT / "docs/evidence/g9" / REV[:7] / "g9.6"
sys.path.insert(0, str(ROOT / "tests/clients/orm"))
import verify_a96
import verify_c96


def report(name):
    return load(HERE / (name + ".json"))


def files(directory, expected, full=False):
    for name, digest in expected.items():
        path = directory / name
        assert path.resolve() == path and path.is_relative_to(directory) and path.is_file(), name
        assert sha(path) == digest, name
    if full:
        assert set(expected) | {"manifest.json"} == {
            str(f.relative_to(directory)) for f in directory.rglob("*") if f.is_file()
        }


def refused(fn):
    try:
        fn()
    except (AssertionError, ValueError, RuntimeError):
        return
    raise AssertionError("tampered evidence accepted")


def tests(lock):
    feature = report("features")
    checks = load(HERE.parent / "regression/checks.json")["checks"]
    rust = checks["rust"][-1]
    assert feature["revision"] == lock["revision"] == REV
    assert len(feature["passed"]) == 326 and len(rust["passed"]) == 325
    assert checks["python"][-1]["passed"] == 70
    assert len(feature["ignored"]) == 13 and len(rust["ignored"]) == 8
    assert set(feature["fixtures"]) == set(feature["ignored"])
    pg = report("pg96")
    assert feature["fixtures"][pg["rust"]] == "pg96.json"
    for proof in feature["fixtures"].values():
        assert proof in checks or proof in report("manifest")["reports"], proof
    assert re.fullmatch("[a-f0-9]{64}", feature["log_sha256"])
    print(f"PASS Rust {len(rust['passed'])} default / {len(feature['passed'])} all features, "
          f"{len(feature['ignored'])} fixtures, Python {checks['python'][-1]['passed']}, "
          f"{len(checks)} checks")


def app(meta):
    lock = history.check(ROOT, HERE, REV)
    tests(lock)
    assert sha(HERE.parent / "regression/manifest.json") == meta["regression_sha256"]
    assert lock["sha256"]["g8"] == meta["gateway"]
    assert report("rpc95")["sha256"]["gateway"] == meta["lab_gateway"]
    assert report("matrix95")["sha256"]["client"] == meta["client"]
    replay = matrices.check(ROOT, HERE)
    images = report("images")
    for kind, image_id in lock["images"].items():
        replay.image(images[kind]["format6"], image_id)
    altered = deepcopy(images["source"]["format6"])
    altered["image"] = lock["images"]["offline"]
    refused(lambda: replay.image(altered, lock["images"]["source"]))
    verify_a96.check(HERE)
    verify_c96.check(HERE)
    for name in ("matrix96", "rpc96", "reload96", "overlap96", "guards96", "stream96",
                 "map96", "walk96", "back96", "renamed96", "legacy96"):
        data = report(name)
        assert data["revision"] == REV and not data.get("dirty", False)
        if "gateway" in data["sha256"]:
            key = "lab_gateway" if name == "rpc96" else "gateway"
            assert data["sha256"]["gateway"] == meta[key], name
    assert report("matrix96")["sha256"]["client"] == meta["client"]
    for i, step in enumerate(report("steps")):
        data = report(f"development/matrix{i}" if i < 6 else "matrix96")
        assert step["stage"] == i and data["revision"] == step["revision"]
        assert step["gateway"] == data["sha256"]["gateway"]
        assert step["reads"] == data["reads"] and step["cte"] == 16
    assert len(report("steps")) == 7
    # S5 and S6 used separately built copies of the same integration commit.
    assert report("development/matrix5")["revision"] == REV
    assert report("development/matrix5")["sha256"] == report("matrix96")["sha256"]
    verify_c96.check(HERE / "s5")
    for key in ("stream96", "guards96", "walk96", "back96", "map96", "overlap96", "reload96"):
        data = report("s5/" + key)
        assert data["revision"] == REV and data["sha256"] == report(key)["sha256"], key
    print("PASS G9.6 application gates, 516 reads + 16 CTE, images x 6, S0–S6, PG and TLS")


def diagnostics(meta):
    for stage, count in ((2, 14), (6, 20)):
        diag = report(f"diag{stage}")
        assert diag["stage"] == stage and diag["diagnostic_only"] and diag["profile"] and diag["tls"]
        assert diag["client"] == "tedious" and diag["sessions_per_format"] == 1
        stamps = diag["sha256"]
        assert stamps["binary"] == report("steps")[stage]["gateway"]
        assert stamps["observer"] == meta["observers"]["docs/g9.6/diagnose96.py"]
        assert stamps["bench"] == stamps["workload"] == meta["schedule"]
        scale = diag["scales"]["L"]
        assert scale["orders"] == 100000
        session = scale["gateway"]["6"]
        assert session["sessions_after"] == 0 and len(session["requests"]) == count
        assert session["setup"]["tds_tls_us"] > 0
        assert [r["pg"]["select_hit"] for r in session["requests"]] == [0, 1] * (count // 2)
        rows = [r for r in session["requests"] if r["code"] == "R36"]
        assert len(rows) == 2
        for r in rows:
            assert r["compiler"]["slots"] == 3
            assert r["tds"]["rows"] == r["pg"]["rows"] == r["done_inproc_rows"] == 100
            assert r["doneproc_status"] == 0 and r["tds"]["first_us"] <= r["tds"]["total_us"]


def scores(reports):
    counts = Counter()
    for name, data in reports.items():
        if name.endswith("6"):
            counts.update(data["comparisons"])
    return dict(profiles=reports, runs=sum(r["runs"] for r in reports.values()),
                queries=sum(r["queries"] for r in reports.values()), final=dict(counts),
                accepted=counts["stable"] == 55)


def main(bench):
    meta = report("manifest")
    assert meta["revision"] == REV and meta["perf08"] == "deferred" and meta["staging"] == "open 0/11"
    files(ROOT, meta["inputs"])
    files(ROOT, meta["observers"])
    files(HERE, meta["reports"], True)
    app(meta)
    diagnostics(meta)
    first = report("bench/quick0/manifest")["inputs"]
    assert first["tools"]["posql-bench"] == meta["runner_program"]
    assert sha(ROOT / "docs/g9.6/bench.toml") == meta["schedule"]
    config, _ = bench96.workload(ROOT)
    bad = dict(config, reference_sha256="0" * 64)
    refused(lambda: bench96.identities(HERE, REV, bad))
    result = scores(bench96.check(ROOT, HERE, REV, bench))
    same(report("benchmarks"), result, "changed summary")
    print("PASS BENCH-96 evidence replay", result["runs"], "runs,", result["queries"], "commands")
    print("S6", result["final"], "accepted" if result["accepted"] else "open")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bench", type=Path, help="also verify the schedule and samples with the Rust CLI")
    args = parser.parse_args()
    main(args.bench.resolve() if args.bench else None)
