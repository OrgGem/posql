#!/usr/bin/env python3
"""Replay G9.8 records without a database, Docker or installed TDS drivers."""
import argparse
from contextlib import redirect_stdout
from io import StringIO
from functools import cache
from hashlib import sha256
import importlib.util
import json
from pathlib import Path
import re
import sys
from unittest.mock import patch

if not __debug__:
    raise RuntimeError("use Python without -O")
sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
REV = "71f3c4b2e387d9e91f55560f520c0401fce39e33"
PLAN = "a5db7130dcec62b4dd35f54f2ff4a7da55ae93fd"
BASE = "f0eeddce5ad76d11e18d1ca7bd681eb51a72923f6c7a4f097e0c59a93d787665"
HERE = ROOT / "docs/evidence/g9" / REV[:7] / "g9.8"
MANIFEST = "919326d6e6a9c3d38f2856a63b6d0de105c7c9d7a0c64bf2b31efe2a207d259e"
sys.path[:0] = [str(ROOT/"tests/clients/orm"), str(ROOT/"docs/g9.7")]
import compose98
import g98
import life98
import observe98
import verify_c98
import verify_d98
from verify_c98 import unique


def digest(path):
    assert path.resolve() == path and path.is_file()
    return sha256(path.read_bytes()).hexdigest()


def load(path):
    return json.loads(path.read_bytes(), object_pairs_hook=unique)


@cache
def read(name):
    return load(HERE / (name+".json"))


def files(folder, exclude=None):
    return {p.relative_to(folder).as_posix(): digest(p) for p in folder.rglob("*")
            if p.is_file() and p != exclude}


def inventory():
    assert digest(HERE/"manifest.json") == MANIFEST
    m = read("manifest")
    assert (m["revision"], m["plan"], m["baseline"]) == (REV, PLAN, BASE)
    assert m["scope"] == dict(tls=True, profile="catalog-v1", format=8, mars=False, pooling=False,
                              business_cases=62, client_combinations=186, reads=756, cte=16,
                              workflows=18, steps=75, links=48)
    assert m["staging"] == "open" and m["perf08"] == "deferred"
    assert m["reports"] == files(HERE, HERE/"manifest.json")
    assert m["regression"]["reports"] == files(HERE.parent/"regression")
    for key, expected in m["sources"].items():
        path = ROOT / key
        assert path.is_relative_to(ROOT) and digest(path) == expected, key
    return m


def development():
    base = read("development/base98")
    assert base["sha256"]["gateway"] == BASE
    assert base["revision"].startswith("5f1d453")
    verify_d98.verify(base, base["revision"], 0, 7)
    for i, rev in enumerate(("b9ae682", "f5e60b2", "5f1d453", "13d0de1", "4a4ba5f", "28d09ce")):
        doc = read(f"development/s{i}")
        assert doc["revision"].startswith(rev)
        verify_d98.verify(doc, doc["revision"], i, 8, complete=i in (0, 4, 5))
        counts = [sum("rows" in r for r in values) for values in doc["matrix"].values()]
        assert counts == [[4,16,24,28,32,32][i]] * 3
        if i in (0, 4, 5):
            verify_d98.compare(doc, base, ["legacy", "cte"])
            verify_d98.compare(doc["previous"], base["previous"], ["matrix"])
        if i == 0:
            verify_d98.compare(doc, base, ["matrix","sql"])
    verify_d98.compare(read("rollback98"), base, ["legacy","cte","previous","matrix","sql"])


def applications(m, images):
    assert set(images) == {"source","offline"} and len(set(images.values())) == 2
    matrix = read("matrix98")
    assert g98.same(read("summary98"), verify_d98.check(HERE, REV, m["release"], BASE))
    assert matrix["sha256"]["client"] == m["client"]
    controls = {"rpc98": observe98, "rpc98v7": observe98, "compose98": compose98,
                "life98": life98}
    for key, module in controls.items():
        doc = read(key)
        assert doc["revision"] == REV and doc["format"] == (7 if key == "rpc98v7" else 8)
        obs = module == observe98
        assert doc["sha256"]["gateway"] == m["observer" if obs else "release"]
        if obs:
            assert doc["sha256"]["client"] == m["client"]
        module.verify(doc)
    verify_c98.verify(HERE/"pg98.json", REV)
    for kind, image in images.items():
        record = read("images")[kind]["format8"]
        verify_d98.verify(record, REV, 6, 8, image=image)
        expected = {k:v for k,v in matrix["sha256"].items() if k != "gateway"}
        assert record["sha256"] == expected
        verify_d98.compare(matrix, record, ["legacy","cte","previous","matrix","sql","tracking","flows"])
    verify_d98.compare(matrix, read("matrix97"), ["legacy","cte"])
    verify_d98.compare(matrix["previous"], read("matrix97"), ["matrix","replay","flows"])


