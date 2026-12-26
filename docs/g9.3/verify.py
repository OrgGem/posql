#!/usr/bin/env python3
"""Offline consistency check for the G9.3 lab, including both image IDs and the 53 checks."""
from pathlib import Path
import hashlib
import json
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests"))
import g81_verify as regression

REV = "b439cd317a5bc35feec65fae0b802e215885a976"
BASE = ROOT / "docs/evidence/g9" / REV[:7]
LAB = BASE / "g9.3"
ORM = ROOT / "tests/clients/orm"
CLIENTS = {"linq", "dapper", "tedious"}


def load(path):
    return json.loads(path.read_text())


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def report(name):
    return load(LAB / f"{name}.json")


def inputs(manifest):
    assert manifest["revision"] == REV and manifest["plan"] == "ef93624169b96b6d6eb88852cd3f826038a6595f"
    assert manifest["reports"].keys() == {p.name for p in LAB.glob("*.json") if p.name != "manifest.json"}
    for section, folder in (("inputs", ROOT), ("reports", LAB)):
        for name, expected in manifest[section].items():
            assert sha(folder / name) == expected, name
    assert manifest["gateway"] == report("matrix")["sha256"]["gateway"]
    assert report("baseline92")["sha256"]["gateway"] == load(
        BASE.parent / "addb279/g9.2/matrix.json")["sha256"]["gateway"]
    assert report("baseline91")["sha256"]["gateway"] == load(
        BASE.parent / "4271fb7/catalog-v1.json")["sha256"]["gateway"]
    for file in LAB.glob("*.json"):
        entry = load(file)
        if "sha256" not in entry:
            continue
        assert entry.get("revision", REV) == REV and not entry.get("dirty"), file
        for key, digest in entry["sha256"].items():
            if key == "gateway" and file.stem in ("baseline91", "baseline92"):
                continue
            if key == "client" and file.stem in ("stream93", "overlap92", "overlap93"):
                source = "stream93" if file.stem == "stream93" else "overlap92"
                assert digest == sha(ORM / "tedious" / f"{source}.mjs")
            elif key in ("gateway", "client", "lab_binary", "sql_client"):
                assert digest == manifest[{"sql_client": "client"}.get(key, key)], (file, key)
            else:
                assert digest in manifest["inputs"].values(), (file, key)
    assert not manifest["dirty"] and manifest["catalog"] == report("matrix")["stage_hashes"]["catalog"]
    assert report("features")["revision"] == REV and len(report("features")["passed"]) == 209
    assert len(report("features")["ignored"]) == 10
    return manifest


