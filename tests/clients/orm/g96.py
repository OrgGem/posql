#!/usr/bin/env python3
"""Replay all previously accepted reads and both sides of the current page boundary."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess as sp
import sys
import tempfile
import tomllib

import fixture94
import fixture95 as fx
import g91
import g92
import g93
import g94
import g95
from g91 import CLIENT, ROOT, g4, g7_lab, hashes, require, save
from images import image_gateway
from smoke import admin, docker, postgres

SPEC = ROOT / "docs/g9.6"
sys.path.insert(0, str(SPEC))
import recheck

CATALOG = fx.CATALOG.with_name("lab-v6.toml")
TEDIOUS = g91.TEDIOUS.with_name("g96.mjs")
FIRST = dict(R35=1, R42=1, R36=2, R37=2, R38=2, R39=3, R40=3, R41=4)


def digest(rows):
    return sha256(json.dumps(rows, separators=(",", ":")).encode()).hexdigest()


def binds(case, spec, mode):
    fields = dict(zip(spec["params"], case["args"], strict=True))
    if mode != "linq":
        return [["@" + k, v] for k, v in fields.items()]
    take = fields.pop("take")
    if "skip" not in fields:
        return [["@p", take]] + [["@" + k, v] for k, v in fields.items()]
    skip = fields.pop("skip")
    args = [["@" + k, v] for k, v in fields.items()] + [["@p", skip]]
    if take != skip:
        args.append(["@p" + str(len(args)), take])
    return args


def paged(cid, client, data, cases, baseline, *, snapshots=True):
    save(cases, data)
    results = {}
    linq = dict(re.findall(r"-- (R[0-9.]+) [^\n]+\n(.*?)\n```",
                           (SPEC / "linq.md").read_text(), re.S))
    require(len(linq) == 12, "missing LINQ snapshots")
    for mode in g92.CLIENTS:
        cmd = (["node", TEDIOUS, cases, "baseline" if baseline else "matrix"] if mode == "tedious"
               else ["dotnet", CLIENT, "g96", ("baseline-" if baseline else "") + mode, cases])
        results[mode] = reads = g92.execute(cid, client, cmd)
        for row, case in zip(reads, data["cases"], strict=True):
            key = case["id"]
            expected = binds(case, data["queries"][key[:3]], mode)
            require(row["id"] == key and row["binds"] == expected, f"{key} {mode} wrong bindings")
            if "command" in row:
                types = row["command"]["types"]
                require([(t["name"], t["type"]) for t in types] == [(n, "Int") for n, _ in expected],
                        "unexpected parameter signature")
            if mode == "linq" and snapshots:
                require(row["command"]["sql"].replace("\r\n", "\n") == linq.get(key, linq[key[:3]]),
                        f"changed EF SQL {key}")
            if baseline:
                require(row.get("error") == 50001, f"unexpected success {key}")
            else:
                require(row["metadata"] and row["verifiedRows"] == len(case["rows"])
                        and row["digest"] == digest(case["rows"]), f"wrong result {key}")
        print(mode, len(reads), "rejections" if baseline else "pages", flush=True)
    return results


def remap(cid, catalog):
    text = CATALOG.read_text()
    commands = []
    for i, table in enumerate(tomllib.loads(text)["tables"]):
        name = table["physical"][1]
        new = f'Area {i}.{name}'
        commands.append(f'ALTER TABLE public."{name}" RENAME TO "{new}"')
        text = text.replace(f'["public", "{name}"]', f'["public", "{new}"]')
        for column in table["columns"]:
            col = column["column"]
            commands.append(f'ALTER TABLE public."{new}" RENAME COLUMN "{col}" TO "Item.{col}"')
            text = text.replace(f'column = "{col}"', f'column = "Item.{col}"')
    admin(cid, ";".join(commands))
    catalog.write_text(text)


def previous(cid, client, small, inputs, results):
    for mode, values in g94.previous(cid, client, small).items():
        results[mode].extend(values)
    if not small:
        for mode, values in g94.relational(cid, client, fixture94.inventory(), inputs, False).items():
            results[mode].extend(values)
        for mode, values in g95.scoped(cid, client, fx.inventory(), inputs, False).items():
            results[mode].extend(values)
        return g95.scoped(cid, client, g95.ctes(), inputs, False, cte=True)


def run(args):
    require(not args.out.exists(), "use a new evidence path")
    data = recheck.inventory()
    stage = 0 if args.format5 else args.stage
    catalog = fx.CATALOG if args.format5 else CATALOG
    binary = args.binary or g91.GATEWAY
    files = g92.FILES | dict(catalog=catalog, cases93=g94.fixture93.CASES, cases94=fixture94.CASES,
                             harness95=Path(g95.__file__), fixture95=Path(fx.__file__), ddl95=fx.DDL,
                             cases95=fx.CASES, tedious94=g94.TEDIOUS, tedious95=g95.TEDIOUS,
                             cases96=SPEC / "cases.json", tedious96=TEDIOUS, harness96=Path(__file__),
                             linq=SPEC / "linq.md", oracle=Path(recheck.__file__))
    image = None
    if args.image:
        files.pop("gateway")
        image = docker("image", "inspect", "--format", "{{.Id}}", args.image)
    else:
        files["gateway"] = binary
    results = {k: [] for k in g92.CLIENTS}
    report = dict(started=g93.utc(), revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
                  dirty=bool(sp.check_output(["git", "status", "--porcelain"])),
                  format=5 if args.format5 else 6, stage=stage, sha256=hashes(files),
                  image=image, clients=results, cte={}, rejected={})
    for small in (True, False):
        with tempfile.TemporaryDirectory() as tmp, postgres(publish_tds=bool(image)) as (cid, pg):
            folder = Path(tmp)
            pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
            report["postgres"] = admin(cid, "SHOW server_version")
            fx.install(cid, small=small)
            if args.remap:
                require(not args.format5 and not image, "remapping needs native v6")
                catalog = folder / "alternate.toml"
                remap(cid, catalog)
                report["remap"] = hashes({"catalog": catalog})
            pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog))
            ctx = (image_gateway(image, cid, folder, tds, pg, login, cert, catalog)
                   if image else g4.gateway(cert, pg, tds, login, binary=binary))
            with ctx as service:
                if not image:
                    service.get("/ready")
                client = (service[1] if image else service.client) | {"TZ": "UTC"}
                inputs = folder / "inputs.json"
                cte = previous(cid, client, small, inputs, results)
                if not small:
                    report["cte"] = cte
                    for reject in (True, False):
                        subset = [c for c in data["cases"] if (FIRST[c["id"][:3]] > stage) == reject]
                        if not subset:
                            continue
                        if not image:
                            before = service.metric("queries_started_total")
                        pages = paged(cid, client, dict(data, cases=subset), inputs, reject)
                        if reject:
                            report["rejected"] = pages
                        else:
                            for mode, rows in pages.items():
                                results[mode].extend(rows)
                        if not image:
                            delta = service.metric("queries_started_total") - before
                            require(delta == (0 if reject else 3 * len(subset)), "unexpected executions")
                if not image:
                    service.get("/ready")
                g4.connections(cid, 0, seconds=5)
    report["reads"] = sum(len(v) for v in results.values())
    report["cte_reads"] = sum(len(v) for v in report["cte"].values())
    require(report["reads"] == [420, 444, 480, 504, 516, 516, 516][stage], "incomplete matrix")
    require(report["cte_reads"] == 16, "incomplete CTE")
    if stage >= 4:
        for mode, reads in results.items():
            counts = [r["verifiedRows"] for r in reads]
            require((len(counts), sum(counts), counts.count(0)) == (172, 340, 43), "wrong totals")
            require(sum(len(x["binds"]) for x in reads[-32:]) == (76 if mode == "linq" else 80),
                    "wrong RPC count")
    report["finished"] = g93.utc()
    require(report["sha256"] == hashes(files), "inputs changed during replay")
    report.update(sessions_after=0)
    save(args.out, report)
    print("PASS G9.6", report["reads"], "+", report["cte_reads"], "format", report["format"], "stage", stage)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--stage", type=int, choices=range(7), default=6)
    parser.add_argument("--format5", action="store_true")
    parser.add_argument("--remap", action="store_true")
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--binary", type=Path)
    source.add_argument("--image")
    run(parser.parse_args())
