#!/usr/bin/env python3
"""Verify frozen G9.4 evidence from an offline checkout. No database or TDS connection."""
import argparse
from collections import Counter
import gzip
import hashlib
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
import g81_verify as regression

REV = "41839491882fa903442489f7edc61fd6038b3392"
PLAN = "d29c78c0799f7bea4995db63ff3507a630d851f7"
V3 = "eb4b174dbfe62a6eb6209b1b30a80f6949da2ab940db13aac6cf282e2c9f3d34"
GATEWAY = "0c4735c69e59d3be74302eb3c65b1b2a1ffc14ad0cc73ea13da325e4f16d3019"
BASE = ROOT / "docs/evidence/g9" / REV[:7]
HERE = BASE / "g9.4"
CLIENTS = {"linq", "dapper", "tedious"}
ORM = ROOT / "tests/clients/orm"


def load(path):
    return json.loads(path.read_text())


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def report(name):
    return load(HERE / f"{name}.json")


def inventory():
    rows = load(ORM / "cases.json")
    assert len(rows) == 10
    for v, count in [(2,18), (3,32), (4,48)]:
        folder = ROOT / f"docs/g9.{v}"
        data = load(folder / "cases.json")
        assert len(data["cases"]) == count
        for link in ([data["existing"]] if v==2 else data["existing"]):
            assert sha(folder / link["file"]) == link["sha256"]
        rows.extend(data["cases"])
    assert len(rows) == 108
    assert sum(len(row["rows"]) for row in rows) == 223
    assert sum(not row["rows"] for row in rows) == 26
    return rows


def matrix(data, oracle, *, stage=4, legacy=False, old=False, image=None):
    count = [60,76,84,92,108][stage]
    assert data["revision"] == REV and data["dirty"] is False
    assert data["stage"] == stage and data["image"] == image
    assert data["format"] == (3 if legacy else 4)
    assert data["reads"] == count*3 and data["sessions_after"] == 0
    assert data["started"] <= data["finished"] and data["postgres"].startswith("17.12")
    if not image:
        assert data["sha256"]["gateway"] == (V3 if old else GATEWAY)
    assert set(data["clients"]) == CLIENTS
    for client, entries in data["clients"].items():
        for i, (entry, expected) in enumerate(zip(entries, oracle[:count], strict=True)):
            key = "code" if i < 10 else "id"
            assert entry[key] == expected[key], (client, i)
            if i < 10:
                assert entry["args"] == expected["args"]
            if legacy and i >= 60:
                assert entry["error"] == 50001 and "verifiedRows" not in entry
                assert ("DISTINCT" in entry["reason"]) == entry["id"].startswith("R22")
                continue
            n = len(expected["rows"])
            assert entry["metadata"] and entry["verifiedRows"] == n
            if client == "tedious" and i >= 60:
                assert entry["done"] == [["in",n,True],["proc",None,False,0]]
            if client != "tedious" and i >= 60:
                [arg] = entry["command"]["types"]
                assert arg["type"] == "Int" and "SELECT" in entry["command"]["sql"].upper()


