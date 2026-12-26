#!/usr/bin/env python3
"""EXT-95. Restart the same binary with a seventh table, a new FK and quoted mappings."""
import argparse
import json
from pathlib import Path
import subprocess as sp
import tempfile

import fixture94
import fixture95 as fx
import g92
import g94
import g95
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, postgres

BATCH = g95.TEDIOUS.with_name("batch95.mjs")
CTES = fx.CASES.with_name("cte.sql")
APPEND = fx.CASES.with_name("shipment.toml")


def matrix(cid, client, folder, small, extended):
    results = g94.previous(cid, client, small)
    extra = {}
    if not small:
        inputs = folder / "inputs.json"
        data = fx.inventory()
        if not extended:
            data["cases"] = data["cases"][:24]  # Through R32 only
        for group in [g94.relational(cid, client, fixture94.inventory(), inputs, False),
                      g95.scoped(cid, client, data, inputs, False)]:
            for mode in g92.CLIENTS:
                results[mode].extend(group[mode])
        if extended:
            extra = g95.scoped(cid, client, g95.ctes(), inputs, False, cte=True)
    return dict(matrix=sum(map(len, results.values())), cte=sum(map(len, extra.values())),
                clients=results, cte_clients=extra)


def joins(reject):
    rows = [[order, shipment] for shipment, order, _ in fx.inventory()["fixture"]["Shipments"]["rows"]]
    for direction, source in (
        ("forward", "dbo.Orders o INNER JOIN dbo.Shipments s ON s.OrderId=o.Id"),
        ("reverse", "dbo.Shipments s INNER JOIN dbo.Orders o ON o.Id=s.OrderId"),
    ):
        yield dict(id=direction, columns=["OrderId", "ShipmentId"], rows=rows, reject=reject,
                   sql="SELECT o.Id AS OrderId, s.Id AS ShipmentId FROM " + source + " ORDER BY s.Id")


def scoped_reads(logical=False):
    # Each query uses its own integer literals, including the two SQLBatch CTEs.
    table, key, day = (("Dispatches", "OrderRef", "ArrivalDay") if logical
                       else ("Shipments", "OrderId", "DeliveredDay"))
    sql = {
        "R33": f"SELECT o.Id AS OrderId FROM dbo.Orders o WHERE EXISTS (SELECT 1 FROM dbo.{table} s "
               f"WHERE s.{key}=o.Id AND s.{day}<=@n) ORDER BY o.Id",
        "R34": f"SELECT o.Id AS OrderId,(SELECT MAX(s.{day}) FROM dbo.{table} s "
               f"WHERE s.{key}=o.Id) AS LastDay FROM dbo.Orders o WHERE o.Id<=@n ORDER BY o.Id",
    }
    cases = fx.inventory()["cases"][-8:]
    if not logical:
        for block in CTES.read_text().strip().split("\n\n"):
            label, body = block.split("\n", 1)
            sql[label.removeprefix("-- ")] = body
        cases += g95.ctes()["cases"]
    for case in cases:
        code = case["id"].split(".")[0]
        columns = ["OrderId"]
        if code != "R33":
            columns.append("DeliveredCount?" if code == "T2" else "LastDay?")
        yield dict(id=case["id"], sql=sql[code].replace("@n", str(case["args"][0])),
                   columns=columns, rows=case["rows"])


def batch(cid, service, folder, requests):
    inputs = folder / "batch.json"
    save(inputs, requests)
    before = service.metric("queries_started_total")
    reads = g92.execute(cid, service.client, ["node", BATCH, inputs])
    for req, read in zip(requests, reads, strict=True):
        expected = 50001 if req.get("reject") else None
        require(read["id"] == req["id"] and read["error"] == expected, "unexpected batch result")
    count = sum(not req.get("reject") for req in requests)
    require(service.metric("queries_started_total") - before == count, "unexpected PG request count")
    return reads


