"""Replay G9.7 application evidence with no credentials, live DB or build artifacts."""
from hashlib import sha256
import json
from pathlib import Path

import compose97
import g97
import life97
import observe97
import verify_c97


def identical(actual, expected, context):
    # JSON booleans and integers must not compare equal, including in nested rows.
    def encode(x):
        return json.dumps(x, sort_keys=True, allow_nan=False)
    if encode(actual) != encode(expected):
        raise ValueError(context)


def reads(report, stage, *, previous=None, flow=False):
    assert report["dirty"] is False and report["stage"] == stage and report["sessions_after"] == 0
    assert report["postgres"].split()[0] == "17.12"
    g97.verify_reads(report["matrix"], stage)
    counts = [[18, 23, 23], [24, 28, 28], [32, 36, 36], [40, 44, 44], [48, 48, 48]]
    assert [sum("rows" in row for row in report["matrix"][m]) for m in g97.MODES] == counts[min(stage, 4)]
    if previous is not None:
        identical(report["legacy"], previous["clients"], "R01–R42 changed")
        identical(report["cte"], previous["cte"], "T1/T2 changed")
        assert sum(map(len, report["cte"].values())) == 16
        for mode in g97.MODES:
            totals = [r["verifiedRows"] for r in report["legacy"][mode]]
            assert (len(totals), sum(totals), totals.count(0)) == (172, 340, 43)
    else:
        assert report["legacy"] == {m: [] for m in g97.MODES} and "cte" not in report
    if flow:
        g97.verify_flows(report["flows"], report["matrix"])
        assert "failed" not in report
        if stage == 6:
            g97.verify_replay(report["replay"], report["matrix"])
    else:
        assert not report["flows"]


def development(read, original, previous):
    # Only development used partial matrices. Its gateway and client revisions
    # need not coincide. The final candidate is checked independently below.
    sequence = ["0a457c8", "f5e9aad", "b773206", "afcf522", "ac4b7bb", "ac4b7bb"]
    base = read("base97")
    assert base["revision"].startswith("7a2e815") and base["format"] == 6
    assert base["sha256"]["gateway"] == original
    reads(base, 0, previous=previous)
    for stage, prefix in enumerate(sequence):
        report = read(f"development/s{stage}")
        assert report["revision"].startswith(prefix) and report["format"] == 7
        reads(report, stage, previous=previous if stage in (0, 4) else None, flow=stage == 5)
        if stage == 0:
            identical(report["matrix"], base["matrix"], "S0 baseline")
        if stage == 5:
            assert report["sha256"]["gateway"] == read("development/s4")["sha256"]["gateway"]
    return base


def composition(report):
    assert report["sessions_after"] == 0
    assert report["sha256"]["alternate"] == sha256(compose97.alternate().encode()).hexdigest()
    # Independent hand calculation for the alternate fixture. The live lab
    # also compared each success with a separate PostgreSQL query.
    combo = ("TicketNo ItemNo Bucket", [[101, 1, 7], [101, 2, 7], [105, 1, 7], [106, 1, 9], [301, 7, 9]])
    lookup = ("ProductId", [[2]])
    cases = {
        "in-case-join": combo, "five-arms": None, "in-case-batch": combo,
        "incomplete-order": None, "prefix-page": ("Buyer TicketNo", [[1, 105], [1, 301], [4, 106]]),
        "missing-group-key": None, "group-page": ("Buyer Total?", [[2, 3], [1, 4]]),
        "partial-key": None, "optional-key": None, "composite-key": lookup,
        "composite-batch": lookup, "stale-name": None, "after-errors": combo,
        "case-value": ("Band?", [[7], [2], [0]]), "case-null": ("Band?", [[None], [2], [0]]),
        "case-again": ("Band?", [[0], [2], [0]])
    }
    for (name, expected), check in zip(cases.items(), report["checks"], strict=True):
        rpc = not name.endswith("batch") and name != "stale-name"
        assert check["id"] == name and check["protocol"] == ("rpc" if rpc else "batch")
        if expected is None:
            assert check["delta"] == [0, 1, 0]
            assert check["result"]["error"] == 50001 and not check["result"]["metadata"]
            assert not check["result"]["rows"]
        else:
            columns, rows = expected
            done = ([["in", len(rows), True], ["proc", None, False, 0]] if rpc
                    else [["done", len(rows), False]])
            assert check["delta"] == [1, 0, 0]
            identical(check["result"], dict(metadata=[columns.split()], rows=rows, done=done, error=None), name)


