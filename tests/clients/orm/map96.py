#!/usr/bin/env python3
"""MAP-96. Validate catalog startup and replay pages with all table and column IDs changed."""
import argparse
from copy import deepcopy
from hashlib import sha256
from pathlib import Path
import re
import subprocess as sp
import tempfile
import tomllib

import extend95
import g96
from g96 import ROOT, fx, g4, g7_lab, g92, hashes, postgres, recheck, require, save
from smoke import admin, lab_env

COUNTERS = ("queries_started", "queries_rejected", "queries_failed", "rows")


def renumber(source):
    # Reverse the order as well as changing the ID range. Never replace a
    # number in a physical type, an identifier, the profile or the role.
    expected = deepcopy(tomllib.loads(source))
    tables = expected["tables"]
    columns = [col for table in tables for col in table["columns"]]
    require((len(tables), len(columns), len(expected["joins"])) == (7, 33, 7),
            "unexpected format 6 inventory")
    mapping = {item["id"]: 10000 - item["id"] for item in tables + columns}
    require(len(mapping) == 40 and mapping.keys().isdisjoint(mapping.values()), "ID collision")
    for item in tables + columns:
        item["id"] = mapping[item["id"]]
    for table in tables:
        table["primary_key"] = [mapping[key] for key in table["primary_key"]]
    for edge in expected["joins"]:
        for side in ("from", "to"):
            edge[side] = [mapping[key] for key in edge[side]]

    def replace(match):
        return str(mapping[int(match[0])])

    result = []
    for line in source.splitlines(keepends=True):
        if line.startswith(("id = ", "  { id = ")):
            line = re.sub(r"(?<=id = )[0-9]+", replace, line, count=1)
        elif line.startswith(("primary_key = ", "from = ", "to = ")):
            line = re.sub(r"[0-9]+", replace, line)
        result.append(line)
    text = "".join(result)
    require(tomllib.loads(text) == expected, "changed non-ID content or missed ID")
    return text


def invalid(source):
    # The wrong FK has valid catalog endpoints, but no matching PG constraint.
    for name, old, new, phase in [
        ("duplicate_id", "id = 703,", "id = 702,", "Invalid catalog"),
        ("missing_pk", "primary_key = [501, 502]", "primary_key = []", "Invalid catalog"),
        ("wrong_fk", "from = [70, 702]", "from = [70, 703]", "Catalog verification failed"),
        ("wrong_role", '"posql_reader"', '"reader_not_mapped"', "Catalog verification failed"),
        # A valid u32 outside the supported range. The next sequential version
        # would start a real listener as soon as that catalog format ships.
        ("format_unknown", "format = 6", "format = 4294967295", "Invalid catalog"),
    ]:
        require(source.count(old) == 1, "cannot apply " + name)
        yield name, source.replace(old, new), phase


def batches():
    # batch95.mjs keeps one TCP session for the entire list. The successful
    # request after each rejection group verifies that the session survived.
    wrapper = "SELECT TOP 1 d.Id FROM (SELECT DISTINCT o.Id FROM dbo.Orders o) d ORDER BY d.Id"
    nested = ("SELECT c.Id AS CustomerId FROM dbo.Customers c WHERE EXISTS ("
              "SELECT 1 FROM dbo.Orders o WHERE o.CustomerId=c.Id AND EXISTS ("
              "SELECT 1 FROM dbo.OrderLines l WHERE l.OrderId=o.Id AND l.Quantity>=2)) ORDER BY c.Id")
    return [
        dict(id="join_alias", columns=["OrderKey", "PositionNo", "Qty"],
             rows=[[103, 1, 3], [101, 2, 2], [106, 1, 2]],
             sql="SELECT TOP (3) h.Id AS OrderKey, d.LineNo AS PositionNo, d.Quantity AS Qty "
                 "FROM dbo.Orders h INNER JOIN dbo.OrderLines d ON d.OrderId=h.Id "
                 "WHERE h.Id<=106 ORDER BY Qty DESC, OrderKey, PositionNo"),
        dict(id="group_alias", columns=["Buyer", "TotalOrders?"], rows=[[1, 2], [2, 2]],
             sql="SELECT TOP (2) x.CustomerId AS Buyer, COUNT(*) AS TotalOrders FROM dbo.Orders x "
                 "GROUP BY x.CustomerId HAVING COUNT(*)>=1 ORDER BY Buyer"),
        dict(id="cte", columns=["OrderId"], rows=[[101], [101], [102], [104], [106]],
             sql="WITH Picks AS (SELECT s.OrderId FROM dbo.Shipments s) "
                 "SELECT p.OrderId FROM Picks p ORDER BY p.OrderId"),
        dict(id="wrapper_missing_output", reject=True,
             sql=wrapper.replace("o.Id FROM", "o.Id,o.CustomerId FROM")),
        dict(id="wrapper", columns=["Id"], rows=[[101]], sql=wrapper),
        dict(id="nested", columns=["CustomerId"], rows=[[1], [2], [4]], sql=nested),
        dict(id="nested_top", reject=True, sql=nested.replace("SELECT ", "SELECT TOP (1) ", 1)),
        dict(id="nested_offset", reject=True, sql=nested + " OFFSET 0 ROWS FETCH NEXT 1 ROW ONLY"),
        dict(id="exists_after_errors", columns=["Buyer"], rows=[[1], [2], [3], [4]],
             sql="SELECT TOP (4) sales.CustomerId AS Buyer FROM dbo.Orders sales "
                 "WHERE EXISTS (SELECT 1 FROM dbo.Shipments s WHERE sales.Id=s.OrderId) ORDER BY sales.Id"),
    ]


