"""Reconcile application evidence independently of test exit codes."""
import json

import g99
from g99 import require, same
import verify_d98


def verify(report, revision, stage, fmt, *, complete=True, image=None):
    require(report["revision"] == revision and report["dirty"] is False, "candidate drift")
    require((report["stage"], report["format"], report["image"]) == (stage,fmt,image), "wrong path")
    require(report["postgres"].split()[0] == "17.12" and report["started"] <= report["finished"]
            and report["sessions_after"] == 0, "incomplete lab")
    require(bool(image) != ("gateway" in report["sha256"]), "conflicting binary/image")
    require(fmt in (9, 10) or (fmt == 8 and stage == 0), "wrong catalog")
    matrix = report["matrix"]
    g99.verify_reads(matrix, stage)
    g99.verify_sql(report["sql"], stage)
    if stage >= 3:
        for mode, events in matrix.items():
            sizes = [len(row["rows"]) for row in events]
            require((len(sizes), sum(sizes), sizes.count(0)) == (40,115,10), f"{mode} totals")
    if stage >= 4:
        require(set(report["wide"]) == {"linq", "dapper"}, "missing wide client")
        for item in report["wide"].values():
            require(item["id"] == "W73" and item["metadata"] == g99.schema("R68")
                    and item["rows"] == [[5,"99999999999800000000.0001"]]
                    and [p["value"] for p in item["command"]["binds"]] == [5], "wide decimal lost")
        require(all(sum(len(r["rows"]) for r in group) == 48 for group in report["sql"].values()),
                "missing SQL rows")
    if stage >= 5:
        g99.verify_flows(report["flows"], matrix)
        require(report["zone_rechecks"] == 120, "missing civil-clock rechecks")
    else:
        require(not report["flows"], "unexpected walkthrough")
    require(("previous" in report) == complete, "legacy coverage mislabeled")
    if complete:
        old = report["previous"]
        verify_d98.verify(old, revision, 6, fmt, image=image)
        for name in ("catalog", "client", "gateway", "node_lock", "dotnet_lock"):
            require(old["sha256"].get(name) == report["sha256"].get(name), f"different {name}")


def summarize(final, baseline):
    result = {}
    for mode in g99.MODES:
        pairs = list(zip(baseline["matrix"][mode], final["matrix"][mode], strict=True))
        require(all(a["id"] == b["id"] and same(a["command"],b["command"]) for a,b in pairs),
                "requested statements changed between versions")
        opened = [b["id"] for a,b in pairs if a.get("error") == 50001 and "rows" in b]
        controls = [b["id"] for a,b in pairs if "rows" in a and same(a,b)]
        expected = list(g99.inventory())
        require(controls == expected[:4] and opened == expected[4:], "incorrect coverage delta")
        result[mode] = dict(opened=opened, unchanged=controls)
    return result


def compare(folder, revision, release_hash):
    def read(name):
        return json.loads((folder/f"{name}.json").read_text())
    final, old, restored = map(read, ("matrix99","format8","rollback99"))
    for item, fmt in ((final,9),(old,8),(restored,8)):
        verify(item, revision, 6 if fmt == 9 else 0, fmt)
    require(final["sha256"]["gateway"] == old["sha256"]["gateway"] == release_hash,
            "different format 8 and 9 binaries")
    require(restored["sha256"]["gateway"] == g99.LAB["GATEWAY"], "not the G9.8 Release")
    verify_d98.compare(old, restored, ("matrix","sql","flows"))
    for item in (old,restored):
        verify_d98.compare(final["previous"], item["previous"], ("matrix","flows","sql","tracking"))
    return summarize(final, restored)
