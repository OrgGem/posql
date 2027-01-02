#!/usr/bin/env python3
"""Replay the G9.10 application and regression evidence without any live service."""
import argparse
from contextlib import redirect_stdout
from copy import deepcopy
from io import StringIO
import importlib.util
import json
from pathlib import Path
import sys
from unittest.mock import patch

if not __debug__:
    raise RuntimeError("verification requires assertions")
sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
REV = "fa4b6f279ae78cd96afbb82de7886bd3a6917534"
PLAN = "dd4dd74ab0819ed5a538f138fd7381cb29e2fd6b"
BASE = "f45ef395e39bf298ce6734097dfabd0514f09ed04da92cc090d618d0afbefc0f"
G7 = "53b976875363268e63b594b5718df434fe96304680c632ca4a0fe76d948d2dca"
HERE = ROOT / "docs/evidence/g9" / REV[:7] / "g9.10"
MANIFEST = "a930fd845b863a90cf3c831bea806595b367ee73265fb2ccf7109e7b0a979a14"
spec = importlib.util.spec_from_file_location("history99", ROOT / "docs/g9.9/verify.py")
v99 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v99)
history = v99.history
# Use earlier predicates on this candidate, keeping their original rollback binaries.
history.REV = v99.REV = REV
history.HERE = v99.HERE = HERE
digest, load, read, files, unique = history.digest, history.load, history.read, history.files, history.unique

import compose910
import drain
import width
import g910
import life910
import observe910
import verify_c910
import verify_d910
from verify_d98 import compare


def inventory():
    assert digest(HERE / "manifest.json") == MANIFEST
    m = read("manifest")
    assert (m["revision"], m["plan"], m["baseline"]) == (REV, PLAN, BASE)
    assert m["scope"] == dict(tls=True, profile="catalog-v1", format=10, mars=False, pooling=False,
                              business_cases=80, client_combinations=240, reads=972, cte=16,
                              workflows=30, steps=120, links=81, sql=20, opened=63)
    assert m["staging"] == "open" and m["perf08"] == "deferred"
    assert m["streams"] == dict(a="d5a6176d731130259ee5daeb5fde88ab64057d82",
                                b="1d086043ee7ad8c3c010ae3ba5f35d825dccb29c",
                                c="916755dbac4141c5f9d52f894aa331cd576ea10d",
                                d="fca88da51bf059674d01a0af3c7597c96aa94445")
    machine = read("machine")
    assert machine["revision"] == REV and machine["order"] == ["ci", "default"]
    assert machine["baseline"]["release"] == BASE and len(machine["samples"]) >= 3
    assert m["reports"] == files(HERE, HERE/"manifest.json")
    assert m["regression"]["reports"] == files(HERE.parent/"regression")
    for name, expected in m["sources"].items():
        path = ROOT/name
        assert path.is_relative_to(ROOT) and digest(path) == expected, name
    return m


def development():
    initial = read("development/base")
    assert initial["sha256"]["gateway"] == BASE
    for name, rev, fmt, stage, count in (
            ("base","d351a75",9,0,11), ("s0-9","9c2e19b",9,0,11), ("s0-10","f4dc505",10,0,11),
            ("stage1","b513b42",10,1,12), ("stage4","4e11410",10,4,32), ("dstage5","b0ff528",10,5,32)):
        doc = read("development/"+name)
        assert doc["revision"].startswith(rev)
        verify_d910.verify(doc, doc["revision"], stage, fmt, complete=False)
        assert [sum("rows" in r for r in group) for group in doc["matrix"].values()] == [count]*3
        if stage == 0:
            compare(initial, doc, ("matrix","sql"))
    early = read("development/stage5")
    assert early["revision"].startswith("4e11410") and not early["dirty"] and early["sessions_after"] == 0
    assert early["stage"] == 5 and early["format"] == 10
    compare(early, read("development/dstage5"), ("matrix","sql","flows"))
    compose910.verify(read("development/compose-probe"))
    quick = read("development/quick-diag")
    assert not quick["scored"] and not quick["completed"] and not quick["same_client_binary"]
    assert quick["sha256"]["g7"] == G7 and [s["step"]["path"] for s in quick["steps"].values()] == ["g8","g7"]
    candidate, old = quick["steps"].values()
    assert candidate["completed"] and not old["completed"]
    errors = {x["pid"] for x in old["pg_error_tail"] if x["category"] == "statement timeout"}
    assert len(errors) == 8 and errors < set(old["ready_pids"])
    assert old["samples"][-1]["counters"]["queries_failed_total"] == 8
    assert old["samples"][-1]["marker"] == "before_termination"
    assert all(s["same_pids"] and s["all_tls"] for s in old["samples"][1:-1])
    probe = read("development/load-diag")
    assert not probe["scored"] and probe["baseline"]["sha256"] == BASE
    assert probe["candidate"]["sha256"] == quick["sha256"]["g8"] and probe["clients"] == 10
    assert probe["probe"] == digest(ROOT/"docs/g9.9/diagnose.py")
    assert probe["candidate"]["client"]["sessions_after"] == probe["baseline"]["client"]["sessions_after"] == 0