def reads():
    v1 = load(ORM / "cases.json")
    v2 = load(ROOT / "docs/g9.2/cases.json")["cases"]
    v3 = load(ROOT / "docs/g9.3/cases.json")
    assert [len(v1), len(v2), len(v3["cases"])] == [10, 18, 32]
    assert all(sha(ROOT/"docs/g9.3"/i["file"]) == i["sha256"] for i in v3["existing"])
    result = report("matrix")
    back = report("baseline92")
    assert back["rejected_format3"] and back["variants"] == 84 and back["sessions_after"] == 0
    assert result["format"] == 3 and result["sessions_after"] == 0
    assert (result["combinations"], result["variants"]) == (42, 180)
    assert set(result["clients"]) == CLIENTS
    assert result["tedious_use_utc"] == {"UTC": True, "Asia/Ho_Chi_Minh": False}
    alt = report("alternate")
    assert alt["remapped"] == ["Product.Items", "Mixed SKU"]
    assert alt["stage_hashes"]["catalog"] != result["stage_hashes"]["catalog"]
    assert result["stage_hashes"]["catalog"] == sha(ROOT / "crates/posql-catalog/src/lab-v3.toml")
    assert alt["clients"] == result["clients"] and alt["guards"] == result["guards"]
    assert alt["guard_executions"] == result["guard_executions"] == 19
    wire = report("types")
    assert wire["sessions_after"] == 0 and wire["build_feature"] == "posql-server/catalog-lab"
    for mode in CLIENTS:
        rows = result["clients"][mode]
        assert rows[:28] == back["clients"][mode][:28] == report("matrix92")["clients"][mode]
        assert rows[:10] == report("baseline91")["clients"][mode][:10]
        assert all(r["error"] == 50001 for r in report("baseline91")["clients"][mode][10:])
        assert len(wire["clients"][mode]) == 32
        assert sum(map(len, wire["clients"][mode].values())) == 64
        for i, (row, old, expected) in enumerate(zip(rows, back["clients"][mode],
                                                  v1 + v2 + v3["cases"], strict=True)):
            assert row["verifiedRows"] == len(expected["rows"]) and row["metadata"]
            if i < len(v1):
                assert (row["code"], row["args"]) == (expected["code"], expected["args"])
                continue
            assert row["id"] == old["id"] == expected["id"]
            if i < 28:
                continue
            assert old["error"] == 50001 and "error" not in row
            args = wire["clients"][mode][row["id"]]
            assert len(args) == len(expected["args"])
            if row["id"].startswith("R08"):
                assert args[1 if mode == "tedious" else 0][1:] == (
                    ["0x6a", 9] if mode == "tedious" else ["0x6c", 17])
            if mode != "tedious":
                assert row["command"] == old["command"]
                assert len(row["command"]["types"]) == len(args)
            else:
                assert row["done"] == [["in", row["verifiedRows"], True], ["proc", None, False, 0]]
    included = set()
    for index, (extra, combinations, variants) in enumerate([
            ([], 18, 84), (["R07", "R11", "R12"], 27, 120), (["R08"], 30, 132),
            (["R09"], 33, 144), (["R10"], 36, 156), (["R13", "R14"], 42, 180)]):
        step = report(f"step{index}")
        included.update(extra)
        assert (step["step"], step["combinations"], step["variants"]) == (index, combinations, variants)
        assert step["sessions_after"] == 0
        for mode, rows in result["clients"].items():
            assert step["clients"][mode] == rows[:28] + [r for r in rows[28:] if r["id"][:3] in included]
    assert report("matrix91")["passed"] and report("matrix91")["variants"] == 30
    assert report("baseline91")["rejected_format2"]
    assert report("matrix92")["variants"] == 84 and report("matrix92")["combinations"] == 18
    assert report("matrix92")["sessions_after"] == 0
    for name, hits in [("static", 0), ("comparison1", 3), ("comparison2", 5), ("comparison3", 5)]:
        profiles = report(name)["profiles"]
        assert set(profiles) == ({"customers-v1", "sales-v2"} if name == "static" else {"catalog-v1"})
        for p in profiles.values():
            probes = p["dotnet"]["cases"]
            linq = [r for r in probes if r["client"] == "EF Core LINQ"]
            assert len(linq) == 5 and sum(bool(r["matched"]) for r in linq) == hits
            raw, = [r for r in probes if r["label"] == "raw-value"]
            assert raw["error"] == (None if name == "static" else 50001)
    assert report("comparison3")["profiles"] == report("comparison2")["profiles"]


