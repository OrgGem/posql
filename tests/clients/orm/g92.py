#!/usr/bin/env python3
"""G9.2 matrix. The gateway under test gets only the synthetic lab credentials."""
import argparse
import json
from pathlib import Path
import subprocess as sp
import tempfile

import g91
from g91 import CLIENT, ROOT, g4, g7_lab, hashes, require, save
from images import get_health, image_gateway
from smoke import admin, docker, lab_env, postgres

CASES = ROOT / "docs/g9.2/cases.json"
CATALOG = g91.CATALOG.with_name("lab-v2.toml")
TEDIOUS = g91.TEDIOUS.with_name("g92.mjs")
FILES = g91.FILES | dict(cases92=CASES, catalog92=CATALOG, tedious92=TEDIOUS, connection92=TEDIOUS.with_name("connection92.mjs"),
                         harness92=Path(__file__),
                         image_runner=Path(__file__).with_name("images.py"))
BASELINE = "134de1bd880e07b1c4694bc617598a68e4af400dcd8cee38a1a324e515e5b02b"
CLIENTS = ("linq", "dapper", "tedious")


def inventory():
    data = json.loads(CASES.read_text())
    require(hashes({"cases": CASES})["cases"] == "1cd99b3894df255457fac71b0abcf4e7c2714cf1bda6225a1e68e181cc5b1287"
            and hashes({"old": g91.CASES})["old"] == data["existing"]["sha256"], "case inventory changed")
    ids = [f"R{code:02d}.{i:02d}" for code, n in [(4, 10), (5, 4), (6, 4)] for i in range(1, n + 1)]
    require(list(CLIENTS) == data["clients"] and ids == [r["id"] for r in data["cases"]], "unexpected cases")
    return data


def extend_fixture(cid, data):
    # The original three rows and both regions were created by g91.declare_schema.
    admin(cid, """
        INSERT INTO public.customers(customer_id,customer_name,region_id) VALUES
        (4,'Huế ',10),(5,'huế',10),(6,'Hue',20),(7,'',NULL),
        (8,repeat('😀',25),10),(9,'Hue' || chr(770) || chr(769),NULL);
    """)
    for name, fields in (("customers", "customer_id,customer_name,region_id"),
                         ("regions", "region_id,region_code,is_active")):
        sql = f"SELECT json_agg(json_build_array({fields}) ORDER BY {fields.split(',')[0]}) FROM public.{name}"
        require(json.loads(admin(cid, sql)) == data["fixture"][name.title()]["rows"], f"wrong {name} fixture")


def execute(cid, client, cmd):
    output = sp.check_output(cmd, text=True, env=lab_env() | client, timeout=75)
    g4.connections(cid, 0, seconds=5)
    return [json.loads(line) for line in output.splitlines()]


def matrix(cid, client, data, baseline=False):
    results = {}
    previous = json.loads(g91.CASES.read_text())
    for mode in CLIENTS:
        cmd = ["node", g91.TEDIOUS, "baseline91" if baseline else "current"] if mode == "tedious" else g91.dotnet(mode)
        reads = execute(cid, client, cmd)
        require(len(reads) == 10 + (mode == "tedious"), "missing R01–R03")
        for row, expected in zip(reads[:10], previous, strict=True):
            require(row["code"] == expected["code"] and row["args"] == expected["args"]
                    and row["metadata"] and row["verifiedRows"] == len(expected["rows"]), "R01–R03 mismatch")
        if mode == "tedious":
            require(reads[10]["code"] == "Regions" and reads[10]["metadata"], "missing Regions")
        results[mode] = reads[:10]
    extend_fixture(cid, data)
    for mode in CLIENTS:
        cmd = (["node", TEDIOUS, CASES, "baseline" if baseline else "matrix"] if mode == "tedious"
               else ["dotnet", CLIENT, "g92", ("baseline-" if baseline else "") + mode, CASES])
        reads = execute(cid, client, cmd)
        for row, expected in zip(reads, data["cases"], strict=True):
            require(row["id"] == expected["id"], "case order")
            if mode == "linq":
                require(row["command"] and len(row["command"]["types"]) == len(expected["args"]),
                        "missing or unexpected LINQ parameters")
            if baseline:
                require(row.get("error") == 50001, "unrecognized baseline outcome")
            else:
                require(row["metadata"] and row["verifiedRows"] == len(expected["rows"]), "R04–R06 mismatch")
        results[mode].extend(reads)
        print(mode, "R01–R03 10/10", "R04–R06 rejected 18/18" if baseline else "R04–R06 18/18")
    return results


def run(args):
    data = inventory()
    require(not args.out.exists(), "choose a fresh report path")
    files = FILES.copy()
    image = None
    if args.image:
        image = docker("image", "inspect", "--format", "{{.Id}}", args.image)
        files.pop("gateway")
    if args.baseline:
        files["gateway"] = args.baseline.resolve()
        require(hashes(files)["gateway"] == BASELINE, "expected G9.1 gateway")
    report = dict(sha256=hashes(files), image=image, format=1 if args.baseline else 2,
                  revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True, cwd=ROOT).strip(),
                  dirty=bool(sp.check_output(["git", "status", "--porcelain"], cwd=ROOT)))
    with tempfile.TemporaryDirectory() as tmp, postgres(publish_tds=bool(image)) as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        g91.declare_schema(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(CATALOG), POSQL_PROFILE="1")
        if args.baseline:
            env = lab_env() | pg | tds | login | dict(POSQL_MODE="staging", POSQL_BIND=g4.HOST, POSQL_PORT="0")
            old = sp.run([files["gateway"]], env=env, timeout=10, capture_output=True)
            require(old.returncode != 0 and not old.stdout, "old server accepted format 2")
            report["rejected_format2"] = True
            pg["POSQL_CATALOG_FILE"] = str(g91.CATALOG)
        context = (image_gateway(image, cid, folder, tds, pg, login, cert, CATALOG) if image
                   else g4.gateway(cert, pg, tds, login, binary=files["gateway"]))
        with context as service:
            client = service[1] if image else service.client
            if not image:
                service.get("/ready")
            report["clients"] = matrix(cid, client, data, bool(args.baseline))
            if not args.baseline:
                [guards] = execute(cid, client, ["node", TEDIOUS, CASES, "guards"])
                require(guards == dict(guarded=12, text=6, mixed=True, recovered=True), "missing guard checks")
                report["guards"] = guards
            if image:
                get_health(cid, service[0], "/ready", 200)
                docker("stop", "--time", "15", service[0])
                require(docker("inspect", "-f", "{{.State.ExitCode}}", service[0]) == "0", "image shutdown")
            else:
                service.get("/ready")
        g4.connections(cid, 0, seconds=5)
    require(report["sha256"] == hashes(files), "inputs changed during run")
    report.update(variants=sum("error" not in r for rows in report["clients"].values() for r in rows),
                  combinations=9 if args.baseline else 18, sessions_after=0)
    require(report["variants"] == (30 if args.baseline else 84), "wrong case count")
    save(args.out, report)
    print("PASS", report["variants"], "/ 84 verified", image or report["sha256"]["gateway"][:12])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    target = parser.add_mutually_exclusive_group()
    target.add_argument("--image")
    target.add_argument("--baseline", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
