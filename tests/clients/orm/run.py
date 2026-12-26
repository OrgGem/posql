#!/usr/bin/env python3
"""Report actual client compatibility on synthetic, disposable data. No scores."""
import argparse
from collections import Counter
import json
from pathlib import Path
import subprocess as sp
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1]))

import g4
import g7_lab
import g7_pg
from g5_load import RELEASE, ROOT, fixture, hashes, metrics, require, save
from g8_lab import PROFILES
from smoke import lab_env, postgres

CASES = ["raw-value", "raw-page", "raw-id", "linq-id", "linq-page", "linq-offset",
         "linq-string", "linq-count", "dapper-page", "dapper-id"]


def run(args):
    files = dict(client=args.client.resolve(), gateway=(RELEASE/"posql-server").resolve(),
                 dotnet_lock=args.client.resolve().parents[3]/"packages.lock.json",
                 node=args.node.resolve(), node_lock=args.node.resolve().parent/"package-lock.json")
    if args.catalog:
        from g91 import CATALOG, declare_schema
        files["catalog"] = CATALOG.with_name("lab-v2.toml") if args.format2 else CATALOG
        if args.format3:
            import fixture93 as fx
            files["catalog"] = fx.CATALOG
    report = dict(scored=False, sha256=hashes(files), fixture_rows=10, profiles={},
                  sdk=sp.check_output(["dotnet", "--version"], text=True).strip(),
                  node=sp.check_output(["node", "--version"], text=True).strip(),
                  revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip())
    require(not args.out.exists(), "choose a new report")
    profiles = ("catalog-v1",) if args.catalog else PROFILES
    for profile in profiles:
        with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
            pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
            if profile == "sales-v2":
                g7_pg.fixture(cid)
            fixture(cid, 10)
            if args.catalog:
                declare_schema(cid)
                if args.format3:
                    fx.products(cid)
                pg["POSQL_CATALOG_FILE"] = str(files["catalog"])
            pg["POSQL_SQL_PROFILE"] = profile
            clients = {}
            for label, command, expected in (("dotnet", ["dotnet", files["client"]], CASES),
                                             ("tedious", ["node", files["node"]], ["tedious-page", "tedious-id"])):
                with g4.gateway(cert, pg, tds, login, binary=files["gateway"]) as service:
                    service.get("/ready")
                    raw = sp.check_output(command, text=True, timeout=120, env=lab_env() | service.client)
                    g4.connections(cid, 0, seconds=5)
                    service.get("/ready")
                    rows = [json.loads(line) for line in raw.splitlines()]
                    require([item["label"] for item in rows] == expected, "incomplete client evidence")
                    if label == "dotnet":
                        require(all(item["command"] and item["matched"] == (item["error"] is None)
                                    for item in rows), "missing SQL or invalid status")
                    else:
                        require(all(isinstance(item["startupErrors"], list)
                                    and isinstance(item["queryMatched"], bool)
                                    and (not item["queryMatched"] or
                                         (item["phase"] == "query" and item["error"] is None))
                                    and item["matched"] == (item["queryMatched"] and not item["startupErrors"])
                                    for item in rows), "invalid Tedious status")
                    relevant = ("queries_started", "queries_rejected", "login_failures", "login_read_errors",
                                "prelogin_errors", "tls_errors", "session_io_errors", "session_commands")
                    status = metrics(service.health)
                    clients[label] = dict(cases=rows, sessions_after=0,
                                          counters={k: status["posql_"+k+"_total"] for k in relevant
                                                    if "posql_"+k+"_total" in status})
                    for kind, count in Counter(r["client"] for r in rows).items():
                        passed = sum(r["matched"] for r in rows if r["client"] == kind)
                        print(profile, kind, passed, "/", count, "verified results", flush=True)
            report["profiles"][profile] = clients
    require(hashes(files) == report["sha256"], "binary changed")
    save(args.out, report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--catalog", action="store_true",
                        help="repeat the original G9.0 probes on catalog-v1 only")
    parser.add_argument("--client", type=Path, default=HERE/"efcore/bin/Release/net10.0/PoSQL.Orm.dll")
    parser.add_argument("--node", type=Path, default=HERE/"tedious/probe.mjs")
    formats = parser.add_mutually_exclusive_group()
    formats.add_argument("--format3", action="store_true", help="probe with the format 3 catalog")
    formats.add_argument("--format2", action="store_true", help="same G9.0 probes with the approved format 2 catalog")
    args = parser.parse_args()
    if args.format2 or args.format3:
        args.catalog = True
    run(args)
