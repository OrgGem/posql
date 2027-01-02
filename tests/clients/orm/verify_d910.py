"""Reconcile full and focused collection runs against locked fixtures and v9."""
import json
from hashlib import sha256
from pathlib import Path
import runpy

import g910
from g910 import require, same
import verify_d98
import verify_d99


def verify(report, revision, stage, fmt, *, complete=True, image=None):
    require((report["revision"],report["dirty"],report["stage"],report["format"],report["image"])
            == (revision,False,stage,fmt,image), "candidate or stage mismatch")
    require(fmt == 10 or (fmt == 9 and stage == 0), "unexpected catalog")
    require(report["postgres"].split()[0] == "17.12" and report["started"] <= report["finished"]
            and report["sessions_after"] == 0, "incomplete run")
    require(bool(image) != ("gateway" in report["sha256"]), "binary/image mismatch")
    for key, file in {"tsql":"tsql.json","cases":"cases.json","commands":"commands.jsonl","flows":"flows.json"}.items():
        require(report["sha256"][key]==sha256((g910.SPEC/file).read_bytes()).hexdigest(), "fixture drift")
    matrix = report["matrix"]
    g910.verify_reads(matrix,stage)
    g910.verify_sql(report["sql"],stage)
    if stage >= 4:
        for mode, group in matrix.items():
            sizes = [len(r["rows"]) for r in group]
            require((len(sizes),sum(sizes),sizes.count(0))==(32,126,5), f"bad totals {mode}")
        for group in report["sql"].values():
            require(sum(len(r["rows"]) for r in group)==27, "T910 counts")
    if stage >= 5:
        g910.verify_flows(report["flows"], matrix)
        g910.verify_edges(report["edges"])
        g910.verify_change(report["changed"],matrix)
    else:
        require(not report["flows"], "unexpected flow")
    require(complete == ("previous" in report), "legacy coverage")
    if complete:
        previous = report["previous"]
        verify_d99.verify(previous,revision,6,fmt,image=image)
        for name in ("catalog","client","gateway","node_lock","dotnet_lock"):
            require(report["sha256"].get(name)==previous["sha256"].get(name), f"changed {name}")


def compare(folder, revision, release_hash):
    final, old, restored = [json.loads((folder/f"{name}.json").read_text())
                            for name in ("matrix910","format9","rollback910")]
    for item in (final,old,restored):
        fmt = 10 if item is final else 9
        verify(item,revision,6 if fmt==10 else 0,fmt)
    require(final["sha256"]["gateway"] == old["sha256"]["gateway"] == release_hash,
            "different v9 and v10 candidates")
    require(restored["sha256"]["gateway"] == runpy.run_path(str(g910.SPEC/"lab.py"))["GATEWAY"],
            "not the pinned v9 release")
    verify_d98.compare(old,restored,("matrix","sql","flows"))
    for item in (old,restored):
        verify_d98.compare(final["previous"],item["previous"],("matrix","sql","flows","wide"))
    delta = {}
    for mode, group in final["matrix"].items():
        peers = restored["matrix"][mode]
        opened, kept = [], []
        for a,b in zip(peers,group,strict=True):
            require(a["id"]==b["id"] and same(a["command"],b["command"]), "changed request")
            if "rows" in a:
                require(same(a,b), "control changed")
                kept.append(b["id"])
            else:
                opened.append(b["id"])
        require((len(opened),len(kept))==(21,11),"coverage delta")
        delta[mode]=dict(opened=opened,unchanged=kept)
    return delta


if __name__ == "__main__":
    import sys
    print(json.dumps(compare(Path(sys.argv[1]),sys.argv[2],sys.argv[3])))
