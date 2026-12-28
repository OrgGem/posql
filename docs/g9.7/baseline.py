#!/usr/bin/env python3
"""Measure G9.6 EF coverage over TLS on the disposable seven-table fixture only."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import runpy
import select
import shutil
import subprocess as sp
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ORM = HERE.parents[1] / "tests/clients/orm"
sys.path.insert(0, str(ORM))
import fixture95
from g91 import g4, g7_lab, require
from smoke import admin, lab_env, postgres

CATALOG = fixture95.CATALOG.with_name("lab-v6.toml")
GATEWAY = "886f10f4a4607d20cae90280d54db5448d52c3dea535b8f1ea8964a0b67469d6"


def inventory():
    # Other planning milestones have a module named recheck. Load this file by path.
    cases = runpy.run_path(str(HERE / "recheck.py"))["inventory"]()
    reference = (HERE / "compiler-v6.jsonl").read_text().splitlines()
    compiled = []
    for case, line in zip(cases, reference, strict=True):
        item = json.loads(line)
        require(case["id"] == item["id"], "out-of-order compiler baseline")
        passed = item["v6"]["compiled"]
        require(type(passed) is bool, "invalid compiler status")
        if passed:
            compiled.append(item["id"])
    require(len(compiled) == 18, "unexpected G9.6 coverage")
    return cases, compiled


def build(folder):
    for name in ("PoSQL.Orm.csproj", "packages.lock.json"):
        shutil.copyfile(ORM / "efcore" / name, folder / name)
    for name in ("cases.json", "commands.jsonl"):
        shutil.copyfile(HERE / name, folder / name)
    shutil.copyfile(HERE / "linq.cs", folder / "Program.cs")
    (folder / "offline").mkdir()
    sp.run(["dotnet", "restore", "--locked-mode", "--source", "offline", "-p:NuGetAudit=false"],
           cwd=folder, env=lab_env(), check=True)
    sp.run(["dotnet", "build", "-c", "Release", "--no-restore"],
           cwd=folder, env=lab_env(), check=True)
    return folder / "bin/Release/net10.0/PoSQL.Orm.dll"


def rows(item):
    result = item["result"]
    if item["id"][:3] in ("R46", "R47"):
        return [[result]]
    if item["id"][:3] in ("R53", "R54"):
        result = [] if result is None else [result]
    return [list(record.values()) for record in result]


def observe(dll, folder, service, cases):
    # This lab owns the only client. Read the executor counter between ORM calls.
    count = service.metric("queries_started_total")
    passed = []
    with sp.Popen(["dotnet", dll, "--lab"], cwd=folder, text=True, stdin=sp.PIPE,
                  stdout=sp.PIPE, stderr=sp.DEVNULL,
                  env=lab_env() | service.client | {"TZ": "UTC"}) as probe:
        try:
            for case in cases:
                key = case["id"]
                ready, _, _ = select.select([probe.stdout], [], [], 30)
                require(ready, f"EF timeout at {key}")
                line = probe.stdout.readline()
                require(line, f"EF lab client failed at {key}")
                item = json.loads(line)
                require(item["id"] == key, f"wrong case at {key}")
                if "error" in item:
                    require(item == {"id": key, "error": 50001}, f"unexpected rejection {key}")
                else:
                    require(json.dumps(rows(item)) == json.dumps(case["rows"]), f"wrong result {key}")
                    count += 1
                    passed.append(key)
                require(service.metric("queries_started_total") == count, f"wrong PG delta at {key}")
                print(key, file=probe.stdin, flush=True)
            probe.stdin.close()
            require(probe.wait(timeout=15) == 0 and not probe.stdout.read(), "unexpected EF exit")
        finally:
            if probe.poll() is None:
                probe.kill()
    return passed


def run(binary):
    require(sha256(binary.read_bytes()).hexdigest() == GATEWAY, "expected G9.6 release b33ee2c")
    cases, compiled = inventory()
    with tempfile.TemporaryDirectory() as path:
        folder = Path(path)
        dll = build(folder)
        with postgres() as (cid, pg):
            pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
            require(admin(cid, "SHOW server_version_num") == "170012", "expected PostgreSQL 17.12")
            fixture95.install(cid)
            pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(CATALOG))
            with g4.gateway(cert, pg, tds, login, binary=binary) as service:
                service.get("/ready")
                start = service.metric("queries_started_total")
                passed = observe(dll, folder, service, cases)
                require(passed == compiled, "EF/TDS results differ from the pinned G9.6 compiler")
                g4.connections(cid, 0, seconds=5)
                require(service.metric("queries_started_total") - start == len(passed),
                        "rejected queries should not start the PG executor")
                service.get("/ready")
    print("G9.6 EF matched", len(passed), "of 48,", 48 - len(passed), "rejected 50001")
    print("Matched cases", ", ".join(passed))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    run(parser.parse_args().binary.resolve())
