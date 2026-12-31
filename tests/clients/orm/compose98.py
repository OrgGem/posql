#!/usr/bin/env python3
"""COMPOSE-98 and REJ-98. One real Tedious session on a renamed disposable catalog."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess as sp
import tempfile

import fixture95 as fx
import g98
import guards96
import map96
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, monitor, postgres


def alternate():
    text = map96.renumber(g98.CATALOG.read_text())
    for old, new in [("Customers", "Buyers"), ("Orders", "Tickets"), ("OrderLines", "Details"),
                     ("Shipments", "Parcels"), ("Regions", "Areas"), ("customers", "buyers_pg"),
                     ("customer_name", "display_value"), ("orders", "tickets_pg"),
                     ("order_lines", "details_pg"), ("shipments", "parcels_pg"), ("regions", "areas_pg"),
                     ("Name", "DisplayName"), ("LineNo", "ItemNo"), ("DeliveredDay", "Arrival")]:
        require(text.count(f'"{old}"') == 1, f"ambiguous name {old}")
        text = text.replace(f'"{old}"', f'"{new}"')
    return text


DDL = """
ALTER TABLE public.customers RENAME TO buyers_pg;
ALTER TABLE public.buyers_pg RENAME COLUMN customer_name TO display_value;
ALTER TABLE public.orders RENAME TO tickets_pg;
ALTER TABLE public.order_lines RENAME TO details_pg;
ALTER TABLE public.shipments RENAME TO parcels_pg;
ALTER TABLE public.regions RENAME TO areas_pg;
UPDATE public.buyers_pg SET display_value='Mai ' WHERE customer_id=1;
INSERT INTO public.tickets_pg VALUES (301,1,105);
INSERT INTO public.details_pg VALUES (301,7,2,8,12.55), (301,3,2,4,10.00);
INSERT INTO public.parcels_pg VALUES (303,301,NULL), (304,301,12);
"""


def cases():
    checks = []

    def check(key, sql, labels=None, reference=None, params=None):
        require((labels is None) == (reference is None), f"incomplete oracle {key}")
        checks.append((dict(id=key, sql=sql, params=params or []), labels, reference))
        if reference is None:
            check(key + "-recover", "SELECT b.Id FROM dbo.Buyers b WHERE b.Id=1", "Id", [[1]])

    lines = ("SELECT i.Quantity,p.Ticket,i.ItemNo FROM (SELECT t.Id AS Ticket FROM dbo.Tickets t "
             "ORDER BY t.Id DESC OFFSET 0 ROWS FETCH NEXT 4 ROWS ONLY) p LEFT JOIN dbo.Details i "
             "ON p.Ticket=i.OrderId ORDER BY p.Ticket DESC,i.ItemNo DESC")
    check("T98.01", lines, "Quantity? Ticket ItemNo?",
          """SELECT json_build_array(quantity,order_id,line_no) FROM tickets_pg
             LEFT JOIN details_pg USING(order_id) WHERE order_id>=104 ORDER BY order_id DESC,line_no DESC""")
    check("T98.01-fk", lines.replace("i.ItemNo DESC", "i.OrderId DESC"))

    scalar = ("SELECT (SELECT TOP(1) s.Arrival FROM dbo.Parcels s WHERE s.OrderId=t.Id "
              "ORDER BY s.Arrival DESC,s.Id) AS DayValue,t.Id,"
              "(SELECT COUNT(*) FROM dbo.Parcels s WHERE t.Id=s.OrderId) AS SizeValue "
              "FROM dbo.Tickets t ORDER BY t.Id DESC")
    check("T98.02", scalar, "DayValue? Id SizeValue?",
          """SELECT json_build_array(max(delivered_day),order_id,count(shipment_id))
             FROM tickets_pg LEFT JOIN parcels_pg USING(order_id) GROUP BY order_id ORDER BY order_id DESC""")
    check("T98.02-or", scalar.replace("s.OrderId=t.Id", "s.OrderId=t.Id OR s.Id=303"))

    chain = ("SELECT p.Id,p.PreviousOrderId,t.Id FROM dbo.Tickets t LEFT JOIN dbo.Tickets p "
             "ON p.Id=t.PreviousOrderId ORDER BY t.Id DESC")
    check("T98.03", chain, "Id? PreviousOrderId? Id",
          """SELECT json_build_array(previous_order_id,
                 (SELECT previous_order_id FROM tickets_pg x WHERE x.order_id=t.previous_order_id), order_id)
             FROM tickets_pg t ORDER BY order_id DESC""")
    check("T98.03-ambiguous", chain.replace("SELECT p.Id", "SELECT Id"))

    page = ("SELECT f.Arrival,b.K,f.Id FROM (SELECT v.Id AS K FROM dbo.Tickets v ORDER BY v.Id DESC "
            "OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY) b LEFT JOIN "
            "(SELECT v.Id,v.OrderId,v.Arrival FROM dbo.Parcels v WHERE v.Arrival>=@floor) f "
            "ON f.OrderId=b.K ORDER BY b.K DESC,f.Id")
    args = [["floor", 4], ["take", 5], ["skip", 0]]
    check("T98.04", page, "Arrival? K Id?",
          """SELECT json_build_array(delivered_day,t.order_id,shipment_id) FROM tickets_pg t
             LEFT JOIN parcels_pg p ON t.order_id=p.order_id AND delivered_day>=4
             WHERE t.order_id>=103 ORDER BY t.order_id DESC,shipment_id""", args)
    check("T98.04-hidden", page.replace("f.Arrival", "b.CustomerId"), params=args)

    first = ("SELECT (SELECT TOP(1) i.Quantity FROM dbo.Details i WHERE t.Id=i.OrderId "
             "ORDER BY i.ItemNo DESC) AS Units,t.Id FROM dbo.Tickets t ORDER BY t.Id DESC")
    check("T98.05", first, "Units? Id",
          """SELECT json_build_array((array_agg(quantity ORDER BY line_no DESC))[1],order_id)
             FROM tickets_pg LEFT JOIN details_pg USING(order_id) GROUP BY order_id ORDER BY order_id DESC""")
    check("T98.05-key", first.replace("i.ItemNo DESC", "i.Quantity DESC"))
    check("T98.05-ties", first.replace("TOP(1)", "TOP(1) WITH TIES"))

    area = ("SELECT a.Active,a.Id,b.DisplayName,b.Id FROM dbo.Buyers b LEFT JOIN dbo.Areas a "
            "ON a.Id=b.RegionId WHERE b.Id<=@limit ORDER BY b.Id DESC")
    check("T98.06", area, "Active? Id? DisplayName? Id",
          """SELECT json_build_array(is_active,region_id,display_value,customer_id) FROM buyers_pg
             LEFT JOIN areas_pg USING(region_id) WHERE customer_id<=5 ORDER BY customer_id DESC""", [["limit", 5]])
    check("T98.06-alias", area.replace("a.Id,b.DisplayName,b.Id", "a.Id AS K,b.DisplayName,b.Id AS K"),
          params=[["limit", 5]])

    # Reject one change at a time and run a known-good batch on the same connection.
    check("old-name", "SELECT Id FROM dbo.Customers")
    check("ambiguous-order", chain.replace("ORDER BY t.Id", "ORDER BY Id"))
    check("alias-collision", lines.replace("t.Id AS Ticket", "t.Id AS Ticket,t.CustomerId AS Ticket"))
    check("scope", lines.replace("p.Ticket,i.ItemNo", "t.Id,i.ItemNo"))
    check("missing-only", lines.replace(" ONLY", ""))
    check("wrong-block", lines.replace(" ONLY)", ")") + " ONLY")
    check("top-offset", lines.replace("SELECT t.Id", "SELECT TOP(4) t.Id"))
    check("scalar-top", first.replace("TOP(1)", "TOP(2)"))
    check("scalar-order", first.replace(" ORDER BY i.ItemNo DESC", ""))
    check("page-key", lines.replace("t.Id AS Ticket", "t.CustomerId AS Ticket"))
    check("page-direction", lines.replace("p.Ticket DESC", "p.Ticket ASC"))
    check("missing-fk", lines.replace("p.Ticket=i.OrderId", "p.Ticket=i.ItemNo"))
    for name, skip, take in (("null", None, 2), ("negative", -1, 1), ("zero", 1, 0), ("large", 0, 1001)):
        check("fetch-" + name, page, params=[["skip", skip], ["take", take], ["floor", 4]])
    check("two-levels", lines.replace("dbo.Tickets t",
          "(SELECT TOP(4) v.Id FROM dbo.Tickets v ORDER BY v.Id) t"))
    check("four-blocks", scalar.replace(" AS SizeValue", " AS SizeValue,"
          "(SELECT COUNT(*) FROM dbo.Parcels x WHERE t.Id=x.OrderId) AS Extra"))
    check("two-collections", "SELECT t.Id,p.Id,i.ItemNo FROM dbo.Tickets t LEFT JOIN dbo.Parcels p "
          "ON t.Id=p.OrderId LEFT JOIN dbo.Details i ON t.Id=i.OrderId ORDER BY t.Id,p.Id,i.ItemNo")

    triple = ("SELECT o.Id,p.Id,q.Id FROM dbo.Tickets o LEFT JOIN dbo.Tickets p ON o.PreviousOrderId=p.Id "
              "LEFT JOIN dbo.Tickets q ON p.PreviousOrderId=q.Id WHERE o.Id=301 "
              "ORDER BY o.Id,p.Id,q.Id,o.CustomerId,p.CustomerId,q.CustomerId,o.PreviousOrderId,p.PreviousOrderId")
    check("three-sources-eight-keys", triple, "Id Id? Id?", [[301, 105, None]])
    check("nine-keys", triple + ",q.PreviousOrderId")
    check("four-sources", triple.replace(" WHERE", " LEFT JOIN dbo.Tickets r ON q.PreviousOrderId=r.Id WHERE"))
    old = "SELECT a.Id FROM dbo.Tickets a"
    for a, b in zip("abcdef", "bcdefg"):
        old += f" JOIN dbo.Tickets {b} ON {a}.PreviousOrderId={b}.Id"
        if b == "f":
            check("six-sources", old, "Id", [])
    check("seven-sources", old)
    small = "SELECT b.Id FROM dbo.Buyers b WHERE b.Id=1"
    check("8192-bytes", small.ljust(8192), "Id", [[1]])
    check("8193-bytes", small.ljust(8193))

    for n in (32, 33):
        names = [f"V{i}" for i in range(n-2)]
        columns = "SELECT t.Id,p.Id," + ",".join(f"t.Id AS {name}" for name in names)
        body = " FROM dbo.Tickets t LEFT JOIN dbo.Tickets p ON p.Id=t.PreviousOrderId"
        sql = columns + body + " WHERE t.Id=301 ORDER BY t.Id"
        if n == 32:
            labels = "Id Id? " + " ".join(names)
            data = [[301,105] + [301]*30]
            check("32-columns", sql, labels, data)
            tokens = sql.replace("WHERE t.Id=301", "WHERE (t.Id=301)" + " AND t.Id=301"*6)
            require(len(re.findall(r"\w+|[^\s]", tokens)) == 256, "token boundary drift")
            check("256-tokens", tokens, labels, data)
            check("257-tokens", tokens + " ASC")
        else:
            check("33-columns", sql)
        binds = [[f"p{i}", 1] for i in range(n)]
        # Two 16-element lists reach the parameter boundary without first
        # breaching the expression depth cap of a long AND chain.
        groups = [binds[start:start+16] for start in range(0, n, 16)]
        query = "SELECT Id FROM dbo.Buyers WHERE " + " AND ".join(
            "Id IN (" + ",".join("@" + p for p, _ in group) + ")" for group in groups)
        if n == 32:
            check("32-rpc", query, "Id", [[1]], binds)
            check("33-slots", query + " AND Id=1", params=binds)
        else:
            check("33-rpc", query, params=binds)
    return checks


# Independent offline answers for the changed data. The live runs compare
# both these answers and the position-by-position results from PostgreSQL.
ANSWERS = {
    "T98.01": [[8,301,7],[4,301,3],[2,106,1],[1,105,1],[None,104,None]],
    "T98.02": [[12,301,2],[4,106,1],[None,105,0],[9,104,1],[None,103,0],[None,102,1],[5,101,2]],
    "T98.03": [[105,None,301],[105,None,106],[None,None,105],[102,101,104],
               [101,None,103],[101,None,102],[None,None,101]],
    "T98.04": [[12,301,304],[4,106,205],[None,105,None],[9,104,204],[None,103,None]],
    "T98.05": [[8,301],[2,106],[1,105],[None,104],[1,103],[1,102],[2,101]],
    "T98.06": [[True,10,"huế",5],[True,10,"Huế ",4],[False,20,"Đà Nẵng",3],
               [True,10,"Huế",2],[None,None,"Mai ",1]],
}


def expected(request, labels, reference):
    key = request["id"]
    command = dict(sql=request["sql"], binds=g98.int_binds(request["params"]))
    result = dict(id=key, command=command)
    if reference is None:
        result["error"] = 50001
    else:
        fields = []
        for field in labels.split():
            name = field.rstrip("?")
            kind = {"Active": "bit", "DisplayName": "nvarchar"}.get(name, "int")
            fields.append([name, kind, field.endswith("?"), 50 if kind == "nvarchar" else 0])
        rows = ANSWERS[key] if isinstance(reference, str) else reference
        result.update(metadata=fields, result=rows)
    return dict(reply=result, delta=[0,1,0] if reference is None else [1,0,0])


def source_files():
    return dict(catalog=g98.CATALOG, observer=Path(__file__), client=g98.TEDIOUS, runner=Path(g98.__file__),
                fixture=Path(fx.__file__), renumber=Path(map96.__file__), guards=Path(guards96.__file__),
                connection=g98.TEDIOUS.with_name("connection92.mjs"),
                node_lock=g98.TEDIOUS.with_name("package-lock.json"))


def verify(report):
    require(report["format"] == 8 and report["sessions_after"] == 0, "COMPOSE-98 manifest")
    digests = report["sha256"]
    require(digests == hashes(source_files()) | dict(gateway=digests["gateway"],
                                                      alternate=sha256(alternate().encode()).hexdigest()),
            "COMPOSE-98 changed source inputs or alternate catalog")
    for actual, (request, labels, reference) in zip(report["checks"], cases(), strict=True):
        require(g98.same(actual, expected(request, labels, reference)), f"COMPOSE-98 {request['id']}")


def probes(cid, service, folder, observe):
    checks = cases()
    for request, _, reference in checks:
        if isinstance(reference, str):
            raw = admin(cid, "BEGIN READ ONLY; SET LOCAL ROLE posql_reader; "
                        "SET LOCAL search_path=pg_catalog,public; " + reference + "; ROLLBACK;")
            rows = [json.loads(s) for s in raw.splitlines()]
            require(g98.same(rows, ANSWERS[request["id"]]), f"changed PG answers {request['id']}: {rows}")
    before = [int(service.metric(key)) for key in guards96.METRICS]
    reads = g98.worker(cid, service.client, "tedious", folder, (r for r, _, _ in checks), service)
    log = []
    for reply, (request, labels, reference) in zip(reads, checks, strict=True):
        after = guards96.snapshot(service, observe)
        record = dict(reply=reply, delta=[a-b for a, b in zip(after, before, strict=True)])
        want = expected(request, labels, reference)
        require(g98.same(record, want), f"COMPOSE-98 {request['id']} expected {want}, got {record}")
        log.append(record)
        before = after
    return log


def run(args):
    require(not args.out.exists(), "use a fresh output")
    require(not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT), "dirty candidate")
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fx.install(cid)
        admin(cid, DDL)
        catalog = folder / "renamed.toml"
        catalog.write_text(alternate())
        inputs = source_files() | dict(gateway=args.binary.resolve(), alternate=catalog)
        report = dict(revision=sp.check_output(["git","rev-parse","HEAD"], cwd=ROOT, text=True).strip(),
                      format=8, sha256=hashes(inputs))
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog))
        with g4.gateway(cert, pg, tds, login, binary=inputs["gateway"]) as service, monitor(cid) as observe:
            service.get("/ready")
            report["checks"] = probes(cid, service, folder, observe)
            g4.connections(cid, 0, seconds=5)
            service.get("/ready")
        require(report["sha256"] == hashes(inputs), "changed COMPOSE-98 inputs")
        report["sessions_after"] = 0
        verify(report)
        save(args.out, report)
    print("PASS COMPOSE-98 and REJ-98", len(report["checks"]), "reads on renamed schema")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
