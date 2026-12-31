#!/usr/bin/env python3
"""G9.8 application checks. Each worker uses a single TLS session and receives no oracle rows."""
import argparse
import json
from pathlib import Path
import runpy
import select
import subprocess as sp
import tempfile

import g91
import g93
import g96
import g97
from g91 import ROOT, CLIENT, g4, g7_lab, hashes, require, save
from images import image_gateway
from smoke import admin, docker, lab_env, postgres

SPEC = ROOT / "docs/g9.8"
LAB = runpy.run_path(str(SPEC / "lab.py"))
CATALOG = g97.CATALOG.with_name("lab-v8.toml")
TEDIOUS = g91.TEDIOUS.with_name("g98.mjs")
INDEPENDENT = Path(__file__).with_name("commands98.json")
MODES = g97.MODES
DRIVERS = ("dapper", "tedious")
STAGE = dict(R55=1, R56=1, R57=2, R58=2, R59=3, R60=1, R61=0, R62=4)
SQL_STAGE = (2, 4, 1, 3, 4, 1)
COLUMNS = {
    "R55": "Id CustomerId PreviousOrderId? Id RegionId?",
    **{f"R{i}": "Id RegionId? Id? CustomerId? PreviousOrderId?" for i in range(56, 60)},
    "R60": "Id CustomerId PreviousOrderId? Id RegionId? Id? Active?",
    "R61": "Id OrderCount?", "R62": "Id FirstOrderId?",
    "T98.01": "K LineNo? Quantity?", "T98.02": "Id N? LatestDay?",
    "T98.03": "Id Id? PreviousOrderId?", "T98.04": "K Parcel? DayValue?",
    "T98.05": "Id FirstQty?", "T98.06": "Id Name? Id? Active?",
}


def same(a, b):
    return json.dumps(a, sort_keys=True) == json.dumps(b, sort_keys=True)


def inventory():
    return {c["id"]: c for c in LAB["inventory"]()}


def schema(code):
    fields = []
    for col in COLUMNS[code].split():
        name = col.rstrip("?")
        kind = {"Name": "nvarchar", "Active": "bit"}.get(name, "int")
        fields.append([name, kind, col.endswith("?"), 50 if kind == "nvarchar" else 0])
    return fields


def command_map():
    return {x["id"]: dict(sql=x["sql"], binds=x["binds"])
            for x in map(json.loads, (SPEC / "commands.jsonl").read_text().splitlines())}


def independent_sql(mode, key):
    require(mode in DRIVERS, "unexpected driver")
    return json.loads(INDEPENDENT.read_text())[key[:3]]


def params(code, args):
    names = {"R57": ["p"], "R58": ["p", "p1"], "R59": ["floor", "n"]}.get(code, ["n"])
    return [[n, v] for n, v in zip(names, args[::-1] if code == "R59" else args, strict=True)]


def int_binds(pairs):
    return [dict(name="@"+name, type="Int", value=value, size=0, precision=0, scale=0)
            for name, value in pairs or []]


def expected_binds(case, mode):
    return int_binds(params(case["id"][:3], case["args"]))


def sql_cases():
    items = json.loads((SPEC / "tsql.json").read_text())
    for item in items:
        item["params"] = None
    for index, binds in ((0, [["skip", 2], ["take", 2]]),
                         (3, [["floor", 9], ["take", 3], ["skip", 1]]),
                         (5, [["n", 4]])):
        case = items[index]
        sql = case["sql"].replace("<= 4", "<= @n").replace(">= 9", ">= @floor")
        for skip, take in ((2, 2), (1, 3)):
            sql = sql.replace(f"OFFSET {skip} ROWS FETCH NEXT {take}", "OFFSET @skip ROWS FETCH NEXT @take")
        items.append(dict(id=case["id"]+"-rpc", sql=sql, params=binds, rows=case["rows"]))
    for direction in ("ASC", "DESC"):
        case = items[1]
        sql = case["sql"].replace("b.Id DESC", f"b.DeliveredDay {direction}, b.Id")
        items.append(dict(id=case["id"]+"-"+direction.lower(), sql=sql, params=None,
                          rows=[[101, 2, None if direction == "ASC" else 5], *case["rows"][1:]]))
    return items


def entities(code, graph):
    if code in ("R55", "R60"):
        customers = {o[3][0] for o in graph}
        regions = {o[3][2][0] for o in graph if code == "R60" and o[3][2] is not None}
        return [len(customers), len(graph), len(regions)]
    return [len(graph), sum(len(c[2]) for c in graph), 0]


def assemble(code, rows):
    if code in ("R61", "R62"):
        return rows
    if code == "R55":
        return [[*r[:3], r[3:]] for r in rows]
    if code == "R60":
        return [[*r[:3], [*r[3:5], None if r[5] is None else r[5:]]] for r in rows]
    graph = []
    for row in rows:
        if not graph or graph[-1][0] != row[0]:
            graph.append([*row[:2], []])
        if row[2] is not None:
            graph[-1][2].append(row[2:])
    return graph