def run(args):
    require(not args.out.exists(), "use a fresh report path")
    files = g92.FILES | dict(gateway=args.binary.resolve(), observer=Path(__file__), batch=BATCH,
                             catalog94=fixture94.CATALOG, catalog95=fx.CATALOG, fixture95=Path(fx.__file__),
                             runner95=Path(g95.__file__), shipments=fx.DDL, cases95=fx.CASES, ctes=CTES,
                             append=APPEND, tedious94=g94.TEDIOUS, tedious95=g95.TEDIOUS)
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  sha256=hashes(files), six=[], seven=[], additional={})
    six = fixture94.CATALOG.read_text().replace("format = 4", "format = 5")
    appendix = APPEND.read_text()
    seven = six + "\n" + appendix
    require(fx.CATALOG.read_text() == six + "\n[[tables]]" + appendix.split("[[tables]]", 1)[1],
            "different seventh-table definitions")

    for small in (True, False):
        with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
            folder = Path(tmp)
            pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
            catalog = folder / "runtime.toml"
            pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog))
            fixture94.install(cid, small=small)
            require(admin(cid, "SELECT to_regclass('public.shipments') IS NULL") == "t", "unexpected table")

            def restart(label, text, requests, *, replay=False):
                catalog.write_text(text)
                require(hashes({"gateway": files["gateway"]})["gateway"] == report["sha256"]["gateway"],
                        "changed executable between restarts")
                with g4.gateway(cert, pg, tds, login, binary=files["gateway"]) as service:
                    service.get("/ready")
                    if replay:
                        results = matrix(cid, service.client | {"TZ": "UTC"}, folder, small, label == "seven")
                        report[label].append(results)
                    if requests:
                        report["additional"][label] = dict(sha256=hashes({"catalog": catalog}),
                                                           reads=batch(cid, service, folder, requests))
                    service.get("/ready")
                    g4.connections(cid, 0, seconds=5)
                    service.process.terminate()
                    require(service.process.wait(timeout=12) == 0, "unclean exit")
                print("PASS EXT-95", label, "small" if small else "large")

            direct = dict(id="mapped", sql="SELECT Id FROM dbo.Shipments ORDER BY Id",
                          columns=["Id"], rows=[[201], [202], [203], [204], [205]])
            restart("six", six, [direct | dict(reject=True), *joins(True)] if not small else [], replay=True)
            fx.extend(cid, small=small)
            restart("seven", seven, [] if small else [*joins(False), *scoped_reads()], replay=True)
            if small:
                continue
            # The table and physical FK still exist. Remove only the catalog edge.
            no_edge = [req | dict(reject=True) for req in scoped_reads() if req["id"].startswith("R")]
            restart("unlinked", seven.rsplit("[[joins]]", 1)[0], [*joins(True), *no_edge, direct])
            # Test dots, embedded quotes and spaces as a single identifier component.
            admin(cid, '''ALTER TABLE public.shipments RENAME TO "Ship.""ment Data";
                          ALTER TABLE public."Ship.""ment Data" RENAME COLUMN delivered_day TO "Day."" At";''')
            quoted = appendix.replace('"shipments"', json.dumps('Ship."ment Data'))
            quoted = quoted.replace('"delivered_day"', json.dumps('Day." At'))
            restart("quoted", six + "\n" + quoted, [*joins(False), *scoped_reads()])
            renamed = (quoted.replace("id = 70\n", "id = 170\n").replace("from = [70,", "from = [170,")
                       .replace("701", "1701").replace("702", "1702").replace("703", "1703")
                       .replace('"Shipments"', '"Dispatches"').replace('"OrderId"', '"OrderRef"')
                       .replace('"DeliveredDay"', '"ArrivalDay"'))
            restart("logical", six + "\n" + renamed, [*joins(True), *scoped_reads(logical=True)])
    for label, expected in [("six", (396, 0)), ("seven", (420, 16))]:
        count = tuple(sum(run[key] for run in report[label]) for key in ("matrix", "cte"))
        require(count == expected, "incomplete extension replay")
    require(report["sha256"] == hashes(files), "changed extension inputs")
    save(args.out, report | dict(sessions_after=0))
    print("PASS EXT-95, six to seven tables with one gateway binary")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
