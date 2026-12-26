#!/usr/bin/env python3
"""Replay a fixed prefix of the six-table matrix. Disposable loopback lab only."""
import argparse
import json
from pathlib import Path
import subprocess as sp
import tempfile

import fixture93
import fixture94 as fx
import g91
import g92
import g93
from g91 import CLIENT, g4, g7_lab, hashes, require, save
from images import image_gateway
from smoke import admin, docker, postgres

TEDIOUS = g91.TEDIOUS.with_name("g94.mjs")
RELEASE93 = "eb4b174dbfe62a6eb6209b1b30a80f6949da2ab940db13aac6cf282e2c9f3d34"
CASES_PER_STAGE = [0, 16, 24, 32, 48]


def previous(cid, client, small):
    cases = json.loads(g91.CASES.read_text()) if small else g92.inventory()["cases"]
    results = {}
    for mode in g92.CLIENTS:
        if small:
            cmd = ["node", g91.TEDIOUS, "current"] if mode == "tedious" else g91.dotnet(mode)
        else:
            cmd = (["node", g92.TEDIOUS, g92.CASES, "matrix"] if mode == "tedious"
                   else ["dotnet", CLIENT, "g92", mode, g92.CASES])
        reads = g92.execute(cid, client, cmd)
        if small and mode == "tedious":
            extra = reads.pop()
            require(extra["code"] == "Regions" and extra["metadata"], "missing Regions")
        for row, expected in zip(reads, cases, strict=True):
            key = "code" if small else "id"
            require(row[key] == expected[key] and row["metadata"]
                    and row["verifiedRows"] == len(expected["rows"]), "wrong legacy result")
            if small:
                require(row["args"] == expected["args"], "wrong pagination")
        results[mode] = reads
    if not small:
        for mode, typed in g93.typed(cid, client, fixture93.CASES).items():
            results[mode].extend(typed)
    return results


def relational(cid, client, data, cases, baseline):
    results = {}
    save(cases, data)
    for mode in g92.CLIENTS:
        cmd = (["node", TEDIOUS, cases, "baseline" if baseline else "matrix"] if mode == "tedious"
               else ["dotnet", CLIENT, "g94", ("baseline-" if baseline else "") + mode, cases])
        results[mode] = reads = g92.execute(cid, client, cmd)
        for row, expected in zip(reads, data["cases"], strict=True):
            require(row["id"] == expected["id"], "incorrect case order")
            if baseline:
                require(row.get("error") == 50001, "unexpected format 3 outcome")
                # The public error is intentionally generic. Describe the missing
                # capability without claiming an internal error priority.
                row["reason"] = ("DISTINCT on mapped Customers" if row["id"].startswith("R22")
                                 else "requires relations absent from format 3")
            else:
                require(row["metadata"] and row["verifiedRows"] == len(expected["rows"]), "wrong result")
                if mode != "tedious":
                    cmd = row["command"]
                    require(len(cmd["types"]) == 1 and "SELECT" in cmd["sql"].upper(), "wrong RPC shape")
        print(mode, len(reads), "relational reads", flush=True)
    return results


def run(args):
    data = fx.inventory()
    require(not args.out.exists(), "use a new evidence path")
    data["cases"] = data["cases"][:CASES_PER_STAGE[args.stage]]
    catalog = fixture93.CATALOG if args.format3 else fx.CATALOG
    binary = args.binary or g91.GATEWAY
    files = g92.FILES | dict(catalog94=catalog, cases93=fixture93.CASES, cases94=fx.CASES,
                             harness94=Path(__file__), fixture94=Path(fx.__file__), ddl94=fx.DDL)
    if args.stage:
        files["tedious94"] = TEDIOUS
    image = None
    if args.image:
        files.pop("gateway")
        image = docker("image", "inspect", "--format", "{{.Id}}", args.image)
    else:
        files["gateway"] = binary
    results = {k: [] for k in g92.CLIENTS}
    report = dict(started=g93.utc(), revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
                  dirty=bool(sp.check_output(["git", "status", "--porcelain"])),
                  format=3 if args.format3 else 4, stage=args.stage, sha256=hashes(files),
                  image=image, clients=results)
    if args.base:
        require(args.format3 and report["sha256"]["gateway"] == RELEASE93, "wrong BASE-94")
    for small in (True, False):
        with tempfile.TemporaryDirectory() as tmp, postgres(publish_tds=bool(image)) as (cid, pg):
            folder = Path(tmp)
            pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
            report["postgres"] = admin(cid, "SHOW server_version")
            fx.install(cid, small=small)
            if args.remap:
                require(not args.format3 and not image, "remapping needs native v4")
                catalog = folder / "alternate.toml"
                text = fx.CATALOG.read_text()
                for old, new in (("orders", "Customer.Orders"), ("order_lines", "Order Items"),
                                 ("payments", "Paid.With Space")):
                    admin(cid, f'ALTER TABLE public.{old} RENAME TO "{new}"')
                    text = text.replace(f'["public", "{old}"]', f'["public", "{new}"]')
                admin(cid, 'ALTER TABLE public."Order Items" RENAME COLUMN line_no TO "Line.Number"')
                catalog.write_text(text.replace('column = "line_no"', 'column = "Line.Number"'))
                report["remap"] = hashes({"catalog": catalog})
            pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog))
            ctx = (image_gateway(image, cid, folder, tds, pg, login, cert, catalog)
                   if image else g4.gateway(cert, pg, tds, login, binary=binary))
            with ctx as service:
                if not image:
                    service.get("/ready")
                client = (service[1] if image else service.client) | {"TZ": "UTC"}
                for mode, values in previous(cid, client, small).items():
                    results[mode].extend(values)
                if data["cases"] and not small:
                    before = None if image else service.metric("queries_started_total")
                    for mode, values in relational(cid, client, data, folder/"inputs.json", args.format3).items():
                        results[mode].extend(values)
                    if not image:
                        delta = service.metric("queries_started_total") - before
                        require(delta == (0 if args.format3 else len(data["cases"]) * 3), "unexpected executions")
                if not image:
                    service.get("/ready")
                g4.connections(cid, 0, seconds=5)
    report["reads"] = sum(len(v) for v in results.values())
    require(report["reads"] == 180 + 3 * len(data["cases"]), "incomplete matrix")
    report["finished"] = g93.utc()
    require(report["sha256"] == hashes(files), "inputs changed during replay")
    report.update(sessions_after=0)
    save(args.out, report)
    print("PASS G9.4", report["reads"], "observations, format", report["format"], "stage", args.stage)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--stage", type=int, choices=range(5), default=4)
    parser.add_argument("--format3", action="store_true")
    parser.add_argument("--remap", action="store_true")
    parser.add_argument("--base", action="store_true")
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--binary", type=Path)
    source.add_argument("--image")
    run(parser.parse_args())
