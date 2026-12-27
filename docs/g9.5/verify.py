#!/usr/bin/env python3
"""Offline replay of G9.5 application, regression, and timing evidence."""
import argparse
from collections import Counter
import gzip
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

if not __debug__:
    raise RuntimeError("verification requires assertions enabled")

ROOT = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "tests"))
sys.path.insert(0, str(ROOT / "tests/clients/orm"))
import g81_verify as regression
import check_scales
from g95 import ctes
from fixture95 import inventory

REV = "7aa2d043d799a3e57eb1d04296e0291c6c6b6cc7"
PLAN = "7ad398f6c5d7ca17002fb31611923258a8e39000"
GATEWAY = "33f469cddbcce3fa9c9e24ece900e3b89da334f90e4314ed2550d22a50bd2661"
SPEC = "2497923bd26454a4ff7c05214e69d0eee7f88cd88dc4cb46478fc97f0ffd3069"
BASE = ROOT / "docs/evidence/g9" / REV[:7]
HERE = BASE / "g9.5"
CLIENTS = {"linq", "dapper", "tedious"}

# Reuse the G9.4 application assertions on the same 324 cases replayed on G9.5.
# Import a private copy and point only this instance at the new evidence.
module = importlib.util.spec_from_file_location("matrix94", ROOT/"docs/g9.4/verify.py")
prior = importlib.util.module_from_spec(module)
module.loader.exec_module(prior)
V4, REV94 = prior.GATEWAY, prior.REV
prior.REV, prior.GATEWAY, prior.HERE = REV, GATEWAY, HERE
load, sha, report = prior.load, prior.sha, prior.report


def matrix(data, *, stage=6, legacy=False, old=False, image=None):
    assert data["revision"] == REV and not data["dirty"] and data["image"] == image
    assert data["stage"] == stage and data["format"] == (4 if legacy else 5)
    assert data["sessions_after"] == 0 and data["started"] <= data["finished"]
    assert data["postgres"].startswith("17.12")
    if not image:
        assert data["sha256"]["gateway"] == (V4 if old else GATEWAY)
    if legacy:
        assert data["extended_v4"]
    original = report("matrix")["clients"]
    cases = inventory()["cases"][:[0,16,24,24,32,32,32][stage]]
    extra = ctes()["cases"] if stage >= 3 else []
    assert set(data["clients"]) == CLIENTS
    assert set(data["cte"]) == (CLIENTS-{"linq"} if extra else set())
    assert data["reads"] == 324 + len(cases)*3 and data["cte_reads"] == len(extra)*2
    for mode, entries in data["clients"].items():
        assert entries[:108] == original[mode]
        additions = entries[108:] + data["cte"].get(mode, [])
        targets = cases + (extra if mode != "linq" else [])
        for actual, target in zip(additions,targets,strict=True):
            assert actual["id"] == target["id"]
            if mode != "tedious":
                [param] = actual["command"]["types"]
                assert param["name"] == "@n" and param["type"] == "Int"
            if legacy:
                assert actual["error"] == 50001 and "verifiedRows" not in actual
                continue
            n = len(target["rows"])
            assert actual["metadata"] and actual["verifiedRows"] == n
            if mode == "tedious":
                assert actual["done"] == [["in",n,True],["proc",None,False,0]]
        if stage >= 4 and not legacy:
            counts = [e["verifiedRows"] for e in entries]
            assert (len(counts), sum(counts), counts.count(0)) == (140,288,35)


def origins(description):
    assert description == dict(rows=[[0, 5], [0, 4], [0, 3]], oid=23, typmod=-1,
                               base=["orders.1", "shipments.2"], no_origin=["scalar", "count", "max"])


