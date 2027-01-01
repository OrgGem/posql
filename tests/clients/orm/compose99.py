"""Independent SELECTs and failure recovery on changed data and a renumbered schema."""
import argparse
from hashlib import sha256
from pathlib import Path
import json
import subprocess as sp
import tempfile

import fixture95 as fx
import g99
import map96
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, postgres

# Only fixed lab DDL. The application sessions still use the read-only role.
DDL = """
UPDATE public.products SET price=-1.25 WHERE product_id=2;
UPDATE public.products SET published_on='2024-02-29' WHERE product_id=3;
UPDATE public.products SET updated_at='2024-03-01 00:00:00' WHERE product_id=4;
UPDATE public.payments SET amount=NULL WHERE payment_id=102;
UPDATE public.order_lines SET product_id=5 WHERE order_id=101 AND line_no=2;
ALTER TABLE public.products RENAME TO sku_pg;
ALTER TABLE public.sku_pg RENAME COLUMN price TO unit_cost;
ALTER TABLE public.payments RENAME TO receipts_pg;
ALTER TABLE public.receipts_pg RENAME COLUMN amount TO credit;
ALTER TABLE public.order_lines RENAME TO entries_pg;
ALTER TABLE public.orders RENAME TO tickets_pg;
"""


def alternate():
    text = map96.renumber(g99.CATALOG.read_text())
    for a, b in [("Products","Items"), ("products","sku_pg"), ("Price","Cost"), ("price","unit_cost"),
                 ("Payments","Receipts"), ("payments","receipts_pg"), ("Amount","Paid"), ("amount","credit"),
                 ("Orders","Tickets"), ("orders","tickets_pg"), ("OrderLines","Entries"), ("order_lines","entries_pg")]:
        require(text.count(f'"{a}"') == 1, f"nonunique catalog name {a}")
        text = text.replace(f'"{a}"', f'"{b}"')
    return text


# Deliberately keep the expected results independent of the query sent to TDS.
EXAMPLES = [
    ("i.Id,DATEDIFF(day,CAST(i.Updated AS date),i.Published) AS Elapsed FROM dbo.Items i WHERE i.Id<=4 ORDER BY i.Id",
     "product_id,published_on-updated_at::date", "sku_pg WHERE product_id<=4 ORDER BY product_id",
     [[1,None],[2,-730119],[3,0],[4,-1]]),
    ("i.Id,DATEPART(month,i.Updated) AS M FROM dbo.Items i WHERE DATEPART(day,i.Published)=29 ORDER BY i.Id",
     "product_id,extract(month from updated_at)::int", "sku_pg WHERE extract(day from published_on)=29 ORDER BY product_id",
     [[3,2],[4,3]]),
    ("r.Id,r.Paid+r.Paid AS Twice FROM dbo.Receipts r WHERE r.Id<=104 ORDER BY r.Id",
     "payment_id,(2*credit)::text", "receipts_pg WHERE payment_id<=104 ORDER BY payment_id",
     [[101,"20.00"],[102,None],[103,None],[104,"2.00"]]),
    ("e.OrderId,e.LineNo,i.Cost*e.Quantity AS Total FROM dbo.Entries e JOIN dbo.Items i ON i.Id=e.ProductId "
     "WHERE e.OrderId<=103 ORDER BY e.OrderId,e.LineNo",
     "order_id,line_no,(quantity*unit_cost)::text", "entries_pg JOIN sku_pg USING(product_id) "
     "WHERE order_id<=103 ORDER BY order_id,line_no",
     [[101,1,"0.00"],[101,2,"19999999999.98"],[102,1,"10.00"],[103,1,"-3.75"],[103,2,"-10.50"]]),
    ("r.Id,COALESCE(r.Paid,CAST(r.Id AS decimal(12,2))) AS Net FROM dbo.Receipts r WHERE r.Id<=104 ORDER BY r.Id",
     "payment_id,coalesce(credit,payment_id)::numeric(12,2)::text", "receipts_pg WHERE payment_id<=104 ORDER BY payment_id",
     [[101,"10.00"],[102,"102.00"],[103,"103.00"],[104,"1.00"]]),
    ("e.OrderId,e.LineNo,COALESCE(e.LineTotal,i.Cost) AS Chosen FROM dbo.Entries e JOIN dbo.Items i ON "
     "e.ProductId=i.Id WHERE e.OrderId<=106 AND i.Cost+i.Cost>e.LineTotal ORDER BY e.OrderId,e.LineNo",
     "order_id,line_no,line_total::text", "entries_pg JOIN sku_pg USING(product_id) WHERE order_id<=106 "
     "AND unit_cost*2>line_total ORDER BY order_id,line_no", [[101,2,"19.98"],[102,1,"10.00"],[105,1,"9.99"]]),
    ("i.Id,DATEPART(year,CONVERT(date,i.Updated)) AS Y FROM dbo.Items i WHERE "
     "DATEDIFF(day,i.Published,CONVERT(date,i.Updated))=1 ORDER BY i.Id",
     "product_id,extract(year from updated_at)::int", "sku_pg WHERE published_on+1=updated_at::date ORDER BY product_id",
     [[4,2024]]),
    ("t.Id,r.Id AS PaymentId,COALESCE(r.Paid,0.0)+COALESCE(r.Paid,0.0) AS Twice FROM dbo.Tickets t "
     "LEFT JOIN dbo.Receipts r ON t.Id=r.OrderId WHERE t.Id<=104 ORDER BY t.Id,r.Id",
     "order_id,payment_id,(2*coalesce(credit,0.00))::text", "tickets_pg LEFT JOIN receipts_pg USING(order_id) "
     "WHERE order_id<=104 ORDER BY order_id,payment_id NULLS FIRST",
     [[101,101,"20.00"],[101,102,"0.00"],[102,103,"0.00"],[103,None,"0.00"],[104,105,"16.00"],[104,106,"4.02"],[104,107,"0.00"]]),
]


