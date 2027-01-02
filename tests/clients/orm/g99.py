#!/usr/bin/env python3
"""G9.9. Real LINQ, Dapper and Tedious clients on a pinned, disposable lab."""
import argparse
import json
from pathlib import Path
import runpy
import subprocess as sp
import tempfile

import g91
import g93
import g96
import g98
from g91 import ROOT, CLIENT, g4, g7_lab, hashes, require, save
from g98 import MODES, DRIVERS, same, int_binds, pointer
from images import image_gateway
from smoke import admin, docker, postgres

SPEC = ROOT / "docs/g9.9"
LAB = runpy.run_path(str(SPEC / "lab.py"))
CATALOG = g98.CATALOG.with_name("lab-v9.toml")
TEDIOUS = g91.TEDIOUS.with_name("g99.mjs")
INDEPENDENT = Path(__file__).with_name("commands99.json")
STAGE = dict(R63=0, R64=1, R65=1, R66=1, R67=2, R68=2, R69=3, R70=2, R71=3, R72=3)
COLUMNS = {
    "R63": "Id Price:12,2", "R64": "Id Y? M? D?", "R65": "Id DayValue:date", "R66": "Id Days?",
    "R67": "Id Twice:13,2", "R68": "Id Squared:25,4", "R69": "OrderId LineNo Total:25,4",
    "R70": "Id Net:12,2", "R71": "Id PaymentId? Net:12,2", "R72": "OrderId LineNo Difference:13,2",
    "T99.01": "Id Elapsed?", "T99.02": "Id M", "T99.03": "Id Twice?:13,2",
    "T99.04": "OrderId LineNo Total:23,2", "T99.05": "Id Net:12,2",
    "T99.06": "OrderId LineNo Chosen:12,2", "T99.07": "Id Y", "T99.08": "Id PaymentId? Twice:13,2",
}


def inventory():
    cases = LAB["inventory"]()
    require([c["id"] for c in cases] == [f"{code}.{i:02}" for code in STAGE for i in range(1,5)],
            "incomplete R63–72")
    return {c["id"]: c for c in cases}


def schema(code):
    fields = []
    for col in COLUMNS[code].split():
        name, _, tag = col.partition(":")
        kind = "decimal" if "," in tag else tag or "int"
        p, s = map(int, tag.split(",")) if kind == "decimal" else (0, 0)
        fields.append([name.rstrip("?"), kind, name.endswith("?"), p, s])
    return fields


def command_map():
    return {x["id"]: dict(sql=x["sql"], binds=x["binds"])
            for x in map(json.loads, (SPEC / "commands.jsonl").read_text().splitlines())}


def independent_sql(mode, key):
    require(mode in DRIVERS, "unexpected driver")
    return json.loads(INDEPENDENT.read_text())[key[:3]]


def params(code, args):
    require(code in STAGE and len(args) == 1, "wrong parameter count")
    return [["n", args[0]]]


def expected_binds(case, mode):
    return int_binds(params(case["id"][:3], case["args"]))


def sql_cases():
    items = json.loads((SPEC / "tsql.json").read_text())
    for item in items:
        item["params"] = None
    for index, n in ((0,4), (2,104), (3,103), (7,104)):
        case = items[index]
        require(case["sql"].count(f"<={n}") == 1, "unknown RPC target")
        sql = case["sql"].replace(f"<={n}", "<=@n")
        items.append(dict(id=case["id"]+"-rpc", sql=sql, params=[["n", n]], rows=case["rows"]))
    return items


def worker(cid, client, mode, folder, requests, service=None, zone="UTC"):
    for item in g98.worker(cid, client, mode, folder, requests, service, program="g99", zone=zone):
        if "result" in item:
            item["rows"] = item.pop("result")
        yield item


def run_client(cid, client, mode, folder, *, flow=None, partial=None, service=None, zone="UTC"):
    cases = inventory()
    reads = {} if partial is None else partial

    def requests():
        for index, key in enumerate(flow["steps"] if flow else cases):
            if flow and index:
                link = flow["links"][index-1]
                require(link["call"] == key and link["arg"] == 0 and link["read"] == flow["steps"][index-1],
                        "invalid link")
                args = [pointer(reads[link["read"]]["rows"], link["path"])]
            else:
                args = cases[key]["args"]
            if mode == "linq":
                yield dict(id=key, args=args)
            else:
                yield dict(id=key, sql=independent_sql(mode, key), params=params(key[:3], args))

    for item in worker(cid, client, mode, folder, requests(), service, zone):
        key = item["id"]
        if "rows" in item:
            require(same(item["rows"], cases[key]["rows"]), f"rows {mode} {key}: {item['rows']}")
        elif flow:
            raise RuntimeError(f"workflow failed {mode} {key}")
        reads[key] = item
    return list(reads.values())


def run_sql(cid, client, mode, folder, service=None):
    requests = (dict(id=c["id"], sql=c["sql"], params=c["params"] or []) for c in sql_cases())
    return list(worker(cid, client, mode, folder, requests, service))


def verify_reads(matrix, stage):
    cases, commands = inventory(), command_map()
    require(set(matrix) == set(MODES), "missing client")
    for mode, items in matrix.items():
        for item, key in zip(items, cases, strict=True):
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
            require(same(expected, item), f"{mode} {key} mismatch: {item}")