def startup(cid, binary, catalog, env, source):
    checks = {}
    for name, text, phase in invalid(source):
        catalog.write_text(text)
        failed = sp.run([binary], env=env, timeout=15, capture_output=True)
        require(failed.returncode == 1 and not failed.stdout and phase.encode() in failed.stderr,
                "unexpected startup outcome for " + name)
        g4.connections(cid, 0, seconds=5)
        checks[name] = dict(error=phase, exit=failed.returncode, listener=False,
                            sha256=sha256(text.encode()).hexdigest())
    return checks


def verify(report):
    source = g96.CATALOG.read_text()
    require(report["catalog_sha256"] == sha256(renumber(source).encode()).hexdigest(),
            "wrong catalog replay")
    expected = {name: dict(error=phase, exit=1, listener=False, sha256=sha256(text.encode()).hexdigest())
                for name, text, phase in invalid(source)}
    require(report["startup"] == expected, "missing startup checks")
    require(report["reads"] == 96 and report["sessions_after"] == 0
            and set(report["clients"]) == set(g92.CLIENTS), "missing clients or leaked reader")
    data = recheck.inventory()
    for mode, reads in report["clients"].items():
        for read, case in zip(reads, data["cases"], strict=True):
            binds = g96.binds(case, data["queries"][case["id"][:3]], mode)
            require(read["id"] == case["id"] and read["binds"] == binds and read["metadata"] is True
                    and read["verifiedRows"] == len(case["rows"])
                    and read["digest"] == g96.digest(case["rows"]), "wrong page after ID change")
    for req, result in zip(batches(), report["batch"], strict=True):
        error = 50001 if req.get("reject") else None
        require(result == dict(id=req["id"], error=error, verifiedRows=len(req.get("rows", []))),
                "unexpected SQLBatch evidence")
    require(report["counters"] == dict(pages=[96, 0, 0, 156], batch=[6, 3, 0, 18]),
            "unexpected starts, rejections, failures or rows")


def run(args):
    require(not args.out.exists(), "use a new report path")
    binary = args.binary.resolve()
    files = g92.FILES | dict(gateway=binary, catalog96=g96.CATALOG, client=g96.CLIENT,
                             tedious96=g96.TEDIOUS, batch=extend95.BATCH,
                             cases96=g96.SPEC / "cases.json", linq=g96.SPEC / "linq.md",
                             fixture=Path(fx.__file__), shipments=fx.DDL, orders=fx.fixture94.DDL,
                             harness96=Path(g96.__file__), batch_helper=Path(extend95.__file__),
                             oracle=Path(recheck.__file__), runner=Path(__file__))
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  sha256=hashes(files), counters={})
    source = g96.CATALOG.read_text()
    data = recheck.inventory()
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fx.install(cid)
        report["postgres"] = admin(cid, "SHOW server_version")
        catalog = folder / "runtime.toml"
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog))
        env = lab_env() | pg | tds | login | dict(POSQL_MODE="staging", POSQL_BIND=g4.HOST,
                                                POSQL_PORT="0", POSQL_HEALTH_PORT="0")
        report["startup"] = startup(cid, binary, catalog, env, source)
        catalog.write_text(renumber(source))
        report["catalog_sha256"] = sha256(catalog.read_bytes()).hexdigest()
        with g4.gateway(cert, pg, tds, login, binary=binary) as service:
            def counters():
                return [int(service.metric(key + "_total")) for key in COUNTERS]

            service.get("/ready")
            before = counters()
            client = service.client | {"TZ": "UTC"}
            report["clients"] = g96.paged(cid, client, data, folder / "pages.json", False)
            report["reads"] = sum(map(len, report["clients"].values()))
            middle = counters()
            report["batch"] = extend95.batch(cid, service, folder, batches())
            after = counters()
            report["counters"] = dict(pages=[m-b for b, m in zip(before, middle, strict=True)],
                                      batch=[a-m for m, a in zip(middle, after, strict=True)])
            service.get("/ready")
            service.process.terminate()
            require(service.process.wait(timeout=12) == 0, "unclean MAP-96 shutdown")
        g4.connections(cid, 0, seconds=5)
        report["sessions_after"] = 0
    require(report["sha256"] == hashes(files), "changed MAP-96 inputs")
    verify(report)
    save(args.out, report)
    print("PASS MAP-96, 5 startup rejections, 96 pages with new IDs and 9 SQLBatch requests")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