def cases():
    for i, (sql, _, _, rows) in enumerate(EXAMPLES, 1):
        key = f"T99.{i:02}"
        yield key, sql, g99.schema(key), rows
    yield ("sum-null", "r.Id,r.Paid+r.Paid AS Twice FROM dbo.Receipts r WHERE r.Id<=104 AND "
           "(r.Paid+r.Paid) IS NULL ORDER BY r.Id", g99.schema("T99.03"), [[102,None],[103,None]])
    yield ("two-null", "r.Id,COALESCE(r.Paid,r.Paid) AS Net FROM dbo.Receipts r WHERE r.Id<=104 AND "
           "(r.Paid+r.Paid) IS NULL ORDER BY r.Id", [["Id","int",False,0,0],["Net","decimal",True,12,2]],
           [[102,None],[103,None]])
    yield ("wide-filter", "e.OrderId,e.LineNo,e.LineTotal-i.Cost AS Difference FROM dbo.Entries e "
           "JOIN dbo.Items i ON e.ProductId=i.Id WHERE e.OrderId<=101 AND i.Cost+i.Cost<=e.LineTotal "
           "ORDER BY e.OrderId,e.LineNo", g99.schema("R72"), [[101,1,"0.00"]])
    key_only = [["Id","int",False,0,0]]
    yield ("predicate-only", "i.Id FROM dbo.Items i WHERE DATEDIFF(day,i.Published,i.Updated)=1 ORDER BY i.Id",
           key_only, [[4]])
    yield ("null-fallback", "r.Id FROM dbo.Receipts r WHERE COALESCE(r.Paid,r.Paid) IS NULL ORDER BY r.Id",
           key_only, [[102],[103],[108]])
    yield ("not-null-fallback", "r.Id FROM dbo.Receipts r WHERE COALESCE(r.Paid,r.Paid) IS NOT NULL ORDER BY r.Id",
           key_only, [[101],[104],[105],[106],[107]])
    yield ("parentheses", "(i.Cost) AS Cost,DATEPART(day,i.Updated) AS D FROM dbo.Items i WHERE i.Id=3 ORDER BY i.Id",
           [["Cost","decimal",False,12,2],["D","int",False,0,0]], [["9.99",29]])
    yield ("mixed-difference", "e.OrderId,e.LineNo,(i.Cost+i.Cost)-e.LineTotal AS Difference "
           "FROM dbo.Entries e JOIN dbo.Items i ON i.Id=e.ProductId ORDER BY e.OrderId,e.LineNo", None, None)
    yield ("invalid-filter", "i.Id FROM dbo.Items i WHERE DATEDIFF(hour,i.Published,i.Updated)=1 ORDER BY i.Id",
           None, None)
    for key, expr in [
        ("bad-unit", "DATEPART(week,i.Updated)"), ("bad-style", "CONVERT(date,i.Updated,101)"),
        ("bad-date", "DATEDIFF(day,i.Cost,i.Published)"), ("unknown", "ABS(i.Cost)"),
        ("narrow", "CAST(i.Id AS decimal(10,2))"), ("divide", "i.Cost/i.Cost"),
        ("literal", "COALESCE(i.Cost,1.2)"), ("no-mapping", "i.Price+i.Cost"),
        ("wrong-p", "CAST(i.Id AS decimal(11,2))*i.Cost"), ("over-precision", "i.Cost*i.Cost*i.Cost"),
        ("unsupported-day", "DATEDIFF(hour,i.Published,i.Updated)"),
    ]:
        yield key, f"i.Id,{expr} AS X FROM dbo.Items i ORDER BY i.Id", None, None
    join = EXAMPLES[3][0]
    for key, sql in [
        ("partial-pk",join.removesuffix(",e.LineNo")),
        ("no-order",join.split(" ORDER BY")[0]),
        ("bad-fk",join.replace("i.Id=e.ProductId","i.Id=e.LineNo")),
        ("extra-on",join.replace(" WHERE"," AND e.LineNo=1 WHERE")),
        ("missing-child",EXAMPLES[7][0].removesuffix(",r.Id")),
        ("ambiguous",EXAMPLES[7][0].replace("t.Id,r.Id AS","Id,r.Id AS")),
        ("scale","i.Id,i.Cost*i.Cost AS X FROM dbo.Items i WHERE i.Cost*i.Cost>i.Cost ORDER BY i.Id"),
        ("mixed","t.Id,DATEPART(year,t.Updated) AS Y FROM (SELECT Id,Updated FROM dbo.Items) t ORDER BY t.Id"),
    ]:
        yield key, sql, None, None


