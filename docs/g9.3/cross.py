#!/usr/bin/env python3
"""Observe BASE, MAP, EXPR and LIMIT independently on frozen release binaries.

Run from the clean candidate checkout. Uses synthetic SQLBatch requests via
Tedious and the disposable TLS lab. Only the named report persists.
"""
import argparse
from pathlib import Path
import subprocess as sp
import sys
import tempfile

ROOT = Path.cwd()
sys.path.insert(0, str(ROOT / "tests/clients/orm"))
import g93 as lab
from g93 import admin, fx, g4, g7_lab, g91, g92, hashes, lab_env, postgres, require, save

CLIENT = Path(__file__).with_suffix(".mjs")
GATEWAY = ROOT / "target/release/posql-server"


def clean_revision():
    require(not sp.check_output(["git", "status", "--porcelain"]), "dirty candidate")
    return sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip()


def batch(cid, service, mode, expected):
    counters = ["started", "rejected", "failed"]

    def metrics():
        return [int(service.metric(f"queries_{key}_total")) for key in counters]

    before = metrics()
    [cases] = g92.execute(cid, service.client | {"TZ": "UTC"}, ["node", CLIENT, mode])
    observed = [n - m for m, n in zip(before, metrics(), strict=True)]
    require(observed == expected and len(cases) == sum(expected[:2]), f"{mode} counters {observed}")
    require(sum(r.get("error") == 50001 for r in cases.values()) == expected[1]
            and sum(r.get("error") == 50002 for r in cases.values()) == expected[2], "TDS/metric mismatch")
    service.get("/ready")
    print("PASS", mode, len(cases), "SQLBatch", dict(zip(counters, observed)), flush=True)
    return dict(cases=cases, metrics=dict(zip(counters, observed)))


def refuse(pg, tds, login, reason):
    env = lab_env() | pg | tds | login | dict(POSQL_MODE="staging", POSQL_BIND=g4.HOST,
                                            POSQL_PORT="0", POSQL_HEALTH_PORT="0")
    result = sp.run([GATEWAY], env=env, text=True, capture_output=True, timeout=15)
    require(result.returncode > 0 and not result.stdout and reason in result.stderr,
            "expected startup refusal: " + reason)
    return dict(exit_code=result.returncode, published=False, reason=reason)


def catalog_checks(pg, tds, login, folder):
    original = fx.CATALOG.read_text()
    path = folder / "invalid.toml"
    settings = pg | dict(POSQL_CATALOG_FILE=str(path))
    report = {}
    for case, old, new in [
        ("unknown_format", "format = 3", "format = 99"),
        ("duplicate_id", "id = 302", "id = 301"),
        ("precision", "(12,2)", "(39,2)"),
        ("scale", "(12,2)", "(12,13)"),
        ("datetime2", "(3)", "(7)"),
        ("nvarchar", "varchar(80)", "varchar(4001)"),
        ("varbinary", "varbinary(16)", "varbinary(8001)"),
        ("wrong_column", 'column = "sku"', 'column = "sku_absent"'),
        ("wrong_table", '["public", "products"]', '["public", "products_absent"]'),
    ]:
        require(old in original, "missing mutation source " + case)
        path.write_text(original.replace(old, new))
        reason = "Catalog verification failed" if case.startswith("wrong_") else "Invalid catalog"
        report[case] = refuse(settings, tds, login, reason)
        report[case]["catalog_sha256"] = hashes({"file": path})["file"]
    print("PASS", len(report), "invalid catalog startups", flush=True)
    return report


def schema_checks(cid, service, pg, tds, login):
    # Only mutate the ephemeral PostgreSQL, with the same valid file and binary.
    drop = "ALTER TABLE public.products DROP CONSTRAINT products_tier_check"
    add = "ALTER TABLE public.products ADD CONSTRAINT products_tier_check CHECK "
    valid = add + "(tier >= 0 AND tier <= 255)"
    fk = "ALTER TABLE public.customers ADD CONSTRAINT customers_region_id_fkey " \
         "FOREIGN KEY(region_id) REFERENCES public.regions NOT VALID"
    report = {}
    for case, change, repair in [
        ("missing_check", drop, valid),
        ("weaker_check", drop + "; " + add + "(tier >= 0 AND tier <= 256)", drop + "; " + valid),
        ("wrong_column_check", drop + "; " + add + "(product_id >= 0 AND product_id <= 255)",
         drop + "; " + valid),
        ("unvalidated_fk", "ALTER TABLE public.customers DROP CONSTRAINT customers_region_id_fkey; " + fk,
         "ALTER TABLE public.customers VALIDATE CONSTRAINT customers_region_id_fkey"),
    ]:
        admin(cid, change)
        service.get("/ready", 503)
        report[case] = refuse(pg, tds, login, "Catalog verification failed")
        admin(cid, repair)
        service.get("/ready", 200)
        report[case]["ready"] = [503, 200]
    print("PASS", len(report), "invalid physical startups and readiness recovery", flush=True)
    return report


def run(args):
    require(not args.out.exists(), "use a fresh report path")
    inputs = dict(gateway=GATEWAY, observer=Path(__file__), client_script=CLIENT,
                  connection=g92.FILES["connection92"], node_lock=g92.FILES["node_lock"],
                  catalog=fx.CATALOG, catalog92=g92.CATALOG, ddl=fx.DDL, cases=fx.CASES,
                  fixture=Path(fx.__file__), runner=Path(lab.__file__), schema=Path(g91.__file__),
                  driver=Path(g92.__file__))
    old = {"baseline": args.baseline}
    require(hashes(old)["baseline"] == lab.G92_HASH, "expected G9.2 binary")
    report = dict(revision=clean_revision(), dirty=False, sha256=hashes(inputs),
                  baseline_sha256=lab.G92_HASH, started_utc=lab.utc(), transport="Tedious SQLBatch",
                  base={}, mapping={}, expressions={})
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        report["postgres"] = admin(cid, "SHOW server_version")
        g91.declare_schema(cid)
        fx.products(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(g92.CATALOG))
        for key, binary in [("g92_format2", args.baseline), ("g93_format2", GATEWAY)]:
            with g4.gateway(cert, pg, tds, login, binary=binary) as service:
                service.get("/ready")
                report["base"][key] = batch(cid, service, "old", [2, 12, 0])
        pg["POSQL_CATALOG_FILE"] = str(fx.CATALOG)
        report["mapping"]["catalog"] = catalog_checks(pg, tds, login, folder)
        with g4.gateway(cert, pg, tds, login, binary=GATEWAY) as service:
            service.get("/ready")
            report["mapping"]["physical"] = schema_checks(cid, service, pg, tds, login)
            report["base"]["g93_format3"] = batch(cid, service, "current", [14, 0, 0])
            report["limits"] = batch(cid, service, "limits", [8, 7, 0])
            report["expressions"]["truth_and_guards"] = batch(cid, service, "expressions", [17, 8, 0])
            for mode in ["underflow", "overflow"]:
                report["expressions"][mode] = batch(cid, service, mode, [1, 0, 1])
        g4.connections(cid, 0, seconds=5)
    require(report["revision"] == clean_revision() and report["sha256"] == hashes(inputs)
            and hashes(old)["baseline"] == lab.G92_HASH, "inputs changed")
    report.update(sessions_after=0, finished_utc=lab.utc())
    save(args.out, report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
