#!/usr/bin/env python3
"""G9.10 integer collections on real, single-session ORM clients."""
import argparse
import json
from pathlib import Path
import subprocess as sp
import tempfile

import g91
import g93
import g96
import g98
import g99
from g91 import ROOT, CLIENT, g4, g7_lab, hashes, require, save
from g98 import MODES, DRIVERS, same
from images import image_gateway
from smoke import admin, docker, postgres

SPEC = ROOT / "docs/g9.10"
CATALOG = g99.CATALOG.with_name("lab-v10.toml")
TEDIOUS = g99.TEDIOUS
COLUMNS = {
    **{f"R{i}": "Id RegionId?" for i in (73, 74, 75)},
    "R76": "Id CustomerId", "R77": "Id CustomerId",
    "R78": "Id PreviousOrderId?", "R79": "Id PreviousOrderId?",
    "R80": "OrderId LineNo CustomerId",
    **{f"T910.{i:02}": "Id OrderId?" if i == 9 else "Id" for i in range(1, 11)}
}


def inventory():
    cases = json.loads((SPEC / "cases.json").read_text())["cases"]
    require([x["id"] for x in cases] == [f"R{i}.{j:02}" for i in range(73,81) for j in range(1,5)],
            "R73-80 fixture drift")
    return {x["id"]: x for x in cases}


def schema(code):
    return [[s.rstrip("?"), "int", s.endswith("?"), 0, 0] for s in COLUMNS[code].split()]


def bind(name, value):
    text = isinstance(value, list)
    return dict(name="@"+name, type="NVarChar" if text else "Int", precision=0, scale=0,
                size=4000 if text else 0, value=json.dumps(value, separators=(",",":")) if text else value)


def controls():
    return {c["id"]: dict(sql=c["sql"], binds=[bind(k,v) for k,v in c["binds"].items()])
            for c in json.loads((SPEC/"tsql.json").read_text())}


def independent(key, values):
    # Dapper and Tedious have their own SQL. Never retry an expanded list as JSON.
    code = key[:3]
    if code in ("R73", "R74", "R75"):
        seq = [n for n in values if n is not None]
        if len(seq) == 21:
            seq += [seq[-1]] * 9
        binds = [bind(f"k{i}", n) for i,n in enumerate(seq)]
        col = "c.Id" if code == "R75" else "c.RegionId"
        positive = code == "R73"
        names = ",".join(p["name"] for p in binds)
        if not seq:
            test = ("0=1" if positive else "1=1") if not values else (
                "c.RegionId IS NULL" if positive else "c.RegionId IS NOT NULL")
        else:
            if len(seq)==1:
                test = col + ("=" if positive else "<>") + names
            else:
                test = col + (" IN (" if positive else " NOT IN (") + names + ")"
            if code == "R74" and None in values:
                test += " AND c.RegionId IS NOT NULL"
            elif (positive and None in values) or code == "R74":
                test += " OR c.RegionId IS NULL"
        sql = f"SELECT c.Id,c.RegionId FROM dbo.Customers c WHERE {test} ORDER BY c.Id"
    else:
        sub = "(SELECT j.k FROM OPENJSON(@keys) WITH (k int '$') AS j)"
        binds = [bind("keys", values)]
        if code == "R80":
            sql = ("SELECT l.OrderId,l.LineNo,h.CustomerId FROM dbo.OrderLines l "
                   "INNER JOIN dbo.Orders h ON h.Id=l.OrderId "
                   f"WHERE h.CustomerId IN {sub} ORDER BY l.OrderId,l.LineNo")
        else:
            second = "PreviousOrderId" if code in ("R78","R79") else "CustomerId"
            col = "Id" if code == "R76" else second
            op = "NOT IN" if code in ("R77","R79") else "IN"
            extra = " OR h.PreviousOrderId IS NULL" if code == "R79" else ""
            sql = f"SELECT h.Id,h.{second} FROM dbo.Orders h WHERE h.{col} {op} {sub}{extra} ORDER BY h.Id"
    return dict(sql=sql, binds=binds)


def commands(mode):
    if mode == "linq":
        return {x["id"]: dict(sql=x["sql"], binds=x["binds"])
                for x in map(json.loads, (SPEC/"commands.jsonl").read_text().splitlines())}
    require(mode in DRIVERS, "unknown client")
    return {k: independent(k, c["args"][0]) for k,c in inventory().items()}