def pointer(graph, path):
    for part in path.removeprefix("/").split("/"):
        graph = graph[int(part)]
    require(type(graph) is int, "invalid workflow input")
    return graph


def worker(cid, client, mode, folder, requests, service):
    cmd = ["node", TEDIOUS] if mode == "tedious" else ["dotnet", CLIENT, "g98", mode]
    with sp.Popen(cmd, env=lab_env() | client | {"TZ": "UTC"}, text=True, stdin=sp.PIPE,
                  stdout=sp.PIPE, cwd=folder) as process:
        try:
            for req in requests:
                before = service.metric("queries_started_total") if service else None
                print(json.dumps(req), file=process.stdin, flush=True)
                key = req["id"]
                require(select.select([process.stdout], [], [], 30)[0], f"timeout {mode} {key}")
                line = process.stdout.readline()
                require(line, f"no response {mode} {key}")
                item = json.loads(line)
                require(key == item["id"], "wrong response order")
                if service:
                    delta = service.metric("queries_started_total") - before
                    require(delta == int("error" not in item), f"executor delta {mode} {key}: {delta}")
                if "error" in item:
                    require(item["error"] == 50001 and set(item) == {"id","command","error"}, key)
                elif mode != "linq":
                    require(item.pop("tracked", None) is None, "unexpected tracker")
                yield item
            process.stdin.close()
            require(process.wait(timeout=15) == 0 and not process.stdout.read(), "extra response")
        finally:
            if process.poll() is None:
                process.kill()
    g4.connections(cid, 0, seconds=5)


def run_client(cid, client, mode, folder, *, flow=None, partial=None, service=None, tracking=False):
    cases = inventory()
    reads = {} if partial is None else partial

    def requests():
        for index, key in enumerate(flow["steps"] if flow else list(cases)[:24 if tracking else 32]):
            if flow and index:
                args = [None] * len(cases[key]["args"])
                for link in flow["links"]:
                    if link["call"] == key:
                        args[link["arg"]] = pointer(reads[link["read"]]["rows"], link["path"])
                require(None not in args, f"missing input {key}")
            else:
                args = cases[key]["args"]
            if mode == "linq":
                yield dict(id=key, args=args, tracking=tracking)
            else:
                yield dict(id=key, sql=independent_sql(mode, key), params=params(key[:3], args))

    for item in worker(cid, client, mode, folder, requests(), service):
        key = item["id"]
        if "error" not in item:
            rows = item.pop("result")
            if mode != "linq":
                require(same(rows, list(LAB["flatten"](cases[key]))), f"flat {mode} {key}: {rows}")
                item["flat"] = rows
                rows = assemble(key[:3], rows)
            require(same(rows, cases[key]["rows"]), f"graph {mode} {key}: {rows}")
            item["rows"] = rows
        elif flow:
            raise RuntimeError(f"workflow failed {mode} {key}")
        reads[key] = item
    return list(reads.values())


def run_sql(cid, client, mode, folder, service=None):
    requests = (dict(id=c["id"], sql=c["sql"], params=c["params"] or []) for c in sql_cases())
    result = list(worker(cid, client, mode, folder, requests, service))
    for item in result:
        if "result" in item:
            item["rows"] = item.pop("result")
    return result


def verify_reads(matrix, stage, tracking=False):
    cases, commands = inventory(), command_map()
    require(set(matrix) == ({"linq"} if tracking else set(MODES)), "missing client")
    for mode, items in matrix.items():
        for item, key in zip(items, list(cases)[:24 if tracking else 32], strict=True):
            c, code = cases[key], key[:3]
            cmd = commands[key] if mode == "linq" else dict(sql=independent_sql(mode,key),
                                                            binds=expected_binds(c, mode))
            expected = dict(id=key, command=cmd)
            if "error" in item:
                require(STAGE[code] > stage, f"unexpected rejection {mode} {key}")
                expected.update(error=50001)
            else:
                require(stage or not STAGE[code], f"baseline drift {mode} {key}")
                expected.update(rows=c["rows"], metadata=schema(code))
                if mode == "linq":
                    expected.update(tracked=entities(code,c["rows"]) if tracking else [0,0,0])
                else:
                    expected.update(flat=list(LAB["flatten"](c)))
            require(same(expected, item), f"{mode} {key} mismatch: {item}")


def verify_sql(observed, stage):
    require(set(observed) == set(DRIVERS), "missing SQL driver")
    for mode, items in observed.items():
        for item, case in zip(items, sql_cases(), strict=True):
            key = case["id"]
            needed = SQL_STAGE[int(key[5])-1] <= stage
            expected = dict(id=key, command=dict(sql=case["sql"], binds=int_binds(case["params"])))
            if "error" in item:
                require(not needed, f"unexpected SQL rejection {mode} {key}")
                expected.update(error=50001)
            else:
                require(stage, f"baseline drift {mode} {key}")
                expected.update(rows=case["rows"], metadata=schema(key[:6]))
            require(same(expected, item), f"{mode} {key} mismatch: {item}")