def limits():
    guards = report("matrix")["guards"]
    assert guards == report("matrix")["civil_guards"] == report("guards")["wire"]
    assert guards["typedNulls"] == 13 and guards["skippedOverflow"]
    assert guards["rejected"] == 11 and guards["recovered"]
    assert guards["full"]["verifiedRows"] == 6 and guards["empty"]["verifiedRows"] == 0
    assert guards["full"]["metadata"] and guards["empty"]["metadata"]
    pg = report("pg93")
    assert pg["tls"] and pg["sessions_after"] == 0
    assert all(pg["compiler_pg"].values()) and "decimal_rounding" in pg["compiler_pg"]
    assert report("expressions")["postgres"] == pg["compiler_pg"]
    assert set(pg["PG-93"]["invalid_then_restored"]) == {
        "not_valid", "other_column", "weakened", "length", "utf16", "scale",
        "timestamp_precision", "nullable", "select_revoked", "inherited_write"}
    assert pg["PG-93"]["non_utf8_rejected"] and pg["PG-93"]["origin_rejections"]
    assert pg["adapter"]["max_decimal_precision"] == 38 and pg["adapter"]["datetime2_scales"] == list(range(7))
    assert pg["CACHE-93"]["reuse_with_null"] and "epoch" in pg["CACHE-93"]["invalidated"]
    assert len(report("pg92")["PG-92"]["invalid_then_restored"]) == 9
    stream = report("stream93")
    assert stream["sessions_after"] == 0 and stream["expected_failures"] == 3
    assert stream["independent_join_reads"] == 5
    for mode, counts in dict(bytes=[215, 215, 215, 214], rows=[1000, 1000, 1000], early=[0], recover=[1]).items():
        checks = stream["clients"][mode]["reports"]
        assert [c["rows"] for c in checks] == counts
        assert not any(c["error"] for c in checks[:-1])
        if mode == "bytes":
            assert [c["rowBytes"] for c in checks[:3]] == [1048575, 1048576, 1048576]
        if mode != "recover":
            assert checks[-1]["error"] == 50002 and checks[-1]["closedAfterError"]
        else:
            assert checks[-1]["error"] is None


def sessions():
    for v in (2, 3):
        reload = report(f"reload9{v}")
        assert reload["format"] == v and reload["epochs"] == [1, 2, 3] and reload["sessions_after"] == 0
        assert all(reload[k] for k in ("disabled", "unchanged", "idle_closed", "active_completed", "login_resumed",
                                      "signals_coalesced", "prevented_reuse", "cancelled", "disconnect",
                                      "shutdown_during_probe"))
        assert "version" in reload["rejected"] and len(reload["drift"]) == 6
        if v == 3:
            assert {"price", "width", "scale"} <= set(reload["rejected"])
        assert reload["bounds"]["overflow"] == 50002 and reload["bounds"]["closed"]
        overlap = report(f"overlap9{v}")
        assert overlap["format"] == v and overlap["retired_name_rejected_then_fresh_name_accepted_same_physical_column"]
        assert [r["action"] for r in overlap["replay"]] == ["added", "renamed"]
        for e in overlap["replay"]:
            assert e["live_old_transaction_after_publish"] and e["prelogin_resumed"] and e["idle_closed"]
            assert e["old"]["rows"] == e["verified_new_rows"] == 1000 and not e["sessions_after"]
            assert e["old"]["done"] == [[1000, False]] and e["old"]["callback"] == "success"
        assert {(r["signal"], r["cause"]) for r in overlap["interruptions"]} == {
            (sig, action) for sig in ("SIGHUP", "SIGTERM") for action in ("attention", "disconnect")}
        for e in overlap["interruptions"]:
            assert e["pg_cancel_sent"] and e["live_reader_during_signal"] and not e["sessions_after"]
            assert e["outcome"]["rows"] == 1 and not e["outcome"]["done"] and e["outcome"]["closed"]


def case_table():
    result = report("matrix")
    observed = result["clients"]
    expected = (load(ORM / "cases.json") + load(ROOT / "docs/g9.2/cases.json")["cases"]
                + load(ROOT / "docs/g9.3/cases.json")["cases"])
    rows = []
    for mode, checks in observed.items():
        indices = {}
        prior = report("baseline92")["clients"][mode]
        for check, original, case in zip(checks, prior, expected, strict=True):
            code = case.get("id")
            if not code:
                group = case["code"]
                indices[group] = indices.get(group, 0) + 1
                code = f"{group}.{indices[group]:02}"
            token = "DONEINPROC+DONEPROC" if "done" in check else "client completed"
            assert check["metadata"] and len(case["rows"]) == check["verifiedRows"] and "error" not in check
            rows.append([mode, code, original.get("error"), "pass", "read_and_check", None, check.get("error"),
                         check["metadata"], len(case["rows"]), check["verifiedRows"], token,
                         result["sessions_after"]])
    fields = ["client", "id", "baseline_error", "state", "phase", "expected_error", "observed_error",
              "metadata_verified", "expected_rows", "verified_rows", "completion_observed", "sessions_after_group"]
    return {"columns": fields, "rows": rows, "source": ["matrix.json", "baseline92.json"]}


