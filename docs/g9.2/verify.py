#!/usr/bin/env python3
"""Recheck the frozen G9.2 reports from a checkout without PG, Docker, Node or .NET."""
import hashlib
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests"))
import g81_verify as regression

BASE = ROOT / "docs/evidence/g9/addb279"
LAB = BASE / "g9.2"
ORM = ROOT / "tests/clients/orm"


def load(path):
    return json.loads(path.read_text())


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def report(name):
    return load(LAB / f"{name}.json")


def check_files(manifest):
    for key, root in [("inputs", ROOT), ("reports", LAB)]:
        for name, digest in manifest[key].items():
            assert sha(root / name) == digest, name
    previous = load(BASE.parent / "4271fb7/catalog-v1.json")
    assert report("baseline91")["sha256"]["gateway"] == previous["sha256"]["gateway"]
    assert manifest["revision"] == report("matrix")["revision"]
    assert manifest["dirty"] is False
    table = report("cases")
    assert len(table["rows"]) == 84
    assert len({(row[0], row[1]) for row in table["rows"]}) == 84
    assert all(row[3:8] == ["pass", "read_and_check", None, None, True] and row[9:] == [True, 1, 0]
               for row in table["rows"])
    for name in ("matrix", "comparison", "format1", "legacy", "catalog-v1", "reload", "baseline91"):
        run = report(name)
        assert run["revision"] == manifest["revision"] and not run.get("dirty"), name
        for k, digest in run["sha256"].items():
            if k == "harness92":
                assert digest == manifest["primary_harness"]
            elif k == "client":
                assert digest == manifest["client"]
            elif k == "gateway":
                if name != "baseline91":
                    assert digest == manifest["gateway"]
            else:
                assert digest in manifest["inputs"].values(), (name, k)
    assert manifest["image_runner_harness"] == sha(ORM / "g92.py")
    for name in ("matrix", "baseline91", "reload"):
        original = report(name)
        checked = report("observer-recheck")[name]
        assert original["sha256"]["harness92"] == manifest["primary_harness"]
        original["sha256"]["harness92"] = manifest["image_runner_harness"]
        original["revision"] = manifest["image_runner_revision"]
        assert original == checked, (name, "results changed")
    assert report("matrix")["sha256"]["catalog92"] == sha(ROOT / "crates/posql-catalog/src/lab-v2.toml")


def check_reads():
    old = load(ORM / "cases.json")
    cases = load(ROOT / "docs/g9.2/cases.json")
    assert sha(ORM / "cases.json") == cases["existing"]["sha256"]
    assert len(old) == 10 and len(cases["cases"]) == 18
    matrix = report("matrix")
    back = report("baseline91")
    assert (matrix["format"], matrix["combinations"], matrix["variants"]) == (2, 18, 84)
    assert (back["format"], back["combinations"], back["variants"]) == (1, 9, 30)
    assert back["rejected_format2"] and matrix["sessions_after"] == back["sessions_after"] == 0
    assert set(matrix["clients"]) == set(back["clients"]) == {"linq", "dapper", "tedious"}
    for client, rows in matrix["clients"].items():
        prior = back["clients"][client]
        assert rows[:10] == prior[:10]
        for i, (row, original, expected) in enumerate(zip(rows, prior, old + cases["cases"], strict=True)):
            assert row["metadata"] and row["verifiedRows"] == len(expected["rows"])
            if i < 10:
                assert (row["code"], row["args"]) == (expected["code"], expected["args"])
            else:
                assert row["id"] == original["id"] == expected["id"] and original["error"] == 50001
            if client == "linq":
                assert row["command"] and row["command"] == original["command"]
                if i == 8:  # EF reuses @p when both Skip and Take are 2.
                    assert expected["args"] == [2, 2] and row["command"]["types"] == ["Int32"]
                    assert "OFFSET @p ROWS FETCH NEXT @p ROWS ONLY" in row["command"]["sql"]
                else:
                    assert len(row["command"]["types"]) == len(expected["args"])
    app = report("catalog-v1")
    assert app["passed"] and (app["combinations"], app["variants"]) == (9, 30)
    assert app["guard"] == {"rejected": 10, "recovered": True}
    assert report("legacy")["profiles"] == load(BASE.parent / "44854f0/clients.json")["profiles"]
    previous = load(BASE.parent / "4271fb7/comparison.json")["profiles"]
    assert report("format1")["profiles"] == previous
    new = report("comparison")["profiles"]["catalog-v1"]
    for a, b in zip(new["dotnet"]["cases"], previous["catalog-v1"]["dotnet"]["cases"], strict=True):
        assert (a["command"], a["label"]) == (b["command"], b["label"])
        assert a["matched"] == (a["label"] != "raw-value")
    assert sum(r["client"] == "EF Core LINQ" and r["matched"] for r in new["dotnet"]["cases"]) == 5
    assert sum(r["matched"] for r in new["tedious"]["cases"]) == 2


