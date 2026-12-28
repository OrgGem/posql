#!/usr/bin/env python3
"""COMPOSE-97. Alternate names, physical objects, IDs, data and non-provider SQL."""
import argparse
import json
from pathlib import Path
import subprocess as sp
import tempfile

import g97
import guards96
import map96
import reload
from g91 import g4, g7_lab, hashes, require, save
from smoke import admin, lab_env, monitor, postgres


def alternate():
    text = map96.renumber(g97.CATALOG.read_text())
    for old, new in [('Customers', 'Buyers'), ('Orders', 'Tickets'), ('OrderLines', 'Details'),
                     ('customers', 'buyers_pg'), ('orders', 'tickets_pg'), ('order_lines', 'details_pg'),
                     ('Name', 'DisplayName'), ('customer_name', 'display_value'), ('LineNo', 'ItemNo')]:
        require(text.count(f'"{old}"') == 1, f"ambiguous name {old}")
        text = text.replace(f'"{old}"', f'"{new}"')
    return text


DDL = """
ALTER TABLE public.customers RENAME TO buyers_pg;
ALTER TABLE public.buyers_pg RENAME COLUMN customer_name TO display_value;
ALTER TABLE public.orders RENAME TO tickets_pg;
ALTER TABLE public.order_lines RENAME TO details_pg;
UPDATE public.buyers_pg SET display_value='A_%' WHERE customer_id IN (1,4);
INSERT INTO public.tickets_pg VALUES (301,1,105);
INSERT INTO public.details_pg VALUES (301,7,2,8,12.55);
"""