def check(here, rev, gateway, original, lab, images, read):
    previous = read("matrix96")
    base = development(read, original, previous)
    full = read("matrix97")
    client = previous["sha256"]["client"]
    assert full["format"] == 7 and full["revision"] == rev and full["image"] is None
    reads(full, 6, previous=previous, flow=True)
    files = dict(catalog=g97.CATALOG, harness=Path(g97.__file__), tedious=g97.TEDIOUS,
                 cases=g97.SPEC / "cases.json", flows=g97.SPEC / "flows.json", commands=g97.SPEC / "commands.jsonl",
                 independent=g97.INDEPENDENT, node_lock=g97.g91.FILES["node_lock"],
                 dotnet_lock=g97.g91.FILES["dotnet_lock"])
    common = dict(client=client, **g97.hashes(files))
    assert full["sha256"] == dict(gateway=gateway, **common)
    for kind, ident in images.items():
        record = read("images")[kind]["format7"]
        assert record["image"] == ident and record["sha256"] == common
        assert record["format"] == 7 and record["revision"] == rev
        reads(record, 6, previous=previous, flow=True)
        for key in ("matrix", "flows", "replay"):
            identical(record[key], full[key], f"{kind} v7 {key}")
    for key, binary in (("format6", gateway), ("rollback97", original)):
        record = read(key)
        assert record["format"] == 6 and record["revision"] == rev and record["image"] is None
        assert record["sha256"] == {**common, "gateway": binary, "catalog": base["sha256"]["catalog"]}
        reads(record, 0, previous=previous)
        identical(record["matrix"], base["matrix"], f"{key} baseline drift")
    for key, version in (("rpc97", 7), ("rpc97v6", 6)):
        rpc = read(key)
        assert rpc["revision"] == rev and rpc["format"] == version
        assert rpc["sha256"]["gateway"] == lab and rpc["sha256"]["client"] == client
        assert rpc["sha256"]["independent"] == common["independent"]
        observe97.verify(rpc)
    for key, verify in (("compose97", composition), ("life97", life97.verify)):
        data = read(key)
        assert data["revision"] == rev and data["sha256"]["gateway"] == gateway
        verify(data)
    verify_c97.verify(here / "pg97.json")
    print("PASS S0–S6, 162 combinations, 660 reads + 16 CTE, 12 flows, 8 count replays, 16 alternate checks")
    print("PASS RPC + SQLBatch v6/v7, metadata, prefix, lifecycle, PG drift, cache, v6 rollback")


def summarize(read):
    """Join Release values to separately observed protocol shapes by client and ID."""
    full = read("matrix97")
    v6 = read("format6")
    wires = read("rpc97")["clients"]
    specifications = json.loads((g97.SPEC / "flows.json").read_text())["flows"]
    rows, workflows = [], []
    for mode in g97.MODES:
        triples = zip(full["matrix"][mode], v6["matrix"][mode], wires[mode], strict=True)
        for item, before, wire in triples:
            assert item["id"] == before["id"] == wire["id"]
            rows.append(dict(client=mode, id=item["id"], protocol="RPC" if wire["rpc"] else "SQLBatch",
                             format6=before.get("error", "pass"), format7="pass", rows=item["verifiedRows"],
                             metadata=item["metadata"], binds=len(wire["type_info"]), slots=wire["slots"]))
        for spec in specifications:
            observed = full["flows"][mode][spec["id"]]
            cells = {r["id"]: r["rows"] for r in observed}
            links = [dict(**link, value=cells[link["read"]][link["row"]][link["column"]])
                     for link in spec["links"]]
            workflows.append(dict(client=mode, id=spec["id"], status="pass", steps=len(observed),
                                  requests=[r["id"] for r in observed], links=links))
    assert (len(rows), len(workflows), sum(r["steps"] for r in workflows),
            sum(len(r["links"]) for r in workflows)) == (144, 12, 51, 27)
    return dict(revision=full["revision"], release=full["sha256"]["gateway"],
                observer=read("rpc97")["sha256"]["gateway"], cases=rows, workflows=workflows)
