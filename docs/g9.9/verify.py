#!/usr/bin/env python3
"""Check G9.9 evidence offline, using the original client and regression predicates."""
import argparse
from contextlib import redirect_stdout
from copy import deepcopy
from io import StringIO
import importlib.util
from pathlib import Path
import sys

if not __debug__:
    raise RuntimeError("verification requires assertions")
sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
REV = "4d7da84d11bdc92ad60c90d0b28e104861a05a62"
PLAN = "8a3941d5f40a4b7530a546b4856f6c9014294303"
BASE = "460cb83df335bbb39c51b73d06e36b4d95ffb371593fe6c37e7ec1a239b95db2"
HERE = ROOT / "docs/evidence/g9" / REV[:7] / "g9.9"
MANIFEST = "8ac016544ad1e9df2a941b9b4d18772488830d909ae96584b0112305e02bbb88"
spec = importlib.util.spec_from_file_location("history98", ROOT / "docs/g9.8/verify.py")
history = importlib.util.module_from_spec(spec)
spec.loader.exec_module(history)
# G9.1–8 validators replay current observations. Their frozen controls stay unchanged.
history.REV, history.HERE = REV, HERE
digest, load, read, files, unique = history.digest, history.load, history.read, history.files, history.unique

import compose99
import g99
import life99
import observe99
import verify_c99
import verify_d98
import verify_d99


def inventory():
    assert digest(HERE / "manifest.json") == MANIFEST
    m = read("manifest")
    assert (m["revision"], m["plan"], m["baseline"]) == (REV, PLAN, BASE)
    assert m["scope"] == dict(tls=True, profile="catalog-v1", format=9, mars=False, pooling=False,
                              business_cases=72, client_combinations=216, reads=876, cte=16,
                              workflows=24, steps=99, links=66, sql=24, opened=108)
    assert m["staging"] == "open" and m["perf08"] == "deferred"
    assert read("machine")["revision"] == REV and read("machine")["order"] == ["ci", "default"]
    assert read("machine")["baseline"]["release"] == BASE
    assert len(read("machine")["samples"]) >= 3
    assert m["reports"] == files(HERE, HERE/"manifest.json")
    assert m["regression"]["reports"] == files(HERE.parent/"regression")
    for name, expected in m["sources"].items():
        path = ROOT/name
        assert path.is_relative_to(ROOT) and digest(path) == expected, name
    return m


def development():
    base = read("development/base98")
    other = read("development/oldformat")
    assert base["sha256"]["gateway"] == BASE
    assert other["sha256"]["gateway"] == read("development/s0")["sha256"]["gateway"]
    for doc in (base, other):
        verify_d99.verify(doc, read("development/s0")["revision"], 0, 8, complete=False)
    verify_d98.compare(base, other, ("matrix", "sql"))
    stages = [("b9e04d0",4), ("67caeee",16), ("e1a336d",28),
              ("55b3ec1",40), ("965f74e",40), ("25ab5e1",40)]
    for i, (revision, passed) in enumerate(stages):
        doc = read(f"development/s{i}")
        assert doc["revision"].startswith(revision)
        verify_d99.verify(doc, doc["revision"], i, 9, complete=i == 0)
        assert [sum("rows" in r for r in group) for group in doc["matrix"].values()] == [passed]*3
        if i == 0:
            verify_d98.compare(base, doc, ("matrix", "sql"))
    verify_d98.compare(read("rollback99"), base, ("matrix", "sql"))
    trial = read("development/v8default")
    assert (trial["warmup_s"], trial["duration_s"], trial["over_limit"], trial["errors"]) == (1,4,0,0)
    assert trial["passed"] and len(trial["trials"]) == 9


