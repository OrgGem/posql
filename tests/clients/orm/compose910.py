"""Format 10 on renumbered tables, with rejected requests followed by valid ones."""
import argparse
from hashlib import sha256
from pathlib import Path
import json
import subprocess as sp
import tempfile

import fixture95
import g910
import map96
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import admin, postgres

DDL = """
ALTER TABLE public.customers RENAME TO clients_pg;
ALTER TABLE public.orders RENAME TO headers_pg;
ALTER TABLE public.order_lines RENAME TO details_pg;
ALTER TABLE public.headers_pg RENAME COLUMN previous_order_id TO prior_key;
CREATE TABLE public.tags_pg(tag_id int PRIMARY KEY);
INSERT INTO public.tags_pg VALUES (101),(102),(103);
GRANT SELECT ON public.tags_pg TO posql_reader;
"""
EXTRA = """
[[tables]]
id = 880
logical = ["dbo", "Tags"]
physical = ["public", "tags_pg"]
primary_key = [881]
permissions = ["select"]
columns = [
  { id = 881, name = "Id", column = "tag_id", pg = "int4", tds = "int", nullable = false }
]
"""
NAMES = {"Customers":"Clients","Orders":"Headers","OrderLines":"Details"}


def alternate():
    text = map96.renumber(g910.CATALOG.read_text())
    for a,b in {**NAMES, "customers":"clients_pg", "orders":"headers_pg",
                "order_lines":"details_pg", "previous_order_id":"prior_key"}.items():
        require(text.count(f'"{a}"') == 1, f"mapping {a}")
        text = text.replace(f'"{a}"', f'"{b}"')
    return text + EXTRA


def remap(sql):
    for old,new in NAMES.items():
        sql = sql.replace("dbo."+old, "dbo."+new)
    return sql


def checks():
    for key, case in g910.inventory().items():
        yield key, g910.independent(key,case["args"][0]), case["rows"], g910.schema(key[:3])
    for case in json.loads((g910.SPEC/"tsql.json").read_text()):
        key = case["id"]
        yield key, g910.controls()[key], case["rows"], g910.schema(key)
    sql = "SELECT t.Id FROM dbo.Tags t WHERE t.Id IN (SELECT a.k FROM OPENJSON(@x) WITH (k int '$') a) ORDER BY t.Id"
    for n in [0,1,255,256]:
        values = [102]*n
        yield f"tags-{n}", dict(sql=sql, binds=[g910.bind("x",values)]), [[102]] if n else [], g910.schema("T910.01")
    a = g910.controls()["T910.10"]
    yield "reverse-params", dict(sql=remap(a["sql"]),binds=a["binds"][::-1]), [[101],[103]], g910.schema("T910.10")
    yield "repeat-slot", dict(sql=sql.replace(" ORDER BY", " AND t.Id IN (SELECT z.k FROM OPENJSON(@x) WITH (k int '$') z) ORDER BY"),
                               binds=[g910.bind("x",[102,101])]), [[101],[102]], g910.schema("T910.10")
    target = "SELECT t.Id FROM dbo.Tags t WHERE t.Id"
    for count in (16,17,20,21,30,31,32,33):
        expanded = ",".join(str(i+101) for i in range(count))
        yield f"expanded-{count}", dict(sql=f"{target} IN ({expanded}) ORDER BY t.Id", binds=[]), (
            [[101],[102],[103]] if count <= 32 else None), g910.schema("T910.01")
    for i,text in enumerate(["", "null","[null,]", "[0.0]", "[1e2]", "[+1]", "[01]", "[false]",
                             '["101"]',"[[101]]", "[{}]", "[-2147483649]","[2147483648]", "[]x",
                             json.dumps([0]*257)]):
        arg = g910.bind("x",[])
        arg["value"] = text
        yield f"payload-{i}", dict(sql=sql,binds=[arg]), None, None
    for i,bad in enumerate([
        sql.replace("'$'", "'$.k'"), sql.replace("k int", "k bigint"),
        sql.replace("a.k", "a.k,a.k"), sql.replace("k int", "k int AS JSON"),
        sql.replace("a.k", "t.Id"), sql.replace(" ORDER BY t.Id", ""),
        sql.replace("OPENJSON(@x)", "OPENJSON(@x, '$')"),
        sql.replace(" ORDER BY", " AND t.Id=@x ORDER BY"),
        sql.replace(" ORDER BY", " AND t.Id IN (SELECT b.k FROM OPENJSON(@x) WITH (k int '$') b)"
                    " AND t.Id IN (SELECT c.k FROM OPENJSON(@x) WITH (k int '$') c) ORDER BY"),
        g910.controls()["T910.07"]["sql"].replace("o.PreviousOrderId IS NULL", "o.Id IS NULL").replace("@bag","@x"),
    ]):
        yield f"shape-{i}", dict(sql=bad,binds=[g910.bind("x",[101,None])]), None, None


def records():
    for key, cmd, rows, metadata in checks():
        cmd = dict(cmd,sql=remap(cmd["sql"]))
        if rows is not None:
            yield g910.request(key,cmd),dict(id=key,command=cmd,rows=rows,metadata=metadata)
        else:
            yield g910.request(key,cmd),dict(id=key,command=cmd,error=50001)
            key += "-recover"
            recovery = dict(sql="SELECT t.Id FROM dbo.Tags t WHERE t.Id=101 ORDER BY t.Id",binds=[])
            yield g910.request(key,recovery),dict(id=key,command=recovery,rows=[[101]],metadata=g910.schema("T910.01"))


def verify(report):
    require(report["sessions_after"]==0 and report["format"]==10, "session or format")
    require(report["sha256"]["alternate"]==sha256(alternate().encode()).hexdigest(), "mapping changed")
    for actual, (_,expected) in zip(report["checks"], records(), strict=True):
        require(g910.same(actual,expected), f"COMPOSE-910 {expected['id']} got {actual}, expected {expected}")


def run(binary,out):
    require(not out.exists(), "use fresh output")
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid,pg):
        folder = Path(tmp)
        pg,cert,tds,login = g7_lab.secure_pg(cid,pg,folder)
        fixture95.install(cid)
        admin(cid,DDL)
        catalog = folder/"alternate.toml"
        catalog.write_text(alternate())
        report = dict(revision=sp.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),format=10,
                      sha256=hashes(dict(gateway=binary,alternate=catalog,probe=__file__,driver=g910.TEDIOUS)))
        pg.update(POSQL_SQL_PROFILE="catalog-v1",POSQL_CATALOG_FILE=str(catalog))
        with g4.gateway(cert,pg,tds,login,binary=binary.resolve()) as service:
            service.get("/ready")
            report["checks"] = list(g910.worker(cid,service.client,"tedious",folder,(r for r,_ in records()),service))
            g4.connections(cid,0,seconds=5)
            service.get("/ready")
        report["sessions_after"] = 0
        verify(report)
        save(out,report)
        print("PASS COMPOSE-910, REJ-910",len(report["checks"]),"requests on eight tables")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",type=Path,required=True)
    parser.add_argument("--out",type=Path,required=True)
    args = parser.parse_args()
    run(args.binary,args.out)