def applications(m, images):
    release, lab = m["release"], m["observer"]
    matrix = read("matrix910")
    delta = verify_d910.compare(HERE, REV, release)
    assert g910.same(delta, read("summary910")) and sum(len(d["opened"]) for d in delta.values()) == 63
    compare(read("rollback910"), read("development/base"), ("matrix","sql"))
    common = g910.hashes(dict(tedious=g910.TEDIOUS, harness=g910.__file__, shared=g910.g98.__file__,
        tsql=g910.SPEC/"tsql.json", cases=g910.SPEC/"cases.json", flows=g910.SPEC/"flows.json",
        commands=g910.SPEC/"commands.jsonl", dotnet_lock=g910.g91.FILES["dotnet_lock"],
        node_lock=g910.g91.FILES["node_lock"]))
    common["client"] = m["client"]
    prior = ("matrix", "sql", "wide", "flows", "zone_rechecks")
    for key, binary, catalog in (("matrix910", release, g910.CATALOG), ("format9", release, g910.g99.CATALOG),
                                 ("rollback910", BASE, g910.g99.CATALOG)):
        doc = read(key)
        assert doc["sha256"] == dict(common, gateway=binary, catalog=digest(catalog))
        compare(doc["previous"], read("matrix99"), prior)
    for key, fmt in (("rpc910",10), ("rpc910v9",9)):
        doc = read(key)
        assert (doc["revision"], doc["format"]) == (REV, fmt)
        assert doc["sha256"]["gateway"] == lab and doc["sha256"]["client"] == m["client"]
        observe910.verify(doc)
    life = read("life910")
    assert life["revision"] == REV and life["sha256"]["release"] == release and life["sha256"]["lab"] == lab
    life910.verify(life)
    comp = read("compose910")
    assert comp["revision"] == REV and comp["sha256"]["gateway"] == release
    assert comp["sha256"]["probe"] == digest(Path(compose910.__file__))
    assert comp["sha256"]["driver"] == common["tedious"]
    assert len(comp["checks"]) == 107 and sum(r.get("error") == 50001 for r in comp["checks"]) == 26
    compose910.verify(comp)
    verify_c910.verify(HERE/"pg910.json", REV)
    assert set(images) == {"source","offline"}
    for kind, image in images.items():
        doc = read("image910-"+kind)
        verify_d910.verify(doc, REV, 6, 10, image=image)
        assert doc["sha256"] == dict(common, catalog=digest(g910.CATALOG))
        compare(doc, matrix, ("matrix","sql","flows","edges","changed"))
        compare(doc["previous"], matrix["previous"], prior)
    paired = read("drain910")
    assert paired["sha256"]["client"] == m["client"]
    drain.verify(paired, REV, release)
    width.verify(read("width910"), REV, release)


