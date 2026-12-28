#!/usr/bin/env python3
"""Application acceptance, one request at a time on an actual TDS connection."""
import argparse
import json
from pathlib import Path
import select
import subprocess as sp
import tempfile

import g91
import g92
import g93
import g96
from g91 import ROOT, CLIENT, g4, g7_lab, hashes, require, save
from smoke import admin, docker, lab_env, postgres
from images import image_gateway

SPEC = ROOT / "docs/g9.7"
CATALOG = g96.CATALOG.with_name("lab-v7.toml")
TEDIOUS = g91.TEDIOUS.with_name("g97.mjs")
MODES = g92.CLIENTS
COLUMNS = {
    "R43": "Id RegionId?", "R44": "Id Name?", "R45": "Id RegionId?",
    "R46": "_", "R47": "_?", "R48": "Id Band", "R49": "CustomerId Lines?",
    "R50": "CustomerId Orders?", "R51": "CustomerId OrderId", "R52": "OrderId LineNo ProductId",
    "R53": "OrderId PreviousOrderId?", "R54": "Id Name? RegionId?"
}
STAGE = {"R43": 1, "R48": 1, "R44": 2, "R51": 2, "R46": 3, "R54": 3, "R49": 4, "R50": 4}


def inventory():
    for line in (SPEC / "inputs.sha256").read_text().splitlines():
        digest, name = line.split()
        require(hashes({"x": SPEC / name})["x"] == digest, f"changed fixture {name}")
    cases = json.loads((SPEC / "cases.json").read_text())["cases"]
    require([x["id"] for x in cases] == [f"R{n}.{k:02}" for n in range(43, 55) for k in range(1, 5)],
            "wrong ID sequence")
    return {x["id"]: x for x in cases}


def schema(code):
    fields = []
    for col in COLUMNS[code].split():
        name = col.rstrip("?").replace("_", "")
        kind = "bit" if code == "R46" else "nvarchar" if name == "Name" else "int"
        fields.append([name, kind, col.endswith("?"), 50 if kind == "nvarchar" else 0])
    return fields


def command_map():
    return {x["id"]: dict(sql=x["sql"], binds=x["binds"])
            for x in map(json.loads, (SPEC / "commands.jsonl").read_text().splitlines())}


def check_result(mode, item, expected):
    key = expected["id"]
    code = key[:3]
    require(item["id"] == key, f"{mode} wrong response order {key}")
    if "error" in item:
        require(item["error"] == 50001 and "result" not in item and "metadata" not in item, key)
        return
    require(item["metadata"] == schema(code), f"{mode} metadata {key}: {item['metadata']}")
    rows = item.pop("result")
    if mode == "linq":
        if code in ("R46", "R47"):
            rows = [[rows]]
        else:
            if code in ("R53", "R54"):
                rows = [] if rows is None else [rows]
            rows = [list(record.values()) for record in rows]
    require(json.dumps(rows) == json.dumps(expected["rows"]), f"{mode} wrong data {key}: {rows}")
    item.update(rows=rows, verifiedRows=len(rows))


def run_client(cid, client, mode, folder, *, flow=None, service=None):
    """Send no oracle rows to the worker. During FLOW, use actual upstream cells."""
    cases, commands = inventory(), command_map()
    cmd = (["node", TEDIOUS] if mode == "tedious" else ["dotnet", CLIENT, "g97", mode])
    reads = {}
    links = [] if flow is None else flow["links"]
    steps = list(cases) if flow is None else flow["steps"]
    require(len(set(steps)) == len(steps), "duplicate step")
    with sp.Popen(cmd, env=lab_env() | client | {"TZ": "UTC"}, text=True, stdin=sp.PIPE,
                  stdout=sp.PIPE, cwd=folder) as worker:
        try:
            for key in steps:
                args = list(cases[key]["args"])
                for link in links:
                    if link["call"] == key:
                        value = reads[link["read"]]["rows"][link["row"]][link["column"]]
                        require(value is not None, "null link")
                        args[link["arg"]] = value
                start = service.metric("queries_started_total") if service else None
                print(json.dumps(dict(id=key, args=args)), file=worker.stdin, flush=True)
                require(select.select([worker.stdout], [], [], 30)[0], f"timeout {mode} {key}")
                line = worker.stdout.readline()
                require(line, f"no response {mode} {key}")
                item = json.loads(line)
                if mode == "linq":
                    require(item["command"] == commands[key], f"provider changed command {key}: {item['command']}")
                check_result(mode, item, cases[key])
                if service:
                    delta = service.metric("queries_started_total") - start
                    require(delta == int("error" not in item), f"executor delta {mode} {key}")
                if flow:
                    require("rows" in item, f"blocked flow at {mode} {key}")
                reads[key] = item
            worker.stdin.close()
            require(worker.wait(timeout=15) == 0 and not worker.stdout.read(), "extra data or client error")
        finally:
            if worker.poll() is None:
                worker.kill()
    g4.connections(cid, 0, seconds=5)
    return list(reads.values())


def measure(cid, client, folder, service=None):
    results = {}
    for mode in MODES:
        results[mode] = items = run_client(cid, client, mode, folder, service=service)
        passed = [x["id"] for x in items if "rows" in x]
        print(mode, len(passed), "of 48", "missing", [x["id"] for x in items if "error" in x], flush=True)
    return results
