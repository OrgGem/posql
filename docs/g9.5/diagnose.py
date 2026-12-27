#!/usr/bin/env python3
"""Observe the two legacy queries on v5. These samples are outside BENCH-95."""
import argparse
import json
from pathlib import Path
import sys
import tempfile
import tomllib

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "tests/clients/orm"))
import diagnose94 as probe
import fixture95 as fixture
from g91 import g4, g7_lab, hashes, require, save
from smoke import admin, postgres

STEPS = HERE.parent / "evidence/g9/7aa2d04/g9.5/steps.json"


def run(binaries):
    steps = json.loads(STEPS.read_text())
    schedule = tomllib.loads((HERE / "bench.toml").read_text())
    for stage, path in binaries.items():
        require(hashes({"binary": path})["binary"] == steps[stage]["binary"], f"wrong binary for {stage}")
    result = dict(sha256=hashes(binaries | {"catalog": fixture.CATALOG, "observer": Path(__file__)}),
                  orders=10_000, client="tedious", format=5, diagnostic_only=True, tls=True,
                  sessions=1, gateway={})
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fixture.install(cid, orders=result["orders"])
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PG 17.12")
        inputs = {}
        for code in ("R16v5", "R17v5"):
            item = dict(code=code, orders=result["orders"]) | schedule["cases"][code]
            inputs[code] = json.loads(probe.lab.expected(cid, folder, item).read_text())
        settings = pg | dict(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(fixture.CATALOG),
                             POSQL_PROFILE="1")
        for stage, path in binaries.items():
            g4.connections(cid, 0)
            with g4.gateway(cert, settings, tds, login, binary=path) as service:
                result["gateway"][stage] = probe.profile(cid, service, folder, 5, inputs)
            g4.connections(cid, 0)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("s0", "s4", "s6", "out"):
        parser.add_argument("--" + key, type=Path, required=True)
    args = parser.parse_args()
    require(not args.out.exists(), "choose a new output path")
    save(args.out, run(dict(S0=args.s0, S4=args.s4, S6=args.s6)))
    print("PASS v5 R16/R17 diagnostics across S0, S4, S6")
