#!/usr/bin/env python3
"""Replay seven-table reads over TLS. CTE observations are outside the ORM score."""
import argparse
import json
from pathlib import Path
import re
import subprocess as sp
import tempfile

import fixture94
import fixture95 as fx
import g91
import g92
import g93
import g94
from g91 import CLIENT, g4, g7_lab, hashes, require, save
from images import image_gateway
from smoke import admin, docker, postgres

TEDIOUS = g91.TEDIOUS.with_name("g95.mjs")
SCOPED = (0, 16, 24, 24, 32, 32, 32)


def ctes():
    data = dict(queries={}, cases=[])
    for code, name, rows in (
        ("T1", "LastDay", [[101, 5], [102, None], [104, 9], [106, 4]]),
        ("T2", "DeliveredCount", [[101, 1], [104, 1], [106, 1]]),
    ):
        data["queries"][code] = dict(params=["n"], columns=["OrderId", name], comparison="ordered")
        for i, n in enumerate((100, 101, 104, 106), 1):
            data["cases"].append(dict(id=f"{code}.{i:02}", args=[n], rows=[r for r in rows if r[0] <= n]))
    return data


def scoped(cid, client, data, cases, baseline, *, cte=False):
    save(cases, data)
    results = {}
    linq = dict(re.findall(r"-- (R\d+) @n=Int\(0,0,0\)\n(.*?)\n```",
                           (fx.CASES.parent / "linq.md").read_text(), re.S))
    require(len(linq) == 8, "missing LINQ snapshots")
    for mode in g92.CLIENTS:
        if cte and mode == "linq":
            continue
        cmd = (["node", TEDIOUS, cases, "baseline" if baseline else "matrix"] if mode == "tedious"
               else ["dotnet", CLIENT, "g95", ("baseline-" if baseline else "") + mode, cases])
        results[mode] = reads = g92.execute(cid, client, cmd)
        for row, expected in zip(reads, data["cases"], strict=True):
            require(row["id"] == expected["id"], "incorrect case order")
            if mode == "linq":
                sql = row["command"]["sql"]
                require(sql.split() == linq[row["id"][:3]].split(), f"changed provider SQL {sql}")
            if baseline:
                require(row.get("error") == 50001, "format 4 allowed scoped read")
            else:
                require(row["metadata"] and row["verifiedRows"] == len(expected["rows"]), "wrong result")
        print(mode, len(reads), "CTE" if cte else "scoped reads", flush=True)
    return results


def remap(cid, catalog):
    text = fx.CATALOG.read_text()
    for old, new in (("orders", "Customer.Orders"), ("order_lines", "Order Items"),
                     ("payments", "Paid.With Space"), ("shipments", "Shipped.Items")):
        admin(cid, f'ALTER TABLE public.{old} RENAME TO "{new}"')
        text = text.replace(f'["public", "{old}"]', f'["public", "{new}"]')
    for table, old, new in (("Order Items", "line_no", "Line.Number"),
                            ("Shipped.Items", "delivered_day", "Day Arrived")):
        admin(cid, f'ALTER TABLE public."{table}" RENAME COLUMN {old} TO "{new}"')
        text = text.replace(f'column = "{old}"', f'column = "{new}"')
    catalog.write_text(text)


def run(args):
    data = fx.inventory()
    require(not args.out.exists(), "use a new evidence path")
    data["cases"] = data["cases"][:SCOPED[args.stage]]
    catalog = fixture94.CATALOG if args.format4 else fx.CATALOG
    binary = args.binary or g91.GATEWAY
    files = g92.FILES | dict(catalog=catalog, cases93=g94.fixture93.CASES, cases94=fixture94.CASES,
                             harness95=Path(__file__), fixture95=Path(fx.__file__), ddl95=fx.DDL,
                             cases95=fx.CASES, tedious94=g94.TEDIOUS, tedious95=TEDIOUS)
    image = None
    if args.image:
        files.pop("gateway")
        image = docker("image", "inspect", "--format", "{{.Id}}", args.image)
    else:
        files["gateway"] = binary
    results = {k: [] for k in g92.CLIENTS}
    report = dict(started=g93.utc(), revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
                  dirty=bool(sp.check_output(["git", "status", "--porcelain"])),
                  format=4 if args.format4 else 5, stage=args.stage, sha256=hashes(files),
                  image=image, clients=results, cte={})
    for small in (True, False):
        with tempfile.TemporaryDirectory() as tmp, postgres(publish_tds=bool(image)) as (cid, pg):
            folder = Path(tmp)
            pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
            report["postgres"] = admin(cid, "SHOW server_version")
            fx.install(cid, small=small)
            if args.remap:
                require(not args.format4 and not image, "remapping needs native v5")
                catalog = folder / "alternate.toml"
                remap(cid, catalog)
                report["remap"] = hashes({"catalog": catalog})
            elif args.format4:
                catalog = folder / "v4-seven.toml"
                catalog.write_text(fixture94.CATALOG.read_text() + "\n" +
                                   (fx.CASES.parent / "shipment.toml").read_text())
                report["extended_v4"] = hashes({"catalog": catalog})
            pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog))
            ctx = (image_gateway(image, cid, folder, tds, pg, login, cert, catalog)
                   if image else g4.gateway(cert, pg, tds, login, binary=binary))
            with ctx as service:
                if not image:
                    service.get("/ready")
                client = (service[1] if image else service.client) | {"TZ": "UTC"}
                for mode, values in g94.previous(cid, client, small).items():
                    results[mode].extend(values)
                if not small:
                    inputs = folder / "inputs.json"
                    for mode, rows in g94.relational(cid, client, fixture94.inventory(), inputs, False).items():
                        results[mode].extend(rows)
                    before = None if image else service.metric("queries_started_total")
                    if data["cases"]:
                        for mode, rows in scoped(cid, client, data, inputs, args.format4).items():
                            results[mode].extend(rows)
                    if args.stage >= 3:
                        report["cte"] = scoped(cid, client, ctes(), inputs, args.format4, cte=True)
                    if not image:
                        delta = service.metric("queries_started_total") - before
                        count = len(data["cases"]) * 3 + (16 if args.stage >= 3 else 0)
                        require(delta == (0 if args.format4 else count), "unexpected executions")
                if not image:
                    service.get("/ready")
                g4.connections(cid, 0, seconds=5)
    report["reads"] = sum(len(v) for v in results.values())
    report["cte_reads"] = sum(len(v) for v in report["cte"].values())
    require(report["reads"] == 324 + 3 * len(data["cases"]), "incomplete matrix")
    require(report["cte_reads"] == (16 if args.stage >= 3 else 0), "incomplete CTE")
    if args.stage >= 4 and not args.format4:
        for reads in results.values():
            counts = [r["verifiedRows"] for r in reads]
            require((len(counts), sum(counts), counts.count(0)) == (140, 288, 35), "wrong totals")
    report["finished"] = g93.utc()
    require(report["sha256"] == hashes(files), "inputs changed during replay")
    report.update(sessions_after=0)
    save(args.out, report)
    print("PASS G9.5", report["reads"], "+", report["cte_reads"], "format", report["format"], "stage", args.stage)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--stage", type=int, choices=range(7), default=6)
    parser.add_argument("--format4", action="store_true")
    parser.add_argument("--remap", action="store_true")
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--binary", type=Path)
    source.add_argument("--image")
    run(parser.parse_args())