def normalized(report_data):
    """Only the top-level timestamps differ between consecutive runs."""
    return {k: v for k, v in report_data.items() if k not in {"started_utc", "finished_utc"}}


def replay():
    checks = report("confirmation")["checks"]
    assert set(checks) == {"alternate", "baseline91", "baseline92", "comparison1", "comparison2",
                           "comparison3", "matrix", "matrix91", "matrix92", "overlap92", "overlap93",
                           "pg92", "pg93", "reload92", "reload93", "static", "stream93",
                           *(f"step{i}" for i in range(6))}
    for name, entry in checks.items():
        assert entry["exit"] == 0 and entry["started_utc"] <= entry["finished_utc"]
        # Each repeated JSON is represented as the first payload plus the new timestamps.
        repeated = normalized(report(name)) | entry["timestamps"]
        assert normalized(repeated) == normalized(report(name))
        assert set(entry["timestamps"]) <= {"started_utc", "finished_utc"}
        stable = json.dumps(repeated, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
        assert hashlib.sha256(stable.encode()).hexdigest() == entry["canonical_sha256"], name


def supplemental():
    base = report("baseline92")["sha256"]["gateway"]
    cross, edges, back = (report(n) for n in ("cross", "edges", "back"))
    assert cross["baseline_sha256"] == back["baseline_sha256"] == base
    for extra in (cross, edges, back):
        assert extra["revision"] == REV and extra["dirty"] is False and extra["sessions_after"] == 0
        assert extra["started_utc"] <= extra["finished_utc"]
    for name, tests in cross["base"].items():
        old = name in {"g92_format2", "g93_format2"}
        assert len(tests["cases"]) == 14
        assert tests["metrics"] == dict(started=2 if old else 14, rejected=12 if old else 0, failed=0)
        for key, case in tests["cases"].items():
            if old and key not in {"before", "after"}:
                assert case["error"] == 50001 and not case["verifiedRows"]
            else:
                assert case["done"] and case["metadata"]
    assert cross["base"]["g92_format2"] == cross["base"]["g93_format2"]
    assert set(cross["base"]) == {"g92_format2", "g93_format2", "g93_format3"}
    for group, n in [("catalog", 9), ("physical", 4)]:
        mapping = cross["mapping"][group]
        assert len(mapping) == n
        for entry in mapping.values():
            assert entry["exit_code"] != 0 and not entry["published"]
            if group == "physical":
                assert entry["ready"] == [503, 200]
    expressions = cross["expressions"]
    for name in ["underflow", "overflow"]:
        assert expressions[name]["metrics"] == dict(started=1, rejected=0, failed=1)
        assert expressions[name]["cases"][name] == dict(error=50002, verifiedRows=0)
    logical = expressions["truth_and_guards"]
    assert len(logical["cases"]) == 25 and logical["metrics"] == dict(started=17, rejected=8, failed=0)
    for first in "FUT":
        for second in "FUT":
            case = logical["cases"][f"truth_{first}{second}"]
            assert (case["and"], case["or"]) == (min(first, second, key="FUT".index),
                                                 max(first, second, key="FUT".index))
    assert cross["limits"]["metrics"] == dict(started=8, rejected=7, failed=0)
    cases = cross["limits"]["cases"]
    assert len(cases) == 15 and cases["after"]["done"]
    for name, limit in dict(tokens=256, bytes=8192, binds=32, columns=32, nodes=128, depth=16, **{"in": 16}).items():
        assert cases[f"{name}_{limit}"]["done"]
        assert cases[f"{name}_{limit+1}"]["error"] == 50001

    assert edges["format"] == 3 and set(edges["zones"]) == {"UTC", "Asia/Ho_Chi_Minh"}
    for zone, result in edges["zones"].items():
        assert result["useUTC"] == (zone == "UTC") and result["tedious"] == "18.6.1"
        assert (result["started"], result["rejected"], result["failed"], result["rows"]) == (18, 1, 4, 13)
        assert len(result["reads"]) == 14 and all(r["metadata"] and r["done"] for r in result["reads"])
        assert len(result["driverOnly"]) == 4
        assert all(r["belowMinRejected"] and r["aboveMaxRejected"] for r in result["driverOnly"])
        assert result["rejections"] == [dict(name="fallback17", error=50001, sameSessionRecovered=True)]
        assert len(result["overflow"]) == 4
        assert all(c["error"] == 50002 and c["closed"] and c["noMetadata"] and not c["rows"]
                   for c in result["overflow"])
    assert back["tls"] and back["variants"] == 84 and back["rejected_format3"]
    assert back["clients"] == report("matrix92")["clients"]
    for run, customers, count in zip(back["runs"], (3, 9), (30, 54), strict=True):
        assert (run["customers"], run["products"], run["product_reads"]) == (customers, 6, 32)
        assert (run["ready93"], run["draining_ready"], run["ready92"]) == (200, 503, 200)
        assert run["refused_new"] and run["drained_rows"] == customers and run["client_closed"]
        assert run["exit93"] == run["sessions_after_stop"] == run["exit92"] == run["sessions_after"] == 0
        assert run["rejected_format3"] and run["variants"] == count
        assert len(run["snapshots"]) == 3 and len(set(run["snapshots"])) == 1


def packaging(manifest):
    root = BASE / "regression"
    lock = load(root / "manifest.json")
    assert lock["criteria"] == regression.CRITERIA and lock["pg_digest"] == regression.g7_pg.PG_DIGEST
    assert lock["revision"] == REV and lock["sha256"]["g8"] == manifest["gateway"]
    assert lock["evidence"] == regression.lab_files(root) and lock["tools"] == regression.tool_hashes()
    assert regression.check_functional(root, lock) == lock["images"]
    summary = load(root / "functional/coverage.json")
    assert load(root / "checks.json") == {k: v for k, v in summary.items() if k != "ignored"}
    jobs = summary["checks"]
    assert len(jobs) == 53 and all(t[-1]["exit"] == 0 for t in jobs.values())
    assert len(jobs["rust"][-1]["passed"]) == 209 and jobs["python"][-1]["passed"] == 70
    for kind in ("source", "offline"):
        old, second, third = [report("images")[kind][k] for k in ("format1", "format2", "format3")]
        assert old["image"] == second["image"] == third["image"] == lock["images"][kind]
        assert old["passed"] and old["live"] == report("matrix91")["live"]
        assert old["oid_select_hit"] == [0, 1, 0] and old["rpc"] == report("reload92")["bounds"]
        assert old["reads"] == {"linq": 10, "dapper": 10, "tedious": 11}
        assert old["invalidated"] == ["collation", "nullable", "inherited_write"]
        assert sum(old["tls"]["suites"].values()) == 3
        for key, digest in old["sha256"].items():
            if key == "client":
                assert digest == manifest["client"]
            else:
                assert digest in manifest["inputs"].values()
        for actual, name in ((second, "matrix92"), (third, "matrix")):
            original = report(name)
            for key in ("clients", "variants", "combinations", "format", "guards", "revision", "dirty", "sessions_after"):
                assert actual[key] == original[key], (kind, name, key)
            assert actual["sha256"] == {k: v for k, v in original["sha256"].items() if k != "gateway"}
        assert third["civil_guards"] == third["guards"]
        assert third["tedious_use_utc"] == report("matrix")["tedious_use_utc"]
        assert third["stage_hashes"] == report("matrix")["stage_hashes"]


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without -O to keep evidence checks enabled")
    manifest = inputs(report("manifest"))
    reads()
    limits()
    sessions()
    supplemental()
    assert report("cases") == case_table()
    replay()
    packaging(manifest)
    print("PASS", REV, "42 combinations, 180 reads, 192 typed arguments, PG, reload, stream limits, "
          "two images and 53 regression checks")