def request(key, cmd):
    return dict(id=key, sql=cmd["sql"], params=[[b["name"][1:],b["value"]] for b in cmd["binds"]])


def worker(cid, client, mode, folder, requests, service=None):
    for item in g98.worker(cid, client, mode, folder, requests, service, program="g910" if mode != "tedious" else "g99"):
        if "result" in item:
            item["rows"] = item.pop("result")
        yield item


def run_client(cid, client, mode, folder, *, flow=None, service=None):
    cases = inventory()
    reads = {}

    def requests():
        for index, key in enumerate(flow["steps"] if flow else cases):
            values = cases[key]["args"][0]
            if flow and index:
                link = flow["links"][index-1]
                require(link["call"] == key and link["read"] == flow["steps"][index-1], "out of order")
                values = [row[link["column"]] for row in reads[link["read"]]["rows"]]
                if link["distinct"]:
                    values = list(dict.fromkeys(values))
            yield (dict(id=key, args=[values]) if mode == "linq" else request(key, independent(key,values)))

    for item in worker(cid, client, mode, folder, requests(), service):
        reads[item["id"]] = item
    return list(reads.values())


def run_sql(cid, client, mode, folder, service=None):
    reqs = (request(key, cmd) for key,cmd in controls().items())
    return list(worker(cid, client, mode, folder, reqs, service))


def check_item(item, key, command, rows, ok):
    want = dict(id=key, command=command)
    if ok:
        want.update(rows=rows, metadata=schema(key[:3] if key.startswith("R") else key))
    else:
        want.update(error=50001)
    require(same(item, want), f"unexpected {key}: {item}, wanted {want}")


def verify_reads(matrix, stage):
    cases = inventory()
    require(set(matrix) == set(MODES), "client set")
    for mode, items in matrix.items():
        cmds = commands(mode)
        for (key, c), item in zip(cases.items(), items, strict=True):
            level = 0 if key[:3] in ("R73","R74","R75") and key != "R75.03" else (
                1 if key=="R75.03" else 2 if key[:3] in ("R76","R77") else 3 if key[:3] in ("R78","R79") else 4)
            check_item(item, key, cmds[key], c["rows"], level <= stage)


def verify_sql(observed, stage):
    cases = json.loads((SPEC/"tsql.json").read_text())
    require(set(observed) == set(DRIVERS), "T910 clients")
    cmds = controls()
    for items in observed.values():
        for c, item, level in zip(cases,items,(1,1,0,0,3,3,3,3,4,4),strict=True):
            check_item(item,c["id"],cmds[c["id"]],c["rows"],level<=stage)


def verify_flows(observed, matrix):
    flows = json.loads((SPEC/"flows.json").read_text())
    require(set(observed) == set(MODES), "flow clients")
    for mode,group in observed.items():
        by_id = {item["id"]:item for item in matrix[mode]}
        require(set(group)=={"F09","F10"}, "flow IDs")
        for flow in flows:
            want = [by_id[key] for key in flow["steps"]]
            require(same(group[flow["id"]],want), "workflow mismatch")
            for edge in flow["links"]:
                values = [row[edge["column"]] for row in by_id[edge["read"]]["rows"]]
                if edge["distinct"]:
                    values = list(dict.fromkeys(values))
                require(same([values], inventory()[edge["call"]]["args"]), "broken link")


def edge_requests():
    # Crossing 30 values makes EF 10 send 40 RPC arguments. Use one connection
    # to distinguish a decoder refusal from a broken client or stale session.
    for n in (20,21,30,31,32,33):
        yield dict(id=f"R75.edge-{n}", args=[list(range(1,n+1))])
        yield dict(id="R75.02", args=[[3,4]])


