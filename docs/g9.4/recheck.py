#!/usr/bin/env python3
"""R17 and A/A diagnostic replays. Not used to grade or replace any BENCH-94 cell."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import subprocess as sp
import time

def digest(file):
    return hashlib.sha256(Path(file).read_bytes()).hexdigest()


def run(args):
    source = args.source
    meta = json.loads((source/"manifest.json").read_text())
    files = json.loads(args.files.read_text())
    assert digest(args.bench) == meta["inputs"]["tools"]["posql-bench"]
    assert all(digest(files[k]["path"]) == v and files[k]["revision"] == meta["inputs"]["revisions"][k]
               for k,v in meta["inputs"]["hashes"].items())
    assert meta["plan"] == json.loads(sp.check_output([args.bench,"plan",meta["profile"],"6"]))
    assert meta["inputs"]["pg"] == 170012
    assert not args.out.exists()
    out = dict(partial=True, profile=meta["profile"], source_manifest=digest(source/"manifest.json"),
               started=int(time.time()), rows=[])
    if meta["profile"]=="full":
        groups=[4,1,2,12]
    else:
        assert meta["profile"]=="regression"
        groups=[2,4]
    def receive():
        for line in worker.stdout:
            msg=json.loads(line)
            if "heartbeat" not in msg:
                return msg
        raise RuntimeError("lab terminated")
    with sp.Popen(["python3","-u","tests/performance/lab.py",str(args.bench.resolve()),
                   str(meta["plan"][0]["orders"])],stdout=sp.PIPE,stdin=sp.PIPE,text=True) as worker:
        ready=receive()
        assert ready["phase"]=="ready" and ready["fixture"]==json.loads((source/"fixture.json").read_text())
        for group in groups:
            for i,step in enumerate(meta["plan"]):
                if step["group"]!=group:
                    continue
                if not step["calibration"] and not (group==4 and step["code"]=="R17" and meta["profile"]=="full"):
                    continue
                key=step["baseline"] if step["side"].startswith("A") else "B"
                print("partial",group,i+1,step["code"],step["side"],flush=True)
                item=dict(step,binary=str(Path(files[key]["path"]).resolve()))
                worker.stdin.write(json.dumps(item)+"\n")
                worker.stdin.flush()
                while True:
                    reply=receive()
                    if "result" in reply:
                        row=reply["result"]
                        assert len(row["samples_us"])*step["rows"]==row["verified_rows"]
                        assert row["sessions_after"]==row["locks_after"]==0
                        out["rows"].append(dict(index=i+1, sample=row))
                        break
        worker.stdin.close()
        assert worker.wait(timeout=60)==0
    out["finished"]=int(time.time())
    args.out.write_bytes(gzip.compress(json.dumps(out,separators=(",",":")).encode(),mtime=0))
    print("PASS partial",len(out["rows"]),flush=True)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    for arg in ("files","bench","source","out"):
        parser.add_argument("--"+arg,required=True,type=Path)
    run(parser.parse_args())