def application():
    oracle = inventory()
    selected = report("matrix")
    matrix(selected,oracle)
    for name in ("base94","legacy94"):
        matrix(report(name), oracle, legacy=True, old=name=="base94")
    for i in range(5):
        partial = report(f"prefix{i}")
        matrix(partial,oracle,stage=i)
        for k,v in partial["clients"].items():
            assert v == selected["clients"][k][:len(v)]
    renamed = report("renamed94")
    matrix(renamed,oracle)
    assert renamed["clients"] == selected["clients"] and renamed["remap"]
    for k,n in (("joins",15),("aggregates",19),("sets",23)):
        subset = report(k)
        for client in CLIENTS:
            start=60+4*(n-15)
            assert subset[client] == selected["clients"][client][start:start+16]
    guard=report("guards")
    assert guard["standard"]["counters"] == [14,16,0] and guard["edges"]["counters"] == [5,0,0]
    assert len(set(guard["standard"]["rejected"])) == 16
    assert guard["SUM"]["counters"] == guard["AVG"]["counters"] == [1,0,1]
    back=report("back")
    assert back["sha256"]["baseline"]==V3 and back["sha256"]["gateway"]==GATEWAY
    for row,n,m in zip(back["runs"],(3,9),(30,150),strict=True):
        assert row["customers"]==row["drained_rows"]==n and row["reads"]==m
        assert row["ready_while_draining"]==503 and row["refused_new"] and row["rejected_format4"]
        assert row["sessions_after"]==0 and len(row["snapshots"])==3 and len(set(row["snapshots"]))==1
        start=0 if n==3 else 10
        for k in CLIENTS:
            assert row["clients"][k]==selected["clients"][k][start:start+m//3]
    for v,count in [(91,30),(92,84),(93,180)]:
        old=report("matrix"+str(v))
        if v>91:
            assert old["variants"]==count
            for k in CLIENTS:
                assert old["clients"][k]==selected["clients"][k][:count//3]
        assert old["sha256"]["gateway"]==GATEWAY
    assert report("matrix91")["passed"] and report("matrix91")["variants"]==30
    assert set(report("static")["profiles"])=={"customers-v1","sales-v2"}
    for name in ("comparison1","comparison2","comparison3"):
        assert set(report(name)["profiles"])=={"catalog-v1"}
    assert report("back93")["variants"]==84
    rpc=report("rpc94")
    assert rpc["arguments"]==144 and rpc["sessions_after"]==0
    assert set(rpc["clients"])==CLIENTS
    for params in rpc["clients"].values():
        assert set(params)=={r["id"] for r in oracle[60:]}
        assert all(v==dict(ordinal=1,kind="Int",token="0x26",max_bytes=4) for v in params.values())
    assert set(rpc["additional_sku_bounds"])==CLIENTS
    assert all(x==dict(metadata=True,verifiedRows=2) for x in rpc["additional_sku_bounds"].values())
    stream=report("stream94")
    assert stream["expected_failures"]==4 and stream["successful_reads"]==16
    assert stream["successful_rows"]==4664 and stream["sessions_after"]==0
    assert stream["cancelled_active_group"] and len(stream["tds_diagnostics"])==16
    assert sum(t["rows"] for t in stream["tds_diagnostics"])==4664
    live=report("reload")
    assert all(live[key] for key in ("disabled","unchanged","idle_closed","active_completed",
                     "login_resumed","signals_coalesced","prevented_reuse","cancelled",
                     "disconnect","shutdown_during_probe"))
    assert live["epochs"]==[1,2,3] and live["sessions_after"]==0
    assert len(live["rejected"])==15 and len(report("overlap")["interruptions"])==4
    pg=report("pg94")
    assert pg["sessions_after"]==0 and pg["tls"]
    assert pg["AGG-94"]["count_overflow"]=="simulated" and pg["CACHE-94"]["alternating_r12"]==7
    assert len(pg["SET-94"]["operators"])==4 and pg["PG-94"]["concurrent_reverse"]
    profiles=report("diagnostics")
    assert profiles["diagnostic_only"] and profiles["sessions"]==1 and len(profiles["native"])==15
    assert sum(len(v["requests"]) for v in profiles["gateway"].values())==32
    assert profiles["sha256"]["binary"]==GATEWAY
    rows=[r for g in profiles["gateway"].values() for r in g["requests"]]
    assert sum(r["pg"]["rows"] for r in rows)==12372
    assert sum(r["pg"]["select_hit"] for r in rows)==17
    assert sum(r["pg"]["catalog_hit"] for r in rows)==30
    for r in rows:
        assert r["pg"]["rows"]==r["tds"]["rows"]
        assert r["tds"]["request"]==r["compile"]["request"]


def check_images(lock, images):
    for kind in ("source","offline"):
        views=images[kind]
        assert set(views)=={f"format{i}" for i in range(1,5)}
        assert all(v["image"]==lock["images"][kind] for v in views.values())
        old=views["format1"]
        assert old["passed"] and old["reads"]=={"linq":10,"dapper":10,"tedious":11}
        assert old["invalidated"]==["collation","nullable","inherited_write"]
        for i,key in ((2,"matrix92"),(3,"matrix93"),(4,"matrix")):
            data=views[f"format{i}"]
            original=report(key)
            assert data["clients"]==original["clients"]
            assert data["sha256"]=={k:v for k,v in original["sha256"].items() if k!="gateway"}
        matrix(views["format4"],inventory(),image=lock["images"][kind])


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
    assert len(jobs["rust"][-1]["passed"])==250 and jobs["python"][-1]["passed"]==70
    features=report("features")
    assert len(features["passed"])==250 and len(features["ignored"])==11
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


def negative_checks(lock):
    # Work on independent loaded documents and throwaway copies only.
    def refused(operation):
        try:
            operation()
        except (AssertionError, ValueError):
            return
        raise RuntimeError("damaged evidence accepted")

    missing=report("matrix")
    missing["clients"]["tedious"].pop()
    refused(lambda:matrix(missing, inventory()))
    wrong=report("manifest")
    wrong["inputs"]["Cargo.lock"]="0"*64
    refused(lambda:verify_files(wrong))
    images=report("images")
    images["source"]["format4"]["image"]=images["offline"]["format4"]["image"]
    refused(lambda:check_images(lock, images))
    print("PASS rejected missing case, altered lock hash and swapped image")


def verify_profiles(binary, manifest):
    folder=HERE/"bench"
    runs=report("benchmarks")
    expected={f"{profile}{i}":n for i in range(5) for profile,n in (("quick",9+3*i),("reg",66+14*i))}
    expected.update(qa5=21,quick6=21,reg6=122,full6=394)
    assert expected.keys()==runs.keys()
    for name,total in expected.items():
        src=folder/name
        meta=load(src/"manifest.json")
        assert meta["stage"]==int(name[-1]) and len(meta["plan"])==total
        assert meta["profile"]==("regression" if name.startswith("reg") else "full" if name.startswith("full") else "quick")
        done=load(src/"progress.json")
        assert done["phase"]=="done" and done["done"]==done["total"]==total
        attempts=load(src/"attempts.json")
        assert attempts[0]["resume"] is False and all(a["resume"] for a in attempts[1:])
        assert runs[name]["attempts"]==len(attempts)
        assert meta["inputs"]["hashes"]["v3"]==V3
        for key,step in report("steps").items():
            if key in meta["inputs"]["hashes"]:
                assert step["binary"]==meta["inputs"]["hashes"][key]
                assert step["revision"]==meta["inputs"]["revisions"][key]
        if name.endswith("6"):
            assert meta["inputs"]["hashes"]["B"]==GATEWAY
            assert meta["inputs"]["revisions"]["B"]==REV
            assert meta["inputs"]["tools"]["posql-bench"]==manifest["runner"]
            for path,digest in meta["inputs"]["tools"].items():
                if path not in {"posql-bench","tests/clients/orm/efcore/bin/Release/net10.0/PoSQL.Orm.dll"}:
                    assert sha(ROOT/path)==digest
        summary=load(src/"summary.json")
        assert runs[name]["status"]==dict(Counter(c["status"] for c in summary["cells"]))
        assert sum(r["n"] for r in summary["observations"])==runs[name]["queries"]
        with tempfile.TemporaryDirectory() as tmp:
            dest=Path(tmp)
            for path in src.glob("*.json"):
                shutil.copyfile(path,dest/path.name)
            with gzip.open(src/"samples.jsonl.gz","rb") as raw,(dest/"samples.jsonl").open("wb") as out:
                shutil.copyfileobj(raw,out)
            subprocess.run([binary,"verify",dest],check=True)
            if name=="qa5":
                # Even a matching outer checksum cannot make a missing sample valid.
                raw=dest/"samples.jsonl"
                rows=raw.read_bytes().splitlines(keepends=True)
                sample=json.loads(rows[0])
                sample["sample"]["samples_us"].pop()
                rows[0]=(json.dumps(sample)+"\n").encode()
                raw.write_bytes(b"".join(rows))
                seal=load(dest/"checksums.json")
                seal["samples.jsonl"]=sha(raw)
                (dest/"checksums.json").write_text(json.dumps(seal))
                damaged=subprocess.run([binary,"verify",dest],capture_output=True)
                assert damaged.returncode and b"incomplete or mismatched samples" in damaged.stderr
    assert len(load(folder/"qa5/attempts.json"))>=2


def follow_up(name, raw):
    from statistics import median
    from math import ceil
    metadata=HERE/"bench"/name/"manifest.json"
    schedule=load(metadata)["plan"]
    assert raw["partial"] and raw["source_manifest"]==sha(metadata)
    assert raw["started"] < raw["finished"]
    groups=[4,1,2,12] if name=="full6" else [2,4]
    selected=[(i,s) for group in groups for i,s in enumerate(schedule,1)
              if s["group"]==group and (s["calibration"] or
              (name=="full6" and group==4 and s["code"]=="R17"))]
    assert len(selected)==(31 if name=="full6" else 12)
    pairs={}
    oracles={}
    for (idx,step),entry in zip(selected,raw["rows"],strict=True):
        sample=entry["sample"]
        assert entry["index"]==idx
        assert sample["sessions_after"]==sample["locks_after"]==0
        rows=sorted(sample["samples_us"])
        assert sum(sample["workers"])==len(rows) and min(rows)>0
        assert len(sample["workers"])==step["sessions"] and min(sample["workers"])>0
        assert sample["verified_rows"]==len(rows)*step["rows"]
        assert sample["elapsed_us"]>=step["duration"]*1_000_000
        assert oracles.setdefault(step["code"],sample["oracle"])==sample["oracle"]
        if step["side"]=="pg":
            continue
        key=("AA-" if step["calibration"] else "R17-")+str(step["group"])
        groupset=pairs.setdefault(key,[{}, {}, {}])
        side="A" if step["side"] in ("A","A1") else "B"
        groupset[step["pair"]-1][side]=(rows[ceil(.95*len(rows))-1],
                                        len(rows)*1e6/sample["elapsed_us"],len(rows))
    results={}
    for name,p in pairs.items():
        ratios=[v["B"][0]/v["A"][0] for v in p]
        rates=[v["B"][1]/v["A"][1] for v in p]
        enough=all(min(v["A"][2],v["B"][2])>=100 for v in p)
        if name.startswith("AA"):
            ok=enough and all(.90<=r<=1.10 for r in ratios) and sum(.95<=r<=1.05 for r in ratios)>=2
            outcome="calibrated" if ok else "inconclusive"
        elif not enough or results["AA-4"]["status"]!="calibrated":
            outcome="inconclusive"
        else:
            warn=sum(r>1.10 for r in ratios)>=2 or sum(t<.90 for t in rates)>=2
            outcome="warning" if warn else "stable"
        results[name]=dict(status=outcome,p95=ratios,throughput=rates,median=[median(ratios),median(rates)])
    return results


def verify_follow_up():
    for name in ("full6","reg6"):
        raw=json.loads(gzip.decompress((HERE/f"recheck-{name}.json.gz").read_bytes()))
        assert follow_up(name,raw)==report("follow-up")[name]
    detail=report("r17")
    assert detail["binary"]["B"]==GATEWAY and detail["binary"]["A"]==report("steps")["S1"]["binary"]
    assert detail["sessions"]==1 and detail["profile"] and detail["orders"]==1_000_000
    for tag in ("A","B"):
        data=detail["gateway"][tag]
        assert data["sessions_after"]==0
        assert len(data["tds"])==len(data["pg"])==20
        assert [s["select_hit"] for s in data["pg"]]==[0]+19*[1]
        assert all(s["rows"]==900 for s in data["tds"]+data["pg"])


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bench",type=Path,default=ROOT/"target/release/posql-bench")
    args=parser.parse_args()
    manifest=report("manifest")
    verify_files(manifest)
    application()
    negative_checks(historical())
    print("PASS G9.4 functional evidence, 324 application reads, 53 checks, 2 images x 4 formats")
    verify_profiles(args.bench.resolve(),manifest)
    verify_follow_up()
    print("PASS BENCH-94 evidence replay. Read benchmarks.json for inconclusive cells and warnings.")