def verify_edges(events):
    for actual, req in zip(events,edge_requests(),strict=True):
        if req["id"] == "R75.02":
            check_item(actual,req["id"],commands("linq")[req["id"]],inventory()[req["id"]]["rows"],True)
            continue
        values = req["args"][0]
        size = ((len(values)+9)//10)*10
        binds = [bind("ids"+str(i+1),v) for i,v in enumerate(values+[values[-1]]*(size-len(values)))]
        params = ", ".join(b["name"] for b in binds)
        sql = ("SELECT [c].[Id], [c].[RegionId]\nFROM [dbo].[Customers] AS [c]\n"
               f"WHERE [c].[Id] NOT IN ({params})\nORDER BY [c].[Id]")
        check_item(actual, req["id"], dict(sql=sql,binds=binds), [], size<=32)


def verify_change(changed, matrix):
    require(set(changed)==set(MODES), "missing changed-data run")
    # Customer 4 and its order 106 have left the selected region.
    for mode, items in changed.items():
        original = {x["id"]:x for x in matrix[mode]}
        for key, item, keys, remove in zip(
                ["R73.02","R80.02","R76.02","R78.02"], items,
                [[10],[2,5,8],[102,103],[102,103]], [4,106,106,None], strict=True):
            cmd = original[key]["command"]
            if mode == "linq":
                if key!="R73.02":
                    cmd = dict(cmd,binds=[bind(cmd["binds"][0]["name"][1:],keys)])
            else:
                cmd = independent(key,keys)
            rows = [v for v in original[key]["rows"] if v[0] != remove]
            check_item(item,key,cmd,rows,True)


def run(args):
    require(not args.out.exists(), "use a fresh report path")
    catalog = g99.CATALOG if args.format9 else CATALOG
    stage = 0 if args.format9 else args.stage
    image = docker("image", "inspect", "--format", "{{.Id}}", args.image) if args.image else None
    binary = args.binary or g91.GATEWAY
    files = dict(catalog=catalog, client=CLIENT, tedious=TEDIOUS,
                 harness=__file__, shared=g98.__file__, tsql=SPEC/"tsql.json",
                 cases=SPEC/"cases.json", flows=SPEC/"flows.json", commands=SPEC/"commands.jsonl",
                 dotnet_lock=g91.FILES["dotnet_lock"], node_lock=g91.FILES["node_lock"])
    if not image:
        files["gateway"] = binary
    report = dict(started=g93.utc(), revision=sp.check_output(["git","rev-parse","HEAD"], text=True).strip(),
                  dirty=bool(sp.check_output(["git","status","--porcelain"])), image=image,
                  format=9 if args.format9 else 10, stage=stage, sha256=hashes(files), flows={})
    if not args.focus:
        with tempfile.TemporaryDirectory() as tmp:
            old = Path(tmp)/"previous.json"
            previous = argparse.Namespace(out=old, binary=binary, image=args.image, format8=False,
                                          stage=6, focus=False)
            g99.run(previous, catalog_override=None if args.format9 else catalog)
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
                print(mode, sum("rows" in x for x in data[mode]), "of 32", flush=True)
            verify_reads(data, stage)
            report["sql"] = {m: run_sql(cid, client, m, folder, service) for m in DRIVERS}
            verify_sql(report["sql"], stage)
            if stage >= 5:
                specs = json.loads((SPEC / "flows.json").read_text())
                for mode in MODES:
                    report["flows"][mode] = {
                        f["id"]:run_client(cid, client, mode, folder, flow=f, service=service) for f in specs
                    }
                verify_flows(report["flows"], data)
                report["edges"] = list(worker(cid,client,"linq",folder,edge_requests(),service))
                verify_edges(report["edges"])
                admin(cid,"UPDATE public.customers SET region_id=20 WHERE customer_id=4;")
                try:
                    report["changed"] = {
                        m:run_client(cid,client,m,folder,flow=specs[0],service=service) for m in MODES
                    }
                    verify_change(report["changed"],data)
                finally:
                    admin(cid,"UPDATE public.customers SET region_id=10 WHERE customer_id=4;")
            g4.connections(cid, 0, seconds=5)
            if service:
                service.get("/ready")
    require(report["sha256"] == hashes(files), "fixture drift")
    report.update(finished=g93.utc(), sessions_after=0)
    save(args.out, report)
    print("PASS G9.10", "format", report["format"], "stage", stage,
          "reads", sum("rows" in item for reads in data.values() for item in reads),
          "SQL", sum("rows" in item for reads in report["sql"].values() for item in reads),
          "workflows", sum(map(len, report["flows"].values())))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--stage", type=int, choices=range(7), default=6)
    parser.add_argument("--format9", action="store_true")
    parser.add_argument("--focus", action="store_true")
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--binary", type=Path)
    source.add_argument("--image")
    run(parser.parse_args())