def check_guards():
    tls = report("reload")
    assert (tls["epochs"], tls["sessions_after"]) == ([1, 2, 3], 0)
    for name in ("disabled", "unchanged", "idle_closed", "active_completed", "login_resumed",
                 "signals_coalesced", "prevented_reuse", "cancelled", "disconnect", "shutdown_during_probe"):
        assert tls[name] is True
    assert len(tls["rejected"]) == 9 and len(tls["drift"]) == 6
    assert tls["bounds"] == dict(nullInt=True, extremes=True, duplicateInit=50001, recovered=True,
                                 top=1000, partial=1000, overflow=50002, closed=True)
    overlap = report("overlap")
    assert overlap["revision"] == report("manifest")["observer_revision"]
    assert overlap["sha256"]["gateway"] == tls["sha256"]["gateway"]
    assert set(overlap["sha256"].values()) <= (
        set(report("manifest")["inputs"].values()) | {tls["sha256"]["gateway"]})
    assert overlap["retired_name_rejected_then_fresh_name_accepted_same_physical_column"]
    assert [r["action"] for r in overlap["replay"]] == ["added", "renamed"]
    for epoch, event in enumerate(overlap["replay"], 1):
        assert (event["prior_epoch"], event["current_epoch"]) == (epoch, epoch + 1)
        assert event["live_old_transaction_after_publish"] and event["prelogin_resumed"] and event["idle_closed"]
        assert event["old"]["metadata"] and event["old"]["closed"] and not event["sessions_after"]
        assert event["old"]["rows"] == event["verified_new_rows"] == 1000
        assert event["old"]["done"] == [[1000, False]] and event["old"]["callback"] == "success"
        assert event["old"]["events"][:2] == ["done", "callback"]
    assert {(r["signal"], r["cause"]) for r in overlap["interruptions"]} == {
        (signal, action) for signal in ("SIGHUP", "SIGTERM") for action in ("attention", "disconnect")}
    for event in overlap["interruptions"]:
        assert event["pg_cancel_sent"] and not event["sessions_after"] and event["live_reader_during_signal"]
        out = event["outcome"]
        assert out["rows"] == 1 and not out["done"] and out["closed"] and out["callback"] != "success"
    pg = report("guards")
    assert pg["sessions_after"] == 0 and pg["tls"]
    assert pg["COUNT-92"]["counts"] == [0, 1, 1001] and pg["COUNT-92"]["cast"] == "22003"
    assert pg["COUNT-92"]["overflow"] == "simulated"
    assert pg["CACHE-92"]["stale_rejected"] and pg["CACHE-92"]["epochs"] == [1, 2]
    assert len(pg["PG-92"]["invalid_then_restored"]) == 9
    assert pg["PG-92"]["replaced"] == ["right", "left"]
    assert set(pg["sha256"].values()) <= set(report("manifest")["inputs"].values())
    assert report("matrix")["guards"] == dict(guarded=12, text=6, mixed=True, recovered=True)


def check_images(lock):
    matrix = report("observer-recheck")["matrix"]
    for kind in ("source", "offline"):
        reports = report("images")[kind]
        old, new = reports["format1"], reports["format2"]
        assert old["image"] == new["image"] == lock["images"][kind]
        assert old["passed"] and old["live"] == report("catalog-v1")["live"]
        assert old["oid_select_hit"] == [0, 1, 0] and old["rpc"] == report("reload")["bounds"]
        assert old["reads"] == {"linq": 10, "dapper": 10, "tedious": 11}
        assert old["invalidated"] == ["collation", "nullable", "inherited_write"]
        assert sum(old["tls"]["suites"].values()) == 3
        for key in ("clients", "variants", "combinations", "format", "guards", "revision", "dirty", "sessions_after"):
            assert new[key] == matrix[key], (kind, key)
        assert new["sha256"] == {k: v for k, v in matrix["sha256"].items() if k != "gateway"}
        for key, digest in old["sha256"].items():
            if key == "client":
                assert digest == report("manifest")["client"]
            else:
                assert digest in report("manifest")["inputs"].values()


def main():
    if not __debug__:
        raise SystemExit("Run without -O so all evidence checks are active")
    manifest = report("manifest")
    check_files(manifest)
    check_reads()
    check_guards()
    root = BASE / "regression"
    lock = load(root / "manifest.json")
    assert lock["criteria"] == regression.CRITERIA and lock["pg_digest"] == regression.g7_pg.PG_DIGEST
    assert lock["revision"] == manifest["revision"] and lock["sha256"]["g8"] == manifest["gateway"]
    assert lock["evidence"] == regression.lab_files(root) and lock["tools"] == regression.tool_hashes()
    assert regression.check_functional(root, lock) == lock["images"]
    check_images(lock)
    print("PASS", lock["revision"], "84 variants, history, guards, reload, both images,",
          len(lock["evidence"]), "regression artifacts")


if __name__ == "__main__":
    main()