def records():
    for key, query, meta, rows in cases():
        if meta:
            yield dict(id=key, sql="SELECT "+query, params=[]), dict(metadata=meta, rows=rows)
        else:
            yield dict(id=key, sql="SELECT "+query, params=[]), dict(error=50001)
            yield (dict(id=key+"-recover", sql="SELECT i.Id FROM dbo.Items i WHERE i.Id=1", params=[]),
                   dict(metadata=[["Id","int",False,0,0]], rows=[[1]]))


def verify(report):
    require(report["sessions_after"] == 0 and report["format"] == 9, "compose session/format")
    require(report["sha256"]["alternate"] == sha256(alternate().encode()).hexdigest(), "remap drift")
    for actual, (req, result) in zip(report["checks"], records(), strict=True):
        want = dict(id=req["id"], command=dict(sql=req["sql"],binds=[]), **result)
        require(g99.same(actual, want), f"COMPOSE-99 {req['id']} expected {want}, got {actual}")


def run(args):
    require(not args.out.exists() and not sp.check_output(["git","status","--porcelain"],cwd=ROOT),
            "need a clean candidate and fresh output")
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        fx.install(cid)
        admin(cid, DDL)
        for i, (_, columns, source, rows) in enumerate(EXAMPLES, 1):
            raw = admin(cid, f"BEGIN READ ONLY; SET LOCAL ROLE posql_reader; SET LOCAL search_path=pg_catalog,public; "
                        f"SELECT json_build_array({columns}) FROM {source}; ROLLBACK;")
            actual = [json.loads(line) for line in raw.splitlines()]
            require(g99.same(actual,rows), f"PG reference {i}: {actual}")
        catalog = folder/"renamed.toml"
        catalog.write_text(alternate())
        report = dict(revision=sp.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(), format=9,
                      sha256=hashes(dict(gateway=args.binary,alternate=catalog,probe=__file__,driver=g99.TEDIOUS)))
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog))
        with g4.gateway(cert,pg,tds,login,binary=args.binary.resolve()) as service:
            service.get("/ready")
            report["checks"] = list(g99.worker(cid,service.client,"tedious",folder,
                                               (r for r,_ in records()),service))
            g4.connections(cid,0,seconds=5)
            service.get("/ready")
        report["sessions_after"] = 0
        verify(report)
        save(args.out,report)
    print("PASS COMPOSE-99, REJ-99", len(report["checks"]), "reads on renamed schema")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
