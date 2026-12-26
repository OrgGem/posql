#!/usr/bin/env python3
"""Typed, read-only G9.3 acceptance. Only the disposable TLS lab is used."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import subprocess as sp
import tempfile
import tomllib

import fixture93 as fx
import g91
import g92
from g91 import CLIENT, ROOT, g4, g7_lab, hashes, require, save
from images import get_health, image_gateway
from smoke import admin, docker, lab_env, postgres

TEDIOUS = g91.TEDIOUS.with_name("g93.mjs")
G92_HASH = "dedbb8cded69cc97fd5029bdd09f6dcce0a603461dc7f75d50d10c9bcb9c08c2"
STEPS = ((), ("R07", "R11", "R12"), ("R08",), ("R09",), ("R10",), ("R13", "R14"))
ENDS = (0, 305, 306, 308, 310, 313)
PARAMETERS = {
    "R07": ["BigInt"], "R08": ["Decimal", "Bit"], "R09": ["Date", "DateTime2"],
    "R10": ["VarBinary", "UniqueIdentifier"], "R11": ["Int", "Int", "Int", "TinyInt"],
    "R12": ["SmallInt", "Int"], "R13": ["NVarChar"], "R14": ["Real", "Float"]
}


def utc():
    return datetime.now(timezone.utc).isoformat()


def stage(folder, catalog, step):
    if step is None:
        return catalog, fx.CASES
    doc = catalog.read_text()
    head, products = doc.rsplit("[[tables]]", 1)
    require(tomllib.loads(doc)["tables"][-1]["id"] == 30, "expected final Products table")
    if step:
        allowed = [line for line in products.splitlines()
                   if "  { id =" not in line or int(line.split()[3].rstrip(",")) <= ENDS[step]]
        head += "[[tables]]" + "\n".join(allowed) + "\n"
    reduced = folder / "partial.toml"
    reduced.write_text(head)
    data = fx.inventory()
    codes = sum(STEPS[:step + 1], ())
    data["cases"] = [row for row in data["cases"] if row["id"][:3] in codes]
    selected = folder / "partial.json"
    selected.write_text(json.dumps(data))
    return reduced, selected


def check_command(row, mode, op):
    shape = row["command"]
    require([p["type"] for p in shape["types"]] == PARAMETERS[op], "unexpected parameter types " + op)
    sql = " ".join(shape["sql"].upper().split())
    require("PRODUCTS" in sql and "ORDER BY" in sql and "WHERE" in sql, "missing server operation")
    for token in {"R10": ["COALESCE("], "R11": [" IN (", " OR ", " IS NULL"],
                  "R12": ["CAST(", " AS BIGINT", "COALESCE(", "CASE WHEN", "ELSE 0"]}.get(op, []):
        require(token in sql, f"{mode} missing SQL expression {op} {token}")
    for p in shape["types"]:
        expected = {"NVarChar": (80, 0, 0), "Decimal": (0, 12, 2),
                    "DateTime2": (0, 0, 3), "VarBinary": (16, 0, 0)}.get(p["type"])
        if expected:
            require((p["size"], p["precision"], p["scale"]) == expected, "metadata " + op)


def typed(cid, client, cases, baseline=False):
    data = json.loads(cases.read_text())
    results = {}
    for mode in g92.CLIENTS:
        command = (["node", TEDIOUS, cases, "baseline" if baseline else "matrix"] if mode == "tedious"
                   else ["dotnet", CLIENT, "g93", ("baseline-" if baseline else "") + mode, cases])
        results[mode] = reads = g92.execute(cid, client, command)
        for row, expected in zip(reads, data["cases"], strict=True):
            require(row["id"] == expected["id"], "case order")
            if mode != "tedious":
                check_command(row, mode, row["id"][:3])
            if baseline:
                require(row["error"] == 50001, "expected format 2 rejection")
            else:
                require(row["metadata"] and row["verifiedRows"] == len(expected["rows"]), "row count")
        print(mode, len(reads), "rejected on format 2" if baseline else "typed reads verified", flush=True)
    return results


def run(args):
    fx.inventory()
    require(not args.out.exists(), "choose a new report file")
    files = g92.FILES | dict(harness93=Path(__file__), products=fx.DDL, fixture=Path(fx.__file__),
                             tedious93=TEDIOUS, cases93=fx.CASES, catalog93=args.catalog,
                             ef93=CLIENT.parents[3]/"ProductReads.cs", program=CLIENT.parents[3]/"Program.cs")
    image = None
    if args.image:
        files.pop("gateway")
        image = docker("image", "inspect", "--format", "{{.Id}}", args.image)
    else:
        files["gateway"] = args.baseline or args.binary or g91.GATEWAY
    report = dict(started_utc=utc(), image=image, sha256=hashes(files), step=args.step,
                  revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  dirty=bool(sp.check_output(["git", "status", "--porcelain"], cwd=ROOT)),
                  format=2 if args.baseline else 3)
    with tempfile.TemporaryDirectory() as tmp, postgres(publish_tds=bool(image)) as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        report["postgres"] = admin(cid, "SHOW server_version")
        g91.declare_schema(cid)
        fx.products(cid)
        catalog, cases = stage(folder, args.catalog, args.step)
        if args.remap:
            admin(cid, 'ALTER TABLE public.products RENAME TO "Product.Items"; '
                       'ALTER TABLE public."Product.Items" RENAME sku TO "Mixed SKU"')
            text = catalog.read_text().replace('["public", "products"]', '["public", "Product.Items"]')
            catalog = folder / "alternative.toml"
            catalog.write_text(text.replace('column = "sku"', 'column = "Mixed SKU"'))
            report["remapped"] = ["Product.Items", "Mixed SKU"]
        report["stage_hashes"] = hashes({"catalog": catalog, "cases": cases})
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog), POSQL_PROFILE="1")
        if args.baseline:
            require(report["sha256"]["gateway"] == G92_HASH, "expected exact G9.2 gateway")
            settings = lab_env() | pg | tds | login | dict(POSQL_MODE="staging", POSQL_BIND=g4.HOST, POSQL_PORT="0")
            old = sp.run([args.baseline], env=settings, capture_output=True, timeout=12)
            require(old.returncode != 0 and not old.stdout, "old binary accepted format 3")
            report["rejected_format3"] = True
            pg["POSQL_CATALOG_FILE"] = str(g92.CATALOG)
        context = (image_gateway(image, cid, folder, tds, pg, login, cert, catalog) if image
                   else g4.gateway(cert, pg, tds, login, binary=files["gateway"]))
        with context as service:
            client = service[1] if image else service.client
            if not image:
                service.get("/ready")
            results = g92.matrix(cid, client, g92.inventory())
            if args.step != 0:
                new = typed(cid, client | {"TZ": "UTC"}, cases, bool(args.baseline))
                for mode in g92.CLIENTS:
                    results[mode].extend(new[mode])
            report["clients"] = results
            if args.step is None and not args.baseline:
                before = None if image else service.metric("queries_started_total")
                [report["guards"]] = g92.execute(cid, client | {"TZ": "UTC"}, ["node", TEDIOUS, cases, "guards"])
                if not image:
                    # 2 raw reads, 3 predicate checks, 1 CASE and 13 typed NULLs.
                    started = service.metric("queries_started_total") - before
                    require(started == 19, "rejected statements reached the executor")
                    report["guard_executions"] = int(started)
                admin(cid, "ALTER ROLE posql_reader SET timezone = 'Asia/Ho_Chi_Minh'")
                civil = client | {"TZ": "Asia/Ho_Chi_Minh", "POSQL_LAB_CIVIL_CLOCK": "1"}
                [civil_guards] = g92.execute(cid, civil, ["node", TEDIOUS, cases, "guards"])
                require(civil_guards == report["guards"], "civil-clock result or metadata changed")
                report["civil_guards"] = civil_guards
                other = typed(cid, civil, cases)
                require(all(results[m][28:] == other[m] for m in g92.CLIENTS), "time zone drift")
                report["tedious_use_utc"] = {"UTC": True, "Asia/Ho_Chi_Minh": False}
            if image:
                get_health(cid, "/ready", 200)
                docker("stop", "--time", "15", service[0])
                require(docker("inspect", "-f", "{{.State.ExitCode}}", service[0]) == "0", "image shutdown")
            else:
                service.get("/ready")
        g4.connections(cid, 0, seconds=5)
    require(report["sha256"] == hashes(files), "changed inputs")
    expected = 28 if args.baseline else (60 if args.step is None else 28 + 4 * len(sum(STEPS[:args.step+1], ())))
    for reads in results.values():
        require(sum("error" not in row for row in reads) == expected, "unexpected total")
    report.update(combinations=(6 + (expected-28)//4)*3, variants=expected*3, sessions_after=0, finished_utc=utc())
    save(args.out, report)
    print("PASS", report["combinations"], "combinations", report["variants"], "variants")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    target = parser.add_mutually_exclusive_group()
    target.add_argument("--image")
    target.add_argument("--baseline", type=Path)
    target.add_argument("--binary", type=Path)
    parser.add_argument("--catalog", type=Path, default=fx.CATALOG)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--remap", action="store_true", help="repeat against alternate physical names")
    parser.add_argument("--step", type=int, choices=range(len(STEPS)))
    args = parser.parse_args()
    if args.remap and (args.baseline or args.image or args.step is not None):
        parser.error("remapping requires a full local format 3 run")
    if args.step is not None and (args.baseline or args.image):
        parser.error("steps use a local format 3 binary")
    run(args)