def check_quick(manifest, progress, result, rows, lock):
    import g8_load as quick
    assert manifest["revision"] == REV and not manifest["dirty"]
    assert manifest["sha256"] == {k:lock["sha256"][k] for k in ("g7","g8","client")}
    assert manifest["sha256"]["g7"] == G7 and manifest["baseline"] == quick.G7
    assert manifest["mode"] == progress["mode"] == "quick"
    assert (manifest["warmup_s"], manifest["duration_s"]) == (1,2)
    schedule = list(quick.schedule("quick"))
    assert schedule == manifest["schedule"] and len(schedule) == progress["total"] == 32
    assert len(rows) == progress["completed"]
    for row, step in zip(rows, schedule[:len(rows)], strict=True):
        quick.validate("quick", step, row)
    if result["passed"]:
        assert progress["phase"] == "passed" and len(rows) == 32
        expected = quick.evaluate("quick", rows)
        assert result == dict(expected, workloads=list(quick.WORKLOADS), complete_perf=False)
    else:
        assert progress["phase"] == "error" and len(rows) < 32
        assert result == dict(passed=False, error="RuntimeError", completed=len(rows))
        assert schedule[len(rows)] == progress["current"]


def quick_records(folder):
    rows = (folder/"trials.jsonl").read_bytes().splitlines()
    return (load(folder/"manifest.json"), load(folder/"progress.json"), load(folder/"result.json"),
            [json.loads(row, object_pairs_hook=unique) for row in rows])


def failed_quick(folder, attempts, lock):
    assert len(attempts) == 1 and attempts[0]["exit"] != 0
    failure = read("retries/quick-1/error")
    assert failure["exit"] == attempts[0]["exit"] and failure["log_sha256"] == attempts[0]["log_sha256"]
    manifest, progress, result, rows = quick_records(folder)
    check_quick(manifest, progress, result, rows, lock)
    assert not result["passed"]
    print(f"OPEN quick, {len(rows)}/32 completed, interrupted at", progress["current"])


def failed_g5(report):
    attempt, = report["checks"]["g5-lab"]
    assert attempt["exit"] != 0
    record = read("retries/g5-lab-1/error")
    assert record == dict(log_sha256=attempt["log_sha256"], exit=attempt["exit"],
                          excerpt="RuntimeError: drain deadline exceeded", diagnostics=12)
    print("OPEN g5-lab, 10 s deadline exceeded")


def diagnostic_quick(lock):
    import g8_load as quick
    diag = read("pinned-quick")
    previous = load(ROOT/"docs/evidence/g9/4d7da84/regression/quick/manifest.json")
    assert diag["revision"] == REV and not diag["scored"] and diag["same_client_binary"]
    assert diag["sha256"] == dict(client=previous["sha256"]["client"], g7=G7, g8=lock["sha256"]["g8"])
    assert diag["verified_pages"] == previous["verified_pages"]
    steps = diag["steps"]
    assert list(steps) == ["19","20"]
    assert [s["step"] for s in steps.values()] == list(quick.schedule("quick"))[18:20]
    assert diag["completed"] == all(s["completed"] for s in steps.values())
    for item in steps.values():
        pids = set(item["ready_pids"])
        assert len(pids) == 10 and len(item["samples"]) > 2
        sample = next(s for s in item["samples"] if s["marker"] == "READY")
        assert sample["all_tls"] and {b["pid"] for b in sample["backends"]} == pids
        assert all(e["pid"] in pids for e in item["pg_error_tail"])
        if item["completed"]:
            assert item["requests"] > 0 and 0 <= item["cleanup_s"] <= 5
        else:
            assert "failure" in diag and item["samples"][-1]["marker"] == "before_termination"


def diagnostic_g5(report, lock):
    import g5_load
    doc = read("drain-g5")
    assert doc["baseline"] == g5_load.G4
    assert doc["sha256"] == dict(g4=report["controls"]["g4"], g5=lock["sha256"]["g8"],
                                  load=lock["sha256"]["client"], probe=lock["sha256"]["debug"])
    assert len(doc["diagnostics"]) == 12
    back = doc["rollback"]
    assert back["sessions_after"] == 0 and 0 < back["verified_ms"] < back["clean_ms"] < 10000
    assert "g5-lab" not in {k for k,v in report["checks"].items() if v[-1]["exit"] == 0}


