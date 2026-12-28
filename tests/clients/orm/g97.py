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
INDEPENDENT = Path(__file__).with_name("commands97.json")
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


def independent_sql(mode, key):
    shapes = json.loads(INDEPENDENT.read_text())[mode]
    return shapes[key if key.startswith("R43") else key[:3]]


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


def run_client(cid, client, mode, folder, *, flow=None, service=None, partial=None, replay=False):
    """Send no oracle rows to the worker. During FLOW, use actual upstream cells."""
    cases, commands = inventory(), command_map()
    cmd = (["node", TEDIOUS] if mode == "tedious" else ["dotnet", CLIENT, "g97", mode])
    reads = {} if partial is None else partial
    links = [] if flow is None else flow["links"]
    steps = list(cases) if flow is None else flow["steps"]
    if replay:
        steps = [k for k in steps if k.startswith("R50")]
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
                print(json.dumps(dict(id=key, args=args, countCase=replay)), file=worker.stdin, flush=True)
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


def expected_binds(case, mode):
    key, args = case["id"], list(case["args"])
    if mode == "linq":
        return command_map()[key]["binds"]
    code = key[:3]
    if code == "R43":
        args = args[0]
        names = [f"ids{i + 1}" for i in range(len(args))]
    else:
        names = {
            "R44": ["prefix"], "R45": ["region"], "R46": ["cid"], "R47": ["cid"],
            "R48": ["pivot", "n"], "R49": ["minimum", "skip", "take"], "R50": ["n"],
            "R51": ["prefix", "skip", "take"], "R52": ["orderId", "price"],
            "R53": ["cid"], "R54": ["cid"]
        }[code]
    if code == "R48":
        args.reverse()
    result = []
    for name, value in zip(names, args, strict=True):
        spec = dict(name="@"+name, type="Int", size=0, precision=0, scale=0, value=value)
        if name == "prefix":
            escaped = "".join(("\\" if c in "%_[\\" else "") + c for c in value)
            spec.update(type="NVarChar", size=50, value=escaped+"%")
        if name == "price":
            spec.update(type="Decimal", precision=12, scale=2)
        result.append(spec)
    return result


def previous_ok(key, mode):
    return (key[:3] not in STAGE or key in ("R43.02", "R43.03")
            or mode != "linq" and (key == "R43.04" or key[:3] == "R50"))


def verify_reads(data, stage):
    cases = inventory()
    require(set(data) == set(MODES), "missing client")
    for mode, reads in data.items():
        counts = []
        for item, (key, case) in zip(reads, cases.items(), strict=True):
            require(item["id"] == key, f"wrong ID {key}")
            require(item["command"]["binds"] == expected_binds(case, mode), f"{mode} bind drift {key}")
            if mode == "linq":
                require(item["command"] == command_map()[key], f"wrong LINQ {key}")
            else:
                require(item["command"]["sql"] == independent_sql(mode, key), f"wrong SQL {mode} {key}")
            need = previous_ok(key, mode) or STAGE[key[:3]] <= stage
            if "error" in item:
                require(not need and item["error"] == 50001 and set(item) == {"id", "command", "error"},
                        f"{mode} unexpected rejection {key}")
            else:
                require(stage > 0 or need, f"baseline changed {key}")
                require(json.dumps(item["rows"]) == json.dumps(case["rows"])
                        and item["verifiedRows"] == len(case["rows"])
                        and item["metadata"] == schema(key[:3]), f"{mode} wrong result {key}")
                counts.append(item["verifiedRows"])
        if stage >= 4:
            require((len(counts), sum(counts), counts.count(0)) == (48, 111, 9), "incomplete results")


def verify_flows(observed, matrix):
    specs = json.loads((SPEC / "flows.json").read_text())["flows"]
    cases = inventory()
    require(set(observed) == set(MODES), "client missing from workflows")
    for mode, runs in observed.items():
        require(list(runs) == [f["id"] for f in specs], "missing or reordered workflow")
        for flow in specs:
            steps = runs[flow["id"]]
            require([r["id"] for r in steps] == flow["steps"], "missing or reordered workflow step")
            previous = {}
            for step in steps:
                key = step["id"]
                expected = next(x for x in matrix[mode] if x["id"] == key)
                require("rows" in expected and json.dumps(step, sort_keys=True) == json.dumps(expected, sort_keys=True),
                        f"workflow result changed {mode} {key}")
                for link in flow["links"]:
                    if link["call"] == key:
                        value = previous[link["read"]]["rows"][link["row"]][link["column"]]
                        require(json.dumps(value) == json.dumps(cases[key]["args"][link["arg"]]),
                                f"bad link {mode} {key}")
                previous[key] = step