def verify_sql(observed, stage):
    require(set(observed) == set(DRIVERS), "missing SQL driver")
    for mode, items in observed.items():
        for item, case in zip(items, sql_cases(), strict=True):
            key = case["id"]
            expected = dict(id=key, command=dict(sql=case["sql"], binds=int_binds(case["params"])))
            if "error" in item:
                require(stage < 4, f"unexpected SQL rejection {mode} {key}")
                expected.update(error=50001)
            else:
                require(stage, f"baseline drift {mode} {key}")
                expected.update(rows=case["rows"], metadata=schema(key[:6]))
            require(same(expected, item), f"{mode} {key} mismatch: {item}")


def verify_flows(observed, matrix):
    specs = json.loads((SPEC / "flows.json").read_text())
    cases = inventory()
    require(set(observed) == set(MODES), "missing client")
    for mode, flows in observed.items():
        require(list(flows) == ["F07", "F08"], "missing flow")
        for spec in specs:
            steps = flows[spec["id"]]
            for key, step in zip(spec["steps"], steps, strict=True):
                expected = next(r for r in matrix[mode] if r["id"] == key)
                require("rows" in expected and same(step, expected), f"flow mismatch {mode} {key}")
            for step, link in zip(steps[:-1], spec["links"], strict=True):
                require(step["id"] == link["read"] and
                        pointer(step["rows"], link["path"]) == cases[link["call"]]["args"][link["arg"]],
                        "bad workflow link")


def wide(cid, client, folder, service):
    reports = {}
    for mode in ("linq", "dapper"):
        req = (dict(id="W73", args=[5]) if mode == "linq" else
               dict(id="W73", sql="SELECT x.Id,x.Price*x.Price AS Squared FROM dbo.Products x "
                    "WHERE x.Id=@n ORDER BY x.Id", params=[["n",5]]))
        [row] = worker(cid, client, mode, folder, [req], service)
        require(row["metadata"] == schema("R68") and row["rows"] == [[5,"99999999999800000000.0001"]],
                f"wide decimal {mode}")
        reports[mode] = row
    return reports


def run(args, *, catalog_override=None):
    require(not args.out.exists(), "use a fresh report path")
    catalog = catalog_override or (g98.CATALOG if args.format8 else CATALOG)
    stage = 0 if args.format8 else args.stage
    image = docker("image", "inspect", "--format", "{{.Id}}", args.image) if args.image else None
    binary = args.binary or g91.GATEWAY
    files = dict(independent=INDEPENDENT, catalog=catalog, client=CLIENT, tedious=TEDIOUS,
                 harness=__file__, shared=g98.__file__, tsql=SPEC/"tsql.json",
                 cases=SPEC/"cases.json", flows=SPEC/"flows.json", commands=SPEC/"commands.jsonl",
                 dotnet_lock=g91.FILES["dotnet_lock"], node_lock=g91.FILES["node_lock"])
    if not image:
        files["gateway"] = binary
    report = dict(started=g93.utc(), revision=sp.check_output(["git","rev-parse","HEAD"], text=True).strip(),
                  dirty=bool(sp.check_output(["git","status","--porcelain"])), image=image,
                  format=10 if catalog_override else 8 if args.format8 else 9, stage=stage, sha256=hashes(files), flows={})
    if not args.focus:
        with tempfile.TemporaryDirectory() as tmp:
            old = Path(tmp)/"previous.json"
            previous = argparse.Namespace(out=old, binary=binary, image=args.image, format7=False,
                                          stage=6, focus=False)
            g98.run(previous, catalog_override=None if args.format8 else catalog)
            report["previous"] = json.loads(old.read_text())
    with tempfile.TemporaryDirectory() as tmp, postgres(publish_tds=bool(image)) as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        report["postgres"] = admin(cid, "SHOW server_version")
        g96.fx.install(cid, small=False)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog))
        ctx = (image_gateway(image, cid, folder, tds, pg, login, cert, catalog)
               if image else g4.gateway(cert, pg, tds, login, binary=binary))
        with ctx as gw:
            service = None if image else gw
            client = gw[1] if image else gw.client
            if service:
                service.get("/ready")
            report["matrix"] = data = {}
            for mode in MODES:
                data[mode] = run_client(cid, client, mode, folder, service=service)
                print(mode, sum("rows" in x for x in data[mode]), "of 40", flush=True)
            verify_reads(data, stage)
            report["sql"] = {m: run_sql(cid, client, m, folder, service) for m in DRIVERS}
            verify_sql(report["sql"], stage)
            if stage >= 4:
                report["wide"] = wide(cid, client, folder, service)
            if stage >= 5:
                specs = json.loads((SPEC / "flows.json").read_text())
                for mode in MODES:
                    report["flows"][mode] = {
                        f["id"]:run_client(cid, client, mode, folder, flow=f, service=service) for f in specs
                    }
                    civil = run_client(cid, client, mode, folder, service=service, zone="Asia/Ho_Chi_Minh")
                    require(same(civil, data[mode]), f"time zone drift {mode}")
                verify_flows(report["flows"], data)
                report["zone_rechecks"] = 120
            g4.connections(cid, 0, seconds=5)
            if service:
                service.get("/ready")
    require(report["sha256"] == hashes(files), "fixture drift")
    report.update(finished=g93.utc(), sessions_after=0)
    save(args.out, report)
    print("PASS G9.9", "format", report["format"], "stage", stage,
          "reads", sum("rows" in item for reads in data.values() for item in reads),
          "SQL", sum("rows" in item for reads in report["sql"].values() for item in reads),
          "workflows", sum(map(len, report["flows"].values())))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--stage", type=int, choices=range(7), default=6)
    parser.add_argument("--format8", action="store_true")
    parser.add_argument("--focus", action="store_true")
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--binary", type=Path)
    source.add_argument("--image")
    run(parser.parse_args())