def probes(observe, client, service):
    log = []
    def check(name, sql, params=None, columns=None, reference=None):
        before = guards96.snapshot(service, observe)
        client.send(json.dumps(dict(sql=sql, params=params)))
        reply = client.receive()
        delta = [a-b for a, b in zip(guards96.snapshot(service, observe), before, strict=True)]
        if reference is None:
            require(reply["error"] == 50001 and not reply["metadata"] and not reply["rows"]
                    and delta == [0, 1, 0], f"{name} should fail before PG: {reply}")
        else:
            # Each reference produces ordered arrays (including the empty set) independently.
            rows = json.loads(observe(reference))
            done = ([["in", len(rows), True], ["proc", None, False, 0]] if params is not None
                    else [["done",len(rows),False]])
            expected = dict(metadata=[columns.split()], rows=rows, done=done, error=None)
            require(json.dumps(reply, sort_keys=True) == json.dumps(expected, sort_keys=True)
                    and delta == [1, 0, 0], f"{name} expected {expected}, got {reply}")
        log.append(dict(id=name, protocol="rpc" if params is not None else "batch",
                        result=reply, delta=delta))

    combo = ("SELECT t.Id AS TicketNo, x.ItemNo, CASE WHEN t.PreviousOrderId IS NULL THEN 7 "
             "WHEN x.Quantity<@pivot THEN 8 ELSE 9 END AS Bucket FROM dbo.Tickets t "
             "JOIN dbo.Details x ON x.OrderId=t.Id WHERE t.CustomerId IN (@a,@b) ORDER BY t.Id,x.ItemNo")
    expected = ("SELECT json_agg(json_build_array(order_id,line_no,CASE WHEN previous_order_id IS NULL "
                "THEN 7 ELSE 8+(quantity>=2)::int END) ORDER BY order_id,line_no) "
                "FROM tickets_pg JOIN details_pg USING(order_id) WHERE customer_id=1 OR customer_id=4;")
    check("in-case-join", combo, [["b",4],["pivot",2],["a",1]], "TicketNo ItemNo Bucket", expected)
    check("five-arms", combo.replace("ELSE 9", "WHEN x.Quantity=3 THEN 0 WHEN x.Quantity=4 THEN 0 "
                                    "WHEN x.Quantity=5 THEN 0 ELSE 9"), [["pivot",2],["a",1],["b",4]])
    check("in-case-batch", combo.replace("@a","1").replace("@b","4").replace("@pivot","2"),
          None, "TicketNo ItemNo Bucket", expected)

    prefix = (r"SELECT b.Id AS Buyer,t.Id AS TicketNo FROM dbo.Buyers b JOIN dbo.Tickets t "
              r"ON t.CustomerId=b.Id WHERE b.DisplayName LIKE @text ESCAPE N'\' "
              r"ORDER BY b.Id,t.Id OFFSET @offset ROWS FETCH NEXT @limit ROWS ONLY")
    prefix_args = [["limit",3],["text",r"A\_\%%","NVarChar",{"length":50}],["offset",1]]
    expected = ("SELECT json_agg(json_build_array(customer_id,order_id) ORDER BY customer_id,order_id) "
                "FROM (SELECT customer_id,order_id FROM tickets_pg JOIN buyers_pg USING(customer_id) "
                "WHERE left(display_value,3)='A_%' ORDER BY customer_id,order_id OFFSET 1 LIMIT 3) q;")
    check("incomplete-order", prefix.replace("b.Id,t.Id OFFSET","b.Id OFFSET"), prefix_args)
    check("prefix-page", prefix, prefix_args, "Buyer TicketNo", expected)

    group = ("SELECT a.CustomerId AS Buyer,COUNT(*) AS Total FROM dbo.Tickets a "
             "INNER JOIN dbo.Details d ON d.OrderId=a.Id GROUP BY a.CustomerId "
             "HAVING COUNT(*)>=@minimum ORDER BY a.CustomerId DESC OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY")
    group_args = [["take",2],["minimum",1],["skip",1]]
    expected = ("SELECT json_agg(json_build_array(customer_id,n) ORDER BY customer_id DESC) FROM "
                "(SELECT customer_id,sum((SELECT count(*) FROM details_pg l WHERE l.order_id=t.order_id)) n "
                "FROM tickets_pg t GROUP BY customer_id) g WHERE n>=1 AND customer_id<4;")
    check("missing-group-key", group.replace("ORDER BY a.CustomerId", "ORDER BY Total"), group_args)
    check("group-page", group, group_args, "Buyer Total?", expected)

    lookup = "SELECT TOP(2) d.ProductId FROM dbo.Details d WHERE d.ItemNo=@pos AND @ticket=d.OrderId"
    lookup_args = [["ticket",301],["pos",7]]
    expected = "SELECT json_agg(json_build_array(product_id)) FROM details_pg WHERE (order_id,line_no)=(301,7);"
    check("partial-key", lookup.split(" AND ")[0], [["pos",7]])
    check("optional-key", lookup.replace(" AND ", " OR "), lookup_args)
    check("composite-key", lookup, lookup_args, "ProductId", expected)
    check("composite-batch", lookup.replace("@pos","7").replace("@ticket","301"), None, "ProductId", expected)
    check("stale-name", "SELECT Id FROM dbo.Customers")
    check("after-errors", combo, [["a",1],["b",4],["pivot",2]], "TicketNo ItemNo Bucket",
          "SELECT json_agg(json_build_array(order_id,line_no,CASE WHEN previous_order_id IS NULL "
          "THEN 7 ELSE 8+(quantity>=2)::int END) ORDER BY order_id,line_no) "
          "FROM tickets_pg JOIN details_pg USING(order_id) WHERE customer_id IN (1,4);")
    # The declaration, result schema and SQL stay identical even when the
    # selected arm of CASE switches from an integer to a typed NULL and back.
    case = ("SELECT CASE WHEN Id=1 THEN @v WHEN Id=2 THEN 2 ELSE 0 END AS Band "
            "FROM dbo.Buyers WHERE Id<=3 ORDER BY Id")
    for label, value in (("value", 7), ("null", None), ("again", 0)):
        bound = "NULL" if value is None else str(value)
        check("case-" + label, case, [["v", value]], "Band?",
              f"SELECT json_agg(json_build_array(CASE customer_id WHEN 1 THEN {bound}::int "
              "WHEN 2 THEN 2 ELSE 0 END) ORDER BY customer_id) FROM buyers_pg WHERE customer_id<=3;")
    return log


def run(args):
    require(not args.out.exists(), "use a new output")
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        g97.g96.fx.install(cid)
        admin(cid, DDL)
        catalog = folder / "renamed.toml"
        catalog.write_text(alternate())
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(catalog))
        with g4.gateway(cert, pg, tds, login, binary=args.binary) as service, monitor(cid) as observe:
            service.get("/ready")
            with sp.Popen(["node", guards96.SCRIPT], env=lab_env() | service.client,
                          bufsize=0, stdin=sp.PIPE, stdout=sp.PIPE) as process:
                try:
                    client = reload.Session(process)
                    client.expect("ready")
                    checks = probes(observe, client, service)
                    process.stdin.close()
                    require(process.wait(timeout=10) == 0, "unclean exit")
                finally:
                    if process.poll() is None:
                        process.kill()
            g4.connections(cid, 0, seconds=5)
            service.get("/ready")
        save(args.out, dict(revision=sp.check_output(["git","rev-parse","HEAD"], text=True).strip(),
                            sha256=hashes(dict(gateway=args.binary, alternate=catalog, harness=__file__,
                                               client=guards96.SCRIPT)), checks=checks, sessions_after=0))
    print("PASS COMPOSE-97", len(checks), "bound and literal reads on alternate schema")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