def application(manifest):
    prior.application()
    selected = report("matrix95")
    matrix(selected)
    for stage in range(6):
        prefix = report(f"stage{stage}")
        matrix(prefix,stage=stage)
        for mode,rows in prefix["clients"].items():
            assert rows == selected["clients"][mode][:len(rows)]
        if stage >= 3:
            assert prefix["cte"] == selected["cte"]
    for name in ("base95","legacy95"):
        matrix(report(name),legacy=True,old=name=="base95")
    original = report("original94")
    assert original["revision"] == REV and original["sha256"]["gateway"] == V4
    assert original["reads"] == 324 and original["clients"] == report("matrix")["clients"]
    remap = report("renamed95")
    matrix(remap)
    assert remap["remap"] and remap["clients"] == selected["clients"] and remap["cte"] == selected["cte"]
    guards = report("guards95")
    assert guards["predicates"]["rejected"] == [
        "sibling", "shadow", "fk-under-or", "missing-column", "outer-fallback", "missing-edge",
        "literal-two", "skip-parent", "reverse-in", "missing-param", "extra-param", "duplicate-param",
    ]
    assert guards["cte"]["rejected"] == [
        "self", "forward", "duplicate-cte", "duplicate-output", "not-exported", "unused", "multiple", "write",
    ]
    assert guards["predicates"]["counters"] == [18,12,0]
    assert guards["cardinality"]["counters"] == [3,0,1] and guards["cardinality"]["errors"] == [50002]
    assert guards["cte"]["counters"] == [1,8,0]
    rpc = report("rpc95")
    assert rpc["arguments"] == 112 and rpc["sessions_after"] == 0
    assert rpc["sha256"]["gateway"] == manifest["lab_gateway"]
    slots = dict(R27=2,R28=2,R29=1,R30=3,R31=1,R32=1,R33=2,R34=1,T1=1,T2=1)
    unique = set()
    for client in CLIENTS:
        params = rpc["clients"][client]
        expected = selected["clients"][client][108:] + selected["cte"].get(client,[])
        assert set(params) == {e["id"] for e in expected}
        for row in expected:
            p = params[row["id"]]
            unique.add((p["session"], p["request"]))
            assert p["rpc_nometadata"] == (client!="tedious") and not p["nocount"]
            assert p["pg_slots"] == slots[row["id"].split(".")[0]]
            assert p["verified_rows"] == row["verifiedRows"]
            assert (p["ordinal"], p["token"], p["max_bytes"], p["kind"]) == (1,"0x26",4,"Int")
    assert len(unique) == 112
    pg = report("pg95")
    describe = report("describe95")
    assert describe["tls"] and describe["sessions_after"] == 0
    origins(describe["RowDescription"])
    origins(pg["RowDescription"])
    explain = report("plans95")
    assert explain["orders"] == 10000 and explain["validated_cache_hits"] == 4
    assert explain["tls"] and explain["sessions_after"] == 0
    assert set(explain["plans"]) == {"R16", "R17", "R32", "R34"}
    for shapes in explain["plans"].values():
        assert set(shapes) == {"custom", "generic"}
        for row in shapes.values():
            assert row["plan"]["Actual Loops"] == 1 and row["execution_ms"] > 0
    diagnostics = report("diagnose5")
    assert diagnostics["orders"] == 10_000 and diagnostics["diagnostic_only"] and diagnostics["tls"]
    assert diagnostics["sessions"] == 1 and diagnostics["format"] == 5 and diagnostics["client"] == "tedious"
    assert diagnostics["sha256"]["observer"] == sha(ROOT/"docs/g9.5/diagnose.py")
    assert diagnostics["sha256"]["catalog"] == manifest["catalog"]
    assert set(diagnostics["gateway"]) == {"S0", "S4", "S6"}
    for stage, run in diagnostics["gateway"].items():
        assert diagnostics["sha256"][stage] == report("steps")[stage]["binary"]
        assert run["sessions_after"] == 0
        for i, (request, n) in enumerate(zip(run["requests"], (501,501,900,900), strict=True)):
            assert request["code"] == ("R16v5" if i < 2 else "R17v5")
            assert request["pg"]["rows"] == request["tds"]["rows"] == n
            assert request["pg"]["select_hit"] == i % 2
    assert pg["tls"] and pg["sessions_after"] == 0
    assert pg["SCALAR-95"]["cardinality"] == "21000" and pg["SCALAR-95"]["count_overflow"] == "simulated"
    assert pg["PG-95"]["concurrent_reverse"] and pg["PG-95"]["inherited_row_excluded"]
    assert pg["PG-95"]["before"]["oid"] != pg["PG-95"]["after"]["oid"]
    assert pg["CACHE-95"]["changed_oid"] and pg["CACHE-95"]["stale_epoch_rejected"]
    assert pg["STREAM-95"]["rows"] == [1000,1001]
    for name in ("stream95","back95","extend95","reload95","overlap95","guards95"):
        assert report(name)["sha256"]["gateway"] == GATEWAY
    stream = report("stream95")
    assert stream["cancelled_active_cte"] and stream["sessions_after"] == 0
    assert (stream["successful_reads"],stream["successful_rows"],stream["expected_failures"]) == (18,4670,5)
    live = report("reload95")
    assert live["epochs"] == [1,2,3] and live["sessions_after"] == 0
    assert len(live["rejected"]) == 16 and len(live["drift"]) == 8
    assert len(report("overlap95")["interruptions"]) == 4
    extension = report("extend95")
    assert extension["sessions_after"] == 0
    for key, total in (("six",396),("seven",420)):
        small,large = extension[key]
        assert small["matrix"] + large["matrix"] == total
        assert small["cte"] + large["cte"] == (16 if key=="seven" else 0)
        for mode in CLIENTS:
            assert small["clients"][mode] + large["clients"][mode] == selected["clients"][mode][:total//3]
    assert set(extension["additional"]) == {"logical","quoted","seven","six","unlinked"}
    back = report("back95")
    assert back["sha256"]["old"] == V4
    for r,n,total in zip(back["runs"], (3,9), (30,294), strict=True):
        assert r["customers"] == r["drained_rows"] == n and r["reads"] == total
        assert r["ready_while_draining"] == 503 and r["refused_new"] and r["rejected_format5"]
        assert r["sessions_after"] == 0 and len(r["snapshots"]) == 4 and len(set(r["snapshots"])) == 1
        start = 0 if n == 3 else 10
        for mode in CLIENTS:
            assert r["clients"][mode] == selected["clients"][mode][start:start+total//3]


def check_images(lock, images):
    for kind in ("source","offline"):
        views=images[kind]
        assert set(views)=={f"format{i}" for i in range(1,6)}
        assert all(v["image"]==lock["images"][kind] for v in views.values())
        old=views["format1"]
        assert old["passed"] and old["reads"]=={"linq":10,"dapper":10,"tedious":11}
        assert old["invalidated"]==["collation","nullable","inherited_write"]
        for i,key in ((2,"matrix92"),(3,"matrix93"),(4,"matrix"),(5,"matrix95")):
            data=views[f"format{i}"]
            original=report(key)
            assert data["clients"]==original["clients"]
            assert data["sha256"]=={k:v for k,v in original["sha256"].items() if k!="gateway"}
        prior.matrix(views["format4"],prior.inventory(),image=lock["images"][kind])
        matrix(views["format5"],image=lock["images"][kind])
        assert views["format5"]["cte"] == report("matrix95")["cte"]


def historical():
    folder=BASE/"regression"
    lock=load(folder/"manifest.json")
    assert lock["revision"]==REV and lock["sha256"]["g8"]==GATEWAY
    assert lock["criteria"]==regression.CRITERIA and lock["pg_digest"]==regression.g7_pg.PG_DIGEST
    assert lock["tools"]==regression.tool_hashes() and lock["evidence"]==regression.lab_files(folder)
    assert regression.check_functional(folder,lock)==lock["images"]
    history=load(folder/"functional/coverage.json")
    assert load(folder/"checks.json")=={k:v for k,v in history.items() if k!="ignored"}
    jobs=history["checks"]
    assert len(jobs)==53 and all(v[-1]["exit"]==0 for v in jobs.values())
    assert len(jobs["rust"][-1]["passed"])==286 and jobs["python"][-1]["passed"]==70
    features=report("features")
    assert len(features["passed"])==286 and len(features["ignored"])==12
    assert features["revision"]==REV and set(features["ignored"])==set(features["fixtures"])
    for f in features["fixtures"].values():
        if f.endswith(".json"):
            assert report(f[:-5])["sessions_after"]==0
        else:
            assert jobs[f][-1]["exit"]==0
    check_images(lock,report("images"))
    return lock


def verify_files(manifest):
    assert manifest["revision"]==REV and manifest["plan"]==PLAN
    assert manifest["gateway"]==GATEWAY
    reports={str(p.relative_to(HERE)) for p in HERE.rglob("*") if p.is_file() and p!=HERE/"manifest.json"}
    assert set(manifest["reports"])==reports
    for section,root in (("inputs",ROOT),("reports",HERE)):
        for name,digest in manifest[section].items():
            path=root/name
            assert path.resolve().is_relative_to(root.resolve()) and sha(path)==digest,name
    for name,value in manifest["observers"].items():
        assert sha(ROOT/name)==value,name
    assert manifest["client"]==report("matrix")["sha256"]["client"]


def development(steps):
    assert set(steps) == {f"S{i}" for i in range(7)}
    assert steps["S6"] == dict(revision=REV, binary=GATEWAY, observations=420, cte=16)
    for i in range(6):
        record = steps[f"S{i}"]
        path = HERE / "development" / f"s{i}.json"
        data = load(path)
        assert record["original_sha256"] == sha(path)
        assert data["stage"] == i and not data["dirty"] and not record["dirty"]
        assert data["revision"] == record["development_checkout"]
        if i:
            assert record["revision"] == data["revision"]
        assert data["sha256"]["gateway"] == record["binary"]
        assert data["reads"] == record["observations"] and data["cte_reads"] == record["cte"]
        assert record["frozen_replay"] == f"stage{i}.json"
        replay = report(f"stage{i}")
        assert data["clients"] == replay["clients"] and data["cte"] == replay["cte"]
        assert record["client_reads"] == {k:len(v) for k,v in data["clients"].items()}


def check_binaries(meta, steps, stage, profile):
    assert meta["stage"] == stage and meta["profile"] == "g95:" + profile
    assert meta["schema"] == 3 and meta["spec"] == SPEC
    keys = {s["baseline"] for s in meta["plan"]} | {"B"}
    hashes, revisions = (meta["inputs"][k] for k in ("hashes", "revisions"))
    assert hashes.keys() == revisions.keys() == keys
    for key in keys:
        if key == "v4":
            assert profile == "control" and (hashes[key], revisions[key]) == (V4, REV94)
        else:
            expected = steps[f"S{stage}" if key == "B" else key]
            assert expected["binary"] == hashes[key] and expected["revision"] == revisions[key]


def check_fixture(fixture, step):
    n = step["orders"]
    seven = step["format"] == 5
    sizes = dict(customers=109, products=6, regions=2, orders=n, payments=2*n,
                 order_lines=2*n-(200 if seven else 0))
    if seven:
        sizes["shipments"] = n
    assert {k: v[0] for k, v in fixture.items()} == sizes
    assert all(len(v[1]) == 64 for v in fixture.values())


def check_oracle(row, answers):
    step, sample = row["step"], row["sample"]
    key = step["code"].removesuffix("v4").removesuffix("v5")
    args = [-32768, 6] if key == "R12" else [step["n"]]
    raw = json.dumps(dict(id=key, args=args, rows=answers[key]), ensure_ascii=False).encode()
    assert hashlib.sha256(raw).hexdigest() == sample["oracle"], key
    assert len(answers[key]) == step["rows"]


def verify_profiles(binary, manifest):
    folder, runs, steps = HERE/"bench", report("benchmarks"), report("steps")
    development(steps)
    expected = {profile.replace("regression","reg")+str(i):(profile, i, n)
                for profile, counts in check_scales.SCHEDULE.items()
                for i,n in enumerate(counts) if n}
    assert runs.keys() == expected.keys()
    answers = check_scales.expected()
    datasets, machines = {}, {}
    # The previous partial full run is not a source of any samples.
    restart = report("restart")
    assert restart["discarded"]["done"] == 360 and restart["discarded"]["total"] == 476
    assert len(restart["discarded_groups"]) == 19
    checked_null = False
    for name, (profile,stage,total) in expected.items():
        src = folder/name
        meta = load(src/"manifest.json")
        assert len(meta["plan"]) == total == runs[name]["runs"]
        check_binaries(meta, steps, stage, profile)
        done = load(src/"progress.json")
        assert done["phase"] == "done" and done["done"] == done["total"] == total
        attempts = load(src/"attempts.json")
        assert attempts[0]["resume"] is False and all(a["resume"] for a in attempts[1:])
        assert runs[name]["attempts"] == len(attempts)
        assert runs[name]["elapsed_wall_s"] == done["utc"] - attempts[0]["utc"]
        assert runs[name]["budget_s"] == sum(s["duration"]+s["warm"] for s in meta["plan"])
        fixture = load(src/"fixture.json")
        step = meta["plan"][0]
        check_fixture(fixture, step)
        assert datasets.setdefault(step["orders"],fixture) == fixture
        settings = meta["inputs"]
        assert settings["pg"] == 170012 and settings["pin_pg"] is True
        assert settings["affinity"].split() == ["Cpus_allowed_list:", "0-4"]
        machine = settings["machine"]
        assert machines.setdefault(profile == "full", machine) == machine
        if profile == "full":
            assert restart["discarded_machine"] == machines[False] != machine
            assert restart["full_manifest"] == sha(src/"manifest.json")
        tools = settings["tools"]
        assert tools["posql-bench"] == manifest["runner" if stage == 6 else "prior_runner"]
        client = manifest["client"] if stage == 6 else report(f"development/s{stage}")["sha256"]["client"]
        assert tools["tests/clients/orm/efcore/bin/Release/net10.0/PoSQL.Orm.dll"] == client
        for path,digest in tools.items():
            if not path.endswith("PoSQL.Orm.dll") and path != "posql-bench":
                assert sha(ROOT/path) == digest
        summary = load(src/"summary.json")
        assert runs[name]["status"] == dict(Counter(c["status"] for c in summary["cells"]))
        assert sum(r["n"] for r in summary["observations"]) == runs[name]["queries"]
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp)
            for path in src.glob("*.json"):
                shutil.copyfile(path,dest/path.name)
            raw = dest/"samples.jsonl"
            with gzip.open(src/"samples.jsonl.gz","rb") as gz, raw.open("wb") as out:
                for line in gz:
                    row = json.loads(line)
                    check_oracle(row,answers)
                    if not checked_null and row["step"]["code"] == "R34":
                        altered = check_scales.expected()
                        next(r for r in altered["R34"] if r[1] is None)[1] = 0
                        refused(lambda:check_oracle(row,altered))
                        checked_null = True
                    out.write(line)
            subprocess.run([binary,"verify",dest],check=True)
            if name == "reg5":
                pause = report("pause")
                progress = pause["progress"]
                failure = load(src/"failure-1.json")
                assert failure["progress"] == progress and progress["phase"] == "paused"
                assert len(attempts) == 2 and progress["done"] == 35 and progress["total"] == total
                assert attempts[0]["utc"] <= progress["utc"] <= failure["utc"] <= attempts[1]["utc"] <= done["utc"]
                assert progress["step"] == meta["plan"][34] and progress["step"]["side"] == "A"
                assert meta["plan"][35]["side"] == "B" and progress["step"]["group"] == 2
                assert pause["rejected"] == dict(revision="completed or mismatched run",
                    path="completed or mismatched run", dataset="different lab data", samples="group")
                with raw.open("rb") as rows:
                    group = b"[" + b",".join(next(rows).rstrip(b"\n") for _ in range(27)) + b"]"
                assert hashlib.sha256(group).hexdigest() == pause["completed_group"]
            if name == "quick5":
                rows = raw.read_bytes().splitlines(keepends=True)
                damaged = json.loads(rows[0])
                damaged["sample"]["samples_us"].pop()
                rows[0] = (json.dumps(damaged)+"\n").encode()
                raw.write_bytes(b"".join(rows))
                seal = load(dest/"checksums.json")
                seal["samples.jsonl"] = sha(raw)
                (dest/"checksums.json").write_text(json.dumps(seal))
                rejected = subprocess.run([binary,"verify",dest],capture_output=True)
                assert rejected.returncode and b"incomplete or mismatched samples" in rejected.stderr
    assert checked_null
    print("PASS BENCH-95 rejected changed NULL and truncated timing data with recomputed checksum")


def refused(operation):
    try:
        operation()
    except (AssertionError, ValueError):
        return
    raise RuntimeError("damaged evidence accepted")


def negative_checks(lock):
    missing = report("matrix95")
    missing["clients"]["tedious"].pop()
    refused(lambda:matrix(missing))
    missing = report("matrix95")
    missing["cte"]["dapper"].pop()
    refused(lambda:matrix(missing))
    duplicate = report("matrix95")
    reads = duplicate["clients"]["dapper"]
    reads[-1] = reads[-2]
    refused(lambda:matrix(duplicate))
    swapped = report("matrix95")
    reads = swapped["clients"]["linq"]
    reads[-2], reads[-1] = reads[-1], reads[-2]
    refused(lambda:matrix(swapped))
    description = report("describe95")["RowDescription"]
    description["base"].pop()
    refused(lambda:origins(description))
    wrong = report("manifest")
    wrong["inputs"]["Cargo.lock"] = "0"*64
    refused(lambda:verify_files(wrong))
    images = report("images")
    images["source"]["format5"]["image"] = images["offline"]["format5"]["image"]
    refused(lambda:check_images(lock,images))
    path = HERE/"bench"/"full6"
    meta = load(path/"manifest.json")
    meta["inputs"]["revisions"]["S2"] = "0"*40
    refused(lambda:check_binaries(meta,report("steps"),6,"full"))
    fixture = load(path/"fixture.json")
    fixture["shipments"][0] += 1
    refused(lambda:check_fixture(fixture,meta["plan"][0]))
    print("PASS rejected missing, duplicate, reordered reads, missing source, missing CTE, altered lock, "
          "swapped image, wrong baseline and fixture")


if __name__=="__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bench",type=Path,default=ROOT/"target/release/posql-bench")
    args = parser.parse_args()
    manifest = report("manifest")
    verify_files(manifest)
    assert sha(ROOT/"tests/performance/workloads/g95.toml") == sha(ROOT/"docs/g9.5/bench.toml") == SPEC
    check_scales.check_schedule()
    application(manifest)
    negative_checks(historical())
    print("PASS G9.5 functional evidence, 420 reads + 16 CTE, 53 checks, 2 images x 5 formats")
    verify_profiles(args.bench.resolve(),manifest)
    print("PASS BENCH-95 evidence replay. See benchmarks.json for performance decisions.")