def legacy_apps(m, lock):
    """Use the original G9.5 predicates and six image checks with the current regression lock."""
    import verify_history96 as history

    # These releases export different versions of recheck and check_scales.
    with patch.object(sys, "path", sys.path.copy()), patch.dict(sys.modules):
        for name in ("check_scales", "recheck"):
            sys.modules.pop(name, None)
        directory = ROOT / "docs/g9.5"
        sys.path.insert(0, str(directory))
        spec = importlib.util.spec_from_file_location("history95", directory/"verify.py")
        prior = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(prior)
        assert prior.check_scales.HERE == directory and prior.regression.ROOT == ROOT
        frozen = prior.HERE
        assert digest(frozen/"manifest.json") == history.MANIFEST95
        archive = load(frozen/"manifest.json")
        names = {Path(k).stem for k in archive["reports"] if "/" not in k} - history.EXCLUDED
        assert len(names) == 69
        reports = {name: read(name) for name in names}
        # Older diagnostics identify historical binaries. Never count those as new runs.
        for name in ("diagnose5", "steps"):
            path = frozen/(name + ".json")
            assert digest(path) == archive["reports"][path.name]
            reports[name] = load(path)
        for module in (prior, prior.prior):
            module.REV, module.GATEWAY, module.HERE = REV, m["release"], HERE
            module.report = reports.__getitem__
        catalog = digest(ROOT/"crates/posql-catalog/src/lab-v5.toml")
        assert reports["matrix95"]["sha256"]["catalog"] == catalog
        prior.application(dict(lab_gateway=m["observer"], catalog=catalog))
        views = {kind: {f"format{i}": items[f"format{i}"] for i in range(1, 7)}
                 for kind, items in reports["images"].items()}
        history.images(prior, lock, views)


def previous(m, lock):
    import g97
    import life97
    import observe97
    import rejections
    import verify_apps97
    import verify_c97
    import verify_history97
    import verify_a96
    import verify_c96
    import verify_matrix96

    frozen = ROOT / "docs/evidence/g9/b33ee2c/g9.6"
    legacy_apps(m, lock)
    identities = verify_history97.compare(ROOT, HERE, frozen, lock, verify_matrix96)
    assert identities == dict(gateway=m["release"], lab_gateway=m["observer"], client=m["client"])
    verify_a96.check(HERE)
    verify_c96.check(HERE)
    replay = verify_matrix96.Replay(ROOT, frozen)
    replay.here = HERE
    replay.inputs["client"] = m["client"]
    replay.candidate = read("matrix96")
    replay.matrix(replay.candidate)
    replay.matrix(read("legacy96"), 0, fmt=5)
    replay.matrix(read("renamed96"), remap=True)
    replay.mapped(read("map96"))
    replay.walk(read("walk96"), replay.candidate)
    replay.back(read("back96"))
    full = read("matrix97")
    verify_apps97.reads(full, 6, previous=read("matrix96"), flow=True)
    common = dict(client=m["client"], **g97.hashes(dict(
        catalog=g97.CATALOG, harness=Path(g97.__file__), tedious=g97.TEDIOUS,
        cases=g97.SPEC/"cases.json", flows=g97.SPEC/"flows.json", commands=g97.SPEC/"commands.jsonl",
        independent=g97.INDEPENDENT, node_lock=g97.g91.FILES["node_lock"],
        dotnet_lock=g97.g91.FILES["dotnet_lock"])))
    assert full["revision"] == REV and full["format"] == 7 and full["image"] is None
    assert full["sha256"] == dict(common, gateway=m["release"])
    for kind, image in lock["images"].items():
        views = read("images")[kind]
        assert set(views) == {f"format{i}" for i in range(1,9)}
        replay.image(views["format6"], image)
        assert views["format7"]["format"] == 7 and views["format7"]["revision"] == REV
        verify_apps97.reads(views["format7"], 6, previous=read("matrix96"), flow=True)
        for i, key in enumerate((*verify_history97.MATRICES, "matrix97"), 2):
            view, report = views[f"format{i}"], read(key)
            assert view["image"] == image
            assert view["sha256"] == {k:v for k,v in report["sha256"].items() if k != "gateway"}
            for field in ("clients","cte","rejected","variants","reads","cte_reads",
                          "legacy","matrix","flows","replay"):
                if field in report:
                    verify_apps97.identical(view[field], report[field], (kind, key, field))
    for key, gateway in (("format6", m["release"]), ("rollback97", load(frozen/"steps.json")[6]["gateway"])):
        rec = read(key)
        assert rec["format"] == 6 and rec["revision"] == REV and rec["image"] is None
        assert rec["sha256"] == dict(common, gateway=gateway, catalog=digest(g97.g96.CATALOG))
        verify_apps97.reads(rec, 0, previous=read("matrix96"))
    verify_d98.compare(read("format6"), read("rollback97"), ["legacy","cte","matrix"])
    for key, fmt in (("rpc97", 7), ("rpc97v6", 6)):
        rpc = read(key)
        assert rpc["revision"] == REV and rpc["format"] == fmt
        assert rpc["sha256"]["gateway"] == m["observer"] and rpc["sha256"]["client"] == m["client"]
        assert rpc["sha256"]["independent"] == common["independent"]
        observe97.verify(rpc)
    for key in ("life97", "compose97", "rejections97"):
        assert read(key)["revision"] == REV and read(key)["sha256"]["gateway"] == m["release"]
    life97.verify(read("life97"))
    verify_apps97.composition(read("compose97"))
    verify_c97.verify(HERE/"pg97.json")
    rejections.verify(read("rejections97"))
    print("PASS application history and both images × eight formats")