def regression(m):
    extra = ("orm_lab::expressions::datediff_operand_roles_detect_swapped_and_reused_bind_slots",
             "orm_lab::expressions::exact_lab_types_distinguish_null_scale_calendar_ticks_and_large_coefficients",
             "orm_lab::expressions::list_roles_preserve_distinct_positions_and_explicit_null_compensation",
             "orm_lab::oracle_distinguishes_typed_nulls_and_literal_array_text")
    lock = history.regression(m, label="REG-910", totals=(441,449,97), more_tests=extra,
                              more_formats=("nine","ten"), verify_failed_quick=failed_quick,
                              verify_failed_g5=failed_g5)
    folder = HERE.parent/"regression"
    report = load(folder/"checks.json")
    jobs = report["checks"]
    diagnostic_g5(report, lock)
    diagnostic_quick(lock)
    assert all(len(attempts) == 1 for attempts in jobs.values())
    assert jobs["ci"][0]["start"] < jobs["default"][0]["start"]
    assert read("runs")["images"] == lock["images"]
    check_quick(*quick_records(folder/"quick"), lock)
    return lock


def must_fail(fn, *args):
    try:
        fn(*args)
    except (AssertionError, RuntimeError, ValueError):
        return
    raise AssertionError(f"accepted corrupt input in {fn.__name__}")


def mutations(m, lock):
    """Check guards independently of the digests, on copies of real records."""
    for change in ("drop","duplicate","reverse","null","payload","flow","edge"):
        doc = deepcopy(read("matrix910"))
        group = doc["matrix"]["linq"]
        if change == "drop":
            group.pop()
        elif change == "duplicate":
            group[-1] = group[-2]
        elif change == "reverse":
            group[-1]["metadata"].reverse()
        elif change == "null":
            row = next(r for item in group for r in item["rows"] if None in r)
            row[row.index(None)] = 0
        elif change == "payload":
            a, b = [next(r["command"] for r in group if r["id"] == name) for name in ("R76.01","R76.02")]
            a["binds"], b["binds"] = b["binds"], a["binds"]
        elif change == "flow":
            doc["changed"]["linq"] = doc["flows"]["linq"]["F09"]
        else:
            next(item for item in doc["edges"] if "error" in item)["error"] = "InvalidCastException"
        must_fail(verify_d910.verify, doc, REV, 6, 10)
    paired = deepcopy(read("drain910"))
    paired["after_v9"]["cluster"] = "0"*64
    must_fail(drain.verify, paired, REV, m["release"])
    verify_c910.mutations(HERE/"pg910.json", REV)
    # Keep the actual CI failure visible. The two schedules have the same
    # trial count but different windows, and neither can stand in for the other.
    checks = HERE.parent/"regression/checks.json"
    suppressed = load(checks)
    suppressed["checks"]["ci"][0]["exit"] = 0
    with patch.object(history, "load", lambda path: suppressed if path == checks else load(path)):
        must_fail(regression, m)
    with patch.object(history, "read", lambda key: read("retries/ci-1" if key == "retries/default-1" else key)):
        must_fail(regression, m)
    args = quick_records(HERE.parent/"regression/quick")
    manifest, progress, result, rows = args
    must_fail(check_quick, manifest, progress, result, rows[:-1], lock)
    must_fail(check_quick, manifest, progress, result, [rows[1],rows[0],*rows[2:]], lock)
    other = deepcopy(manifest)
    other["sha256"]["g7"] = m["release"]
    must_fail(check_quick, other, progress, result, rows, lock)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence-only", action="store_true", help="allow recorded regression failures")
    args = parser.parse_args()
    m = inventory()
    lock = regression(m)
    history.previous(m, lock)
    with redirect_stdout(StringIO()):
        history.applications(m, lock["images"])
        v99.applications(m, lock["images"])
        v99.mutations()
        development()
        applications(m, lock["images"])
        mutations(m, lock)
    print("PASS 972 reads (+63), 16 CTEs, 30 flows, 20 T910 calls, RPC, PG, LIFE, rollback and both images")
    if m["regression"]["failed"] and not args.evidence_only:
        raise SystemExit("REG-910 remains open for " + ", ".join(m["regression"]["failed"]))
    print("PASS recorded outcomes at", REV, "PERF-08 deferred, staging open")


if __name__ == "__main__":
    main()
