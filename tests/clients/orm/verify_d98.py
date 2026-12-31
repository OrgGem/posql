"""Check the application records, including completed stages and restored v7."""
from pathlib import Path
import json

import g98
from g98 import require, same


def verify(report, revision, stage, fmt, *, complete=True, image=None):
    require(report["revision"] == revision and report["dirty"] is False,
            "different or uncommitted source")
    require(report["format"] == fmt and report["stage"] == stage and report["image"] == image,
            "wrong stage or artifact")
    require(report["sessions_after"] == 0 and report["postgres"].split()[0] == "17.12"
            and "failed" not in report and report["started"] <= report["finished"], "incomplete run")
    matrix = report["matrix"]
    g98.verify_reads(matrix, stage)
    g98.verify_sql(report["sql"], stage)
    if stage >= 5:
        g98.verify_flows(report["flows"], matrix)
        g98.verify_reads({"linq": report["tracking"]}, stage, tracking=True)
    else:
        require(report["flows"] == {} and "tracking" not in report, "premature flow or tracking verdict")
    if not complete:
        require(report["legacy"] == {m: [] for m in g98.MODES} and
                "previous" not in report and "cte" not in report, "focused run mislabeled")
        return
    previous = report["previous"]
    g98.g97.verify_reads(previous["matrix"], 6)
    if stage >= 5 or fmt == 7:
        g98.g97.verify_flows(previous["flows"], previous["matrix"])
        g98.g97.verify_replay(previous["replay"], previous["matrix"])
    require({m: len(r) for m, r in report["cte"].items()} == {"tedious": 8, "dapper": 8},
            "wrong number of CTEs")
    for mode, rows in matrix.items():
        sizes = [r["verifiedRows"] for r in report["legacy"][mode] + previous["matrix"][mode]]
        require((len(sizes), sum(sizes), sizes.count(0)) == (220,451,52), "incomplete R01–R54")
        if stage >= 4:
            roots = sum(len(row["rows"]) for row in rows)
            lengths = [len(list(g98.LAB["flatten"](row))) for row in rows]
            sizes.extend(lengths)
            require((roots, len(sizes), sum(sizes), sizes.count(0)) == (91,252,557,59),
                    f"{mode} wrong totals")
            collections = [c for item in rows[4:20] for c in item["rows"]]
            require((len(collections), sum(len(c[2]) for c in collections),
                     sum(not c[2] for c in collections), sum(lengths[4:20])) == (47,42,20,62),
                    "incomplete collection graphs")


def compare(a, b, fields):
    for key in fields:
        require(same(a[key], b[key]), f"{key} differs on {b.get('revision', 'nested report')}")


def summary(matrix, baseline):
    result = {}
    flows = json.loads((g98.SPEC / "flows.json").read_text())
    for mode, reads in matrix["matrix"].items():
        old = {item["id"]: item for item in baseline["matrix"][mode]}
        cases = {}
        for item in reads:
            key = item["id"]
            cases[key] = dict(v7=old[key].get("error", "pass"), v8="pass",
                              roots=len(item["rows"]), rows=len(list(g98.LAB["flatten"](item))))
        observed = {}
        for flow in flows:
            graph = {r["id"]: r["rows"] for r in matrix["flows"][mode][flow["id"]]}
            observed[flow["id"]] = [dict(link, value=g98.pointer(graph[link["read"]], link["path"]))
                                     for link in flow["links"]]
        result[mode] = dict(cases=cases, links=observed)
    return result


def check(folder, revision, gateway, baseline):
    def read(name):
        return json.loads((Path(folder)/(name+".json")).read_text())

    matrix, v7, restored = map(read, ("matrix98", "format7", "rollback98"))
    for record, fmt, digest in ((matrix, 8, gateway), (v7, 7, gateway), (restored, 7, baseline)):
        verify(record, revision, 6 if fmt == 8 else 0, fmt)
        require(record["sha256"]["gateway"] == digest, "gateway mismatch")
        catalog = g98.CATALOG if fmt == 8 else g98.g97.CATALOG
        files = dict(independent=g98.INDEPENDENT, catalog=catalog, tedious=g98.TEDIOUS,
                     harness=g98.__file__, tsql=g98.SPEC/"tsql.json", graph=g98.SPEC/"lab.py",
                     cases=g98.SPEC/"cases.json", flows=g98.SPEC/"flows.json", commands=g98.SPEC/"commands.jsonl",
                     dotnet_lock=g98.g91.FILES["dotnet_lock"], node_lock=g98.g91.FILES["node_lock"])
        expected = dict(gateway=digest, client=matrix["sha256"]["client"], **g98.hashes(files))
        require(record["sha256"] == expected, "different application inputs")
    compare(v7, restored, ["legacy", "cte", "previous", "matrix", "sql"])
    compare(matrix, v7, ["legacy", "cte", "previous"])
    return summary(matrix, v7)