def regression(m, *, label="REG-98", totals=(382, 386, 86), more_tests=(), more_formats=(),
               verify_failed_quick=None, verify_failed_g5=None):
    """Replay the same 53 checks for a release with an explicit Rust/Python inventory."""
    import g81_verify as lab
    folder = HERE.parent / "regression"
    report = load(folder/"checks.json")
    assert report["revision"] == REV and report["criteria"] == lab.CRITERIA
    jobs = report["checks"]
    schedule = dict(lab.g81_checks.checks())
    assert len(jobs) == 53 and jobs.keys() == schedule.keys()
    failed = sorted(k for k, attempts in jobs.items() if attempts[-1]["exit"] != 0)
    allowed = {"default", "ci"}
    if verify_failed_quick is not None:
        allowed.add("quick")
    if verify_failed_g5 is not None:
        allowed.add("g5-lab")
    assert failed == m["regression"]["failed"] and set(failed) <= allowed
    for name, attempts in jobs.items():
        for attempt in attempts:
            assert attempt["command"] == schedule[name] and attempt["seconds"] > 0
            assert re.fullmatch("[0-9a-f]{64}", attempt["log_sha256"])
    for name, warmup, duration in (("default", 1, 4), ("ci", 3, 8)):
        for number, attempt in enumerate(jobs[name], 1):
            trial = read(f"retries/{name}-{number}")
            assert trial["duration_s"] == duration and trial["warmup_s"] == warmup
            assert trial["trials_per_level"] == 3 and trial["small_p95_delta_limit_ms"] == 10
            assert trial["errors"] == 0
            deltas = []
            for row, key in zip(trial["trials"], ((n,i) for n in (1,5,10) for i in range(1,4)), strict=True):
                assert (row["clients"], row["trial"]) == key
                for side in ("gateway", "direct"):
                    assert row[side]["sessions_after"] == 0 and row[side]["peak_sessions"] == key[0]
                    assert all(row[side][size]["n"] > 0 for size in ("small", "large"))
                delta = round(row["gateway"]["small"]["p95_ms"] - row["direct"]["small"]["p95_ms"], 3)
                assert delta == row["small_p95_delta_ms"]
                deltas.append(delta)
            assert sum(d > 10 for d in deltas) == trial["over_limit"]
            assert trial["passed"] == (attempt["exit"] == 0) == (trial["over_limit"] == 0)
            print(f"LOAD-01 {name} attempt {number}, {trial['over_limit']}/9 over 10 ms, peak {max(deltas)} ms")
        assert trial == load(folder/f"legacy/load-{name}.json")
    coverage = folder / "functional/coverage.json"
    seal = folder / "manifest.json"
    assert (not failed) == m["regression"]["sealed"] == seal.exists() == coverage.exists()
    if seal.exists():
        proof = load(seal)
        assert proof["revision"] == REV and proof["evidence"] == lab.lab_files(folder)
        assert lab.check_functional(folder, proof) == proof["images"]
    else:
        old = load(ROOT/"docs/evidence/g9/b33ee2c/regression/manifest.json")
        expected = set(old["evidence"])-{"functional/coverage.json"} | {"checks.json"}
        if "g5-lab" in failed:
            # The G5 runner writes its report only after the drain deadline check.
            assert verify_failed_g5 is not None and not (folder/"legacy/g5-lab.json").exists()
            verify_failed_g5(report)
            expected.remove("legacy/g5-lab.json")
        assert set(m["regression"]["reports"]) == expected
    func = folder / "functional"
    data = load(func/"lab.json")
    assert data["revision"] == REV and data["passed"] and data["criteria"] == lab.CRITERIA
    assert data["sha256"]["g7"] == report["controls"]["g7"] and data["sha256"]["g8"] == m["release"]
    lock = dict(revision=REV, sha256=data["sha256"], images={})
    lab.validate_nocount(load(folder/"back/nocount.json"), lock)
    tls = digest(ROOT/"crates/posql-tds/src/tls.rs")
    for kind in ("source","offline"):
        for profile in lab.PROFILES:
            item = load(func/f"{kind}-{profile.split('-')[0]}.json")
            lab.validate_tls(item, tls, minimum=2)
            assert item["profile"] == profile and lock["images"].setdefault(kind, item["image"]) == item["image"]
    assert len(set(lock["images"].values())) == 2
    plans = folder/"plans"
    lab.g81_pg.verify_limits(load(plans/"limits.json"), load(plans/"overflow.json"), REV)
    lab.g7_pg.verify_million(load(plans/"million-before.json"), load(plans/"million-after.json"), REV)
    lab.g7_pg.verify_million_pages(load(plans/"warm.json")["explain"], "after", warm=True)
    for i, attempt in enumerate(jobs["quick"][:-1], 1):
        prefix = f"retries/quick-{i}/"
        partial = read(prefix+"result")
        plan = read(prefix+"manifest")
        progress = read(prefix+"progress")
        rows = (HERE/(prefix+"trials.jsonl")).read_bytes().splitlines()
        assert attempt["exit"] != 0 and partial["passed"] is False and progress["phase"] == "error"
        assert plan["revision"] == REV and plan["sha256"] == {k: lock["sha256"][k] for k in ("client", "g7", "g8")}
        assert plan["mode"] == progress["mode"] == "quick"
        assert len(plan["schedule"]) == progress["total"] == 32
        assert partial["completed"] == progress["completed"] == len(rows)
        assert plan["schedule"][len(rows)] == progress["current"]
        for row, scheduled in zip(rows, plan["schedule"][:len(rows)], strict=True):
            parsed = json.loads(row, object_pairs_hook=unique)
            assert all(parsed[k] == val for k, val in scheduled.items())
    quick = load(folder/"quick/result.json")
    if "quick" in failed:
        assert not quick["passed"] and verify_failed_quick is not None
        verify_failed_quick(folder/"quick", jobs["quick"], lock)
    else:
        assert quick["passed"] and not quick["scored"]
    plain = jobs["rust"][-1]
    full = read("features")
    assert full["revision"] == REV and full["failed"] == 0
    extra = {"orm_lab::compares_all_wire_names_types_lengths_and_values_without_coercion",
             "orm_lab::role_mismatch_fails_even_with_equal_bind_values",
             "orm_lab::ordinal_rows_distinguish_empty_null_false_and_lost_columns",
             "paging_lab::compare_each_wire_name_and_slot_even_when_values_match"}
    assert full["passed"] == sorted(set(plain["passed"]) | extra | set(more_tests))
    assert full["commands"] == [
        "cargo fmt --all --check",
        "cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings",
        "cargo test --locked --offline --workspace --all-targets --all-features",
        "cargo test --locked --offline --workspace --doc --all-features"]
    assert len(full["ignored"]) == 15 + len(more_formats)
    assert all(re.fullmatch("[a-f0-9]{64}", h) for h in full["log_sha256"].values())
    assert sorted(plain["ignored"]) == sorted(lab.g81_checks.IGNORED)
    assert all(jobs[name][-1]["exit"] == 0 for name in lab.g81_checks.IGNORED.values())
    assert {name.split("::")[-1] for name in full["ignored"]} == set(plain["ignored"]) | {
        "postgres_format_"+n for n in ("two","three","four","five","six","seven","eight",*more_formats)}
    counts = [len(plain["passed"]), len(full["passed"]), jobs["python"][-1]["passed"]]
    assert tuple(counts) == totals, counts
    print("Rust default, all features and Python", counts, label, 53-len(failed), "of 53")
    return lock


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence-only", action="store_true", help="allow documented LOAD-01 failures")
    args = parser.parse_args()
    m = inventory()
    lock = regression(m)
    previous(m, lock)
    # Each call rechecks the fixture inventory. Print a single summary for the bundle.
    with redirect_stdout(StringIO()):
        development()
        applications(m, lock["images"])
    print("PASS 756 application reads, 16 CTEs, 18 flows, tracking, SQL, RPC, PG and rollback")
    if m["regression"]["failed"] and not args.evidence_only:
        raise SystemExit("REG-98 remains open for " + ", ".join(m["regression"]["failed"]))
    print("PASS recorded outcomes at", REV, "PERF-08 deferred, staging open")


if __name__ == "__main__":
    main()