def verify_replay(replay, matrix):
    require(set(replay) == {"dapper", "tedious"}, "COUNT CASE missing client")
    for mode, rows in replay.items():
        expected = [r for r in matrix[mode] if r["id"].startswith("R50")]
        for item, original in zip(rows, expected, strict=True):
            sql = original["command"]["sql"].replace("COUNT(o.Id)", "COUNT(CASE WHEN o.Id IS NOT NULL THEN 1 END)")
            require(sql != original["command"]["sql"] and item == {
                **original, "command": {**original["command"], "sql": sql}
            }, f"COUNT CASE drift {mode} {original['id']}")


def workflows(execute):
    """Stop only the failed session. Keep blocked and unattempted steps visible."""
    specs = json.loads((SPEC / "flows.json").read_text())["flows"]
    results = {mode: {} for mode in MODES}
    failures = []
    for mode in MODES:
        for flow in specs:
            partial = {}
            try:
                steps = execute(mode, flow, partial)
            except (RuntimeError, OSError, sp.SubprocessError, ValueError, LookupError, TypeError) as error:
                remaining = flow["steps"][len(partial):]
                failures.append([mode, flow["id"], type(error).__name__])
                steps = list(partial.values()) + [
                    dict(id=key, status="blocked" if i else "failed") for i, key in enumerate(remaining)
                ]
            results[mode][flow["id"]] = steps
    return results, failures


def run(args):
    require(not args.out.exists(), "use a fresh report path")
    catalog = g96.CATALOG if args.format6 else CATALOG
    stage = 0 if args.format6 else args.stage
    image = docker("image", "inspect", "--format", "{{.Id}}", args.image) if args.image else None
    binary = args.binary or g91.GATEWAY
    files = dict(independent=INDEPENDENT, catalog=catalog, client=CLIENT, tedious=TEDIOUS, harness=__file__,
                 cases=SPEC/"cases.json", flows=SPEC/"flows.json", commands=SPEC/"commands.jsonl",
                 dotnet_lock=g91.FILES["dotnet_lock"], node_lock=g91.FILES["node_lock"])
    if not image:
        files["gateway"] = binary
    legacy = {mode: [] for mode in MODES}
    report = dict(started=g93.utc(), revision=sp.check_output(["git","rev-parse","HEAD"], text=True).strip(),
                  dirty=bool(sp.check_output(["git","status","--porcelain"])), image=image,
                  format=6 if args.format6 else 7, stage=stage, sha256=hashes(files), legacy=legacy, flows={})
    for small in ([False] if args.focus else [True, False]):
        with tempfile.TemporaryDirectory() as tmp, postgres(publish_tds=bool(image)) as (cid, pg):
            folder = Path(tmp)
            pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
            report["postgres"] = admin(cid, "SHOW server_version")
            g96.fx.install(cid, small=small)
            pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog))
            ctx = (image_gateway(image, cid, folder, tds, pg, login, cert, catalog)
                   if image else g4.gateway(cert, pg, tds, login, binary=binary))
            with ctx as gw:
                service = None if image else gw
                if service:
                    service.get("/ready")
                client = (gw[1] if image else gw.client) | {"TZ": "UTC"}
                if not args.focus:
                    path = folder / "previous.json"
                    cte = g96.previous(cid, client, small, path, legacy)
                    if not small:
                        report["cte"] = cte
                        pages = g96.paged(cid, client, g96.recheck.inventory(), path, False)
                        for mode, rows in pages.items():
                            legacy[mode].extend(rows)
                            counts = [x["verifiedRows"] for x in legacy[mode]]
                            require((len(counts), sum(counts), counts.count(0)) == (172, 340, 43),
                                    "incomplete R01–R42")
                        require(sum(map(len, cte.values())) == 16, "CTE missing")
                if not small:
                    report["matrix"] = data = measure(cid, client, folder, service)
                    verify_reads(data, stage)
                    if stage >= 5:
                        report["replay"] = {
                            mode: run_client(cid, client, mode, folder, service=service, replay=True)
                            for mode in ("dapper", "tedious")
                        }
                        verify_replay(report["replay"], data)
                        def execute(mode, flow, partial):
                            return run_client(cid, client, mode, folder, flow=flow, service=service, partial=partial)
                        report["flows"], failed = workflows(execute)
                        if failed:
                            report["failed"] = failed
                            save(args.out.with_suffix(".failed.json"), report)
                            raise RuntimeError(f"failed workflows {failed}")
                        verify_flows(report["flows"], data)
                g4.connections(cid, 0, seconds=5)
                if service:
                    service.get("/ready")
    require(report["sha256"] == hashes(files), "fixture drift")
    report.update(finished=g93.utc(), sessions_after=0)
    save(args.out, report)
    print("PASS G9.7", "format", report["format"], "stage", stage, "legacy", sum(map(len, legacy.values())),
          "new", sum("rows" in item for reads in data.values() for item in reads),
          "workflows", sum(map(len, report["flows"].values())))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--stage", type=int, choices=range(7), default=6)
    parser.add_argument("--format6", action="store_true")
    parser.add_argument("--focus", action="store_true", help="run only R43–R54 and enabled workflows")
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--binary", type=Path)
    source.add_argument("--image")
    run(parser.parse_args())