def applications(m, images):
    release, observer = m["release"], m["observer"]
    matrix = read("matrix99")
    delta = verify_d99.compare(HERE, REV, release)
    assert g99.same(delta, read("summary99")) and sum(len(d["opened"]) for d in delta.values()) == 108
    common = g99.hashes(dict(independent=g99.INDEPENDENT, tedious=g99.TEDIOUS,
        harness=g99.__file__, shared=g99.g98.__file__, tsql=g99.SPEC/"tsql.json",
        cases=g99.SPEC/"cases.json", flows=g99.SPEC/"flows.json", commands=g99.SPEC/"commands.jsonl",
        dotnet_lock=g99.g91.FILES["dotnet_lock"], node_lock=g99.g91.FILES["node_lock"]))
    common["client"] = m["client"]
    legacy = ("legacy", "cte", "previous", "matrix", "flows", "sql", "tracking")
    for key, binary, catalog in (("matrix99", release, g99.CATALOG), ("format8", release, g99.g98.CATALOG),
                                 ("rollback99", BASE, g99.g98.CATALOG)):
        doc = read(key)
        assert doc["sha256"] == dict(common, gateway=binary, catalog=digest(catalog))
        verify_d98.compare(doc["previous"], read("matrix98"), legacy)
    for key, fmt in (("rpc99",9), ("rpc99v8",8)):
        doc = read(key)
        assert (doc["revision"], doc["format"]) == (REV, fmt)
        assert doc["sha256"]["gateway"] == observer and doc["sha256"]["client"] == m["client"]
        observe99.verify(doc)
    life = read("life99")
    assert life["revision"] == REV and life["sha256"]["release"] == release and life["sha256"]["lab"] == observer
    life99.verify(life)
    comp = read("compose99")
    assert comp["revision"] == REV and comp["sha256"]["gateway"] == release
    assert comp["sha256"]["probe"] == digest(Path(compose99.__file__))
    assert comp["sha256"]["driver"] == common["tedious"]
    assert len(comp["checks"]) == 57 and sum(r.get("error") == 50001 for r in comp["checks"]) == 21
    compose99.verify(comp)
    verify_c99.verify(HERE/"pg99.json", REV)
    assert set(images) == {"source", "offline"}
    for kind, image in images.items():
        record = read("image99-"+kind)
        verify_d99.verify(record, REV, 6, 9, image=image)
        assert record["sha256"] == dict(common, catalog=digest(g99.CATALOG))
        verify_d98.compare(record, matrix, ("matrix", "sql", "wide", "flows", "zone_rechecks"))
        verify_d98.compare(record["previous"], matrix["previous"], legacy)


def verify_failed_quick(folder, attempts, lock):
    """Keep both aborted G7 controls as failures, never as complete schedules."""
    assert len(attempts) == 2 and all(a["exit"] != 0 for a in attempts)
    start = read("retries/quick-1/error")
    assert start["phase"] == "warmup" and "SqlException 50002" in start["excerpt"]
    assert start["log_sha256"] == attempts[0]["log_sha256"]
    observer = read("retries/quick-2/observer-error")
    assert observer["phase"] == "measure" and observer["expected"] == 10
    assert observer["clients"] == observer["encrypted"] == 8 and observer["all_tls"]
    assert not observer["same_backends"] and not observer["budget"]
    for path in (HERE/"retries/quick-1", folder):
        manifest = load(path/"manifest.json")
        progress = load(path/"progress.json")
        result = load(path/"result.json")
        assert manifest["revision"] == REV and not manifest["dirty"]
        assert manifest["sha256"] == {k:lock["sha256"][k] for k in ("client","g7","g8")}
        assert manifest["mode"] == progress["mode"] == "quick" and progress["phase"] == "error"
        assert len(manifest["schedule"]) == progress["total"] == 32
        assert result == dict(passed=False, error="RuntimeError", completed=19)
        assert progress["completed"] == 19
        assert progress["current"] == manifest["schedule"][19] == dict(
            workload="million", position="first", rows=256, clients=10,
            trial=1, path="g7", calibration=False)
        rows = (path/"trials.jsonl").read_bytes().splitlines()
        for row, scheduled in zip(rows, manifest["schedule"][:19], strict=True):
            actual = history.json.loads(row, object_pairs_hook=unique)
            assert all(actual[k] == v for k,v in scheduled.items())
    print("OPEN quick: both attempts stopped after 19/32, G7 first page with ten clients")


def regression(m):
    extras = ("orm_lab::expressions::datediff_operand_roles_detect_swapped_and_reused_bind_slots",
              "orm_lab::expressions::exact_lab_types_distinguish_null_scale_calendar_ticks_and_large_coefficients")
    lock = history.regression(m, label="REG-99", totals=(418, 424, 91),
                              more_tests=extras, more_formats=("nine",), verify_failed_quick=verify_failed_quick)
    jobs = load(HERE.parent/"regression/checks.json")["checks"]
    first, isolated = jobs["g8-lab"]
    partial = read("retries/g8-lab-1/lab")
    error = read("retries/g8-lab-1/error")
    assert first["exit"] != 0 and isolated["exit"] == 0 and first["command"] == isolated["command"]
    assert partial["revision"] == REV and partial["passed"] is False
    assert "customers-v1" in partial and "sales-v2" not in partial and partial["sha256"] == lock["sha256"]
    assert error["profile"] == "sales-v2" and error["log_sha256"] == first["log_sha256"]
    assert "'prelogin_timeouts': 2" in error["excerpt"]
    assert len(jobs["default"]) == len(jobs["ci"]) == 1
    assert jobs["ci"][0]["start"] < jobs["default"][0]["start"]
    assert read("runs")["images"] == lock["images"]
    diagnosis = read("diagnosis99")
    assert diagnosis["scored"] is False and diagnosis["profile"] == "customers-v1"
    assert diagnosis["probe"] == digest(ROOT/"docs/g9.9/diagnose.py")
    assert diagnosis["revision"] == REV and diagnosis["clients"] == 10
    assert diagnosis["client"] == lock["sha256"]["client"]
    for key, expected in (("baseline", BASE), ("candidate", m["release"])):
        case = diagnosis[key]
        assert case["sha256"] == expected and case["client"]["sessions_after"] == 0
        assert set(case["stages_including_warmup"]) == {"compile-all","pg-1","pg-256","tds-1","tds-256"}
    return lock


def mutations():
    """Check the semantic guards as well as the digest of each complete report."""
    def must_fail(check, *args):
        try:
            check(*args)
        except (RuntimeError, ValueError, AssertionError):
            return
        raise AssertionError(f"accepted corrupted evidence in {check.__name__}")

    must_fail(verify_d99.verify, read("matrix99"), PLAN, 6, 9)
    for change in ("remove", "repeat", "ordinal"):
        rows = deepcopy(read("matrix99")["matrix"])
        group = rows["linq"]
        if change == "remove":
            group.pop()
        elif change == "repeat":
            group[-1] = group[-2]
        else:
            group[-1]["metadata"].reverse()
        must_fail(g99.verify_reads, rows, 6)
    for key in ("writer", "wire"):
        for count in (0, 2):
            doc = deepcopy(read("life99"))
            event = next(e for e in doc["lab"]["interrupts"].values() if e["writer"])
            target = event["writer"] if key == "writer" else event["response"]["ack"]["done"]
            target *= count
            must_fail(life99.verify, doc)
    verify_c99.mutations(HERE/"pg99.json", REV)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence-only", action="store_true", help="check evidence even if a regression step failed")
    args = parser.parse_args()
    m = inventory()
    lock = regression(m)
    history.previous(m, lock)
    with redirect_stdout(StringIO()):
        history.applications(m, lock["images"])
        development()
        applications(m, lock["images"])
        mutations()
    print("PASS S0–S6, 876 reads (+108), 16 CTEs, 24 flows, 24 T99 calls, composition, RPC, PG, LIFE and both images")
    if m["regression"]["failed"] and not args.evidence_only:
        raise SystemExit("REG-99 remains open for " + ", ".join(m["regression"]["failed"]))
    print("PASS recorded outcomes at", REV, "PERF-08 deferred, staging open")


if __name__ == "__main__":
    main()
