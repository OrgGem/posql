#!/usr/bin/env python3
"""REJ-97. Run from the candidate checkout, outside the scored ORM reads."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess as sp
import sys
import tempfile

sys.path.insert(0, str(Path.cwd() / "tests/clients/orm"))
import g97
import guards96
import reload
from g91 import g4, g7_lab, hashes, require, save
from smoke import lab_env, monitor, postgres

CATALOGS = {6: g97.g96.CATALOG, 7: g97.CATALOG}
FILES = dict(harness=__file__, client=guards96.SCRIPT, snapshot=guards96.__file__,
             v6=CATALOGS[6], v7=CATALOGS[7])


def cases(version):
    # A missing oracle means a refusal. Empty rows still require COLMETADATA.
    limit = 16 if version == 6 else 20
    for size in (limit, limit + 1):
        args = [[f"p{i}", i] for i in range(1, size + 1)]
        for rpc in (False, True):
            values = ",".join("@" + k if rpc else str(v) for k, v in args)
            sql = f"SELECT Id FROM dbo.Customers WHERE Id IN ({values}) ORDER BY Id"
            rows = [[i] for i in range(1, 10)] if size == limit else None
            yield f"in-{size}", sql, args if rpc else None, "Id", rows
    if version == 6:
        return

    for n in (4, 5):
        arms = " ".join(f"WHEN Id={i} THEN {10*i}" for i in range(1, n + 1))
        sql = f"SELECT Id, CASE {arms} ELSE 0 END AS Band FROM dbo.Customers WHERE Id<=5 ORDER BY Id"
        rows = [[1, 10], [2, 20], [3, 30], [4, 40], [5, 0]] if n == 4 else None
        yield f"case-{n}", sql, None, "Id Band", rows
    for n in (32, 33):
        # Each occurrence consumes a slot even when different literals have the same value.
        left = ",".join(["1"] * 20)
        right = ",".join(["2"] * (n - 20))
        sql = f"SELECT Id FROM dbo.Customers WHERE Id IN ({left}) OR Id IN ({right}) ORDER BY Id"
        yield f"literal-slots-{n}", sql, None, "Id", [[1], [2]] if n == 32 else None

    # Keep these boundary constructions aligned with catalog/read_tests.rs.
    base = "SELECT Id FROM dbo.Orders WHERE 0=1"
    for n in (256, 257):
        yield f"tokens-{n}", base + ";" * (n - 10), None, "Id", [] if n == 256 else None
    for n in (15, 16):
        sql = base + " AND Id=@k" * (n - 1)
        yield f"depth-terms-{n}", sql, [["k", 101]], "Id", [] if n == 15 else None
    # 31 comparisons with two operands each, 30 operators and five projections.
    fields = "Id c2 c3 c4 c5"
    nodes = ("SELECT Id,Id AS c2,Id AS c3,Id AS c4,Id AS c5 FROM dbo.Orders WHERE 0=1 OR "
             + " OR ".join(["Id=@k AND Id=@k AND Id=@k"] * 10))
    yield "nodes-128", nodes, [["k", 101]], fields, [[101] * 5]
    yield "nodes-129", nodes + " ORDER BY Id", [["k", 101]], fields, None

    def chain(n):
        return ("SELECT x0.Id FROM dbo.Orders x0"
                + "".join(f" JOIN dbo.Orders x{i} ON x{i-1}.PreviousOrderId=x{i}.Id" for i in range(1, n))
                + " WHERE 0=1")

    for n in (6, 7):
        yield f"sources-{n}", chain(n), None, "Id", [] if n == 6 else None
    terms = [f"x{i}.{name}" for i in range(5) for name in ("Id", "CustomerId")]
    for n in (8, 9):
        sql = chain(5) + " ORDER BY " + ",".join(terms[:n])
        yield f"sort-keys-{n}", sql, None, "Id", [] if n == 8 else None

    top = "SELECT TOP(2) o.Id FROM dbo.Orders o"
    by_id = " WHERE o.Id=@id"
    key = [["id", 101]]
    yield "top-pk", top + by_id, key, "Id", [[101]]
    yield "top-fk", top + " WHERE o.CustomerId=@id", [["id", 1]], "Id", None
    yield "top-partial-pk", "SELECT TOP(2) LineNo FROM dbo.OrderLines WHERE OrderId=@id", key, "LineNo", None
    yield "top-or", top + by_id + " OR o.Id=102", key, "Id", None
    yield "top-join", top + " JOIN dbo.OrderLines l ON l.OrderId=o.Id" + by_id, key, "Id", None
    yield "no-from", "SELECT 1", None, "", None

    count = ("SELECT c.Id AS CustomerId,COUNT(CASE WHEN o.Id IS NOT NULL THEN 1 END) AS Orders "
             "FROM dbo.Customers c LEFT JOIN dbo.Orders o ON o.CustomerId=c.Id "
             "WHERE c.Id<=@n GROUP BY c.Id ORDER BY c.Id")
    cols = "CustomerId Orders?"
    yield "count-null", count, [["n", 5]], cols, [[1, 2], [2, 2], [3, 1], [4, 1], [5, 0]]
    yield "count-else-zero", count.replace("1 END", "1 ELSE 0 END"), [["n", 5]], cols, None

    page = ("SELECT o.CustomerId, COUNT(*) AS Lines FROM dbo.Orders o "
            "JOIN dbo.OrderLines l ON o.Id=l.OrderId GROUP BY o.CustomerId "
            "HAVING COUNT(*)>=1 ORDER BY o.CustomerId OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY")
    cols = "CustomerId Lines?"
    for name, skip, take in (("valid", 0, 2), ("skip-null", None, 2), ("take-null", 0, None),
                             ("negative-offset", -1, 2), ("fetch-zero", 0, 0)):
        yield "page-" + name, page, [["skip", skip], ["take", take]], cols, [[1, 3], [2, 3]] if name == "valid" else None
    yield "page-key", page.replace("ORDER BY o.CustomerId", "ORDER BY Lines"), [["skip", 0], ["take", 2]], cols, None


def requests(version):
    for probe in cases(version):
        yield probe
        name, _, args, _, rows = probe
        if rows is None:
            sql = "SELECT Id FROM dbo.Customers WHERE Id="
            if args is None:
                yield name + "-recover", sql + "2", None, "Id", [[2]]
            else:
                yield name + "-recover", sql + "@ok", [["ok", 2]], "Id", [[2]]


def encode(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def expected(version, probe):
    name, sql, params, cols, rows = probe
    rpc = params is not None
    if rows is None:
        done = [["proc", None, False, None]] if rpc else [["done", None, False]]
        result = dict(error=50001, rows=[], metadata=[], done=done)
        delta = [0, 1, 0]
    else:
        done = [["in", len(rows), True], ["proc", None, False, 0]] if rpc else [["done", len(rows), False]]
        result = dict(error=None, rows=rows, metadata=[cols.split()], done=done)
        delta = [1, 0, 0]
    return dict(id=f"v{version}-{name}-{'rpc' if rpc else 'batch'}",
                command_sha256=sha256(encode(dict(sql=sql, params=params)).encode()).hexdigest(),
                result=result, delta=delta)


def verify(report):
    require(re.fullmatch("[0-9a-f]{40}", report["revision"]), "missing candidate revision")
    gateway = report["sha256"]["gateway"]
    require(re.fullmatch("[0-9a-f]{64}", gateway) and report["sha256"] == dict(hashes(FILES), gateway=gateway),
            "changed REJ-97 inputs")
    require(encode(report["sessions_after"]) == "[0,0]", "leaked session")
    checks = [expected(v, probe) for v in CATALOGS for probe in requests(v)]
    require(encode(checks) == encode(report["checks"]), "REJ-97 inventory, TDS response or executor delta mismatch")


def session(version, service, observe):
    checks = []
    with sp.Popen(["node", guards96.SCRIPT], env=lab_env() | service.client,
                  bufsize=0, stdin=sp.PIPE, stdout=sp.PIPE) as process:
        try:
            client = reload.Session(process)
            client.expect("ready")
            before = guards96.snapshot(service, observe)
            for probe in requests(version):
                _, sql, params, _, _ = probe
                reference = expected(version, probe)
                client.send(encode(dict(sql=sql, params=params)))
                result = client.receive()
                after = guards96.snapshot(service, observe)
                delta = [a - b for a, b in zip(after, before, strict=True)]
                before = after
                check = dict(reference, result=result, delta=delta)
                require(encode(check) == encode(reference), f"{check} expected {reference}")
                checks.append(check)
            process.stdin.close()
            require(process.wait(timeout=10) == 0, "unclean client exit")
        finally:
            if process.poll() is None:
                process.kill()
    return checks


def run(args):
    require(not args.out.exists(), "use a new output")
    binary = args.binary.resolve()
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
                  sha256=hashes(dict(FILES, gateway=binary)), checks=[], sessions_after=[])
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        g97.g96.fx.install(cid)
        for v, path in CATALOGS.items():
            pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(path))
            with g4.gateway(cert, pg, tds, login, binary=binary) as service, monitor(cid) as observe:
                service.get("/ready")
                report["checks"].extend(session(v, service, observe))
                g4.connections(cid, 0, seconds=5)
                report["sessions_after"].append(0)
                service.get("/ready")
    verify(report)
    save(args.out, report)
    print("PASS REJ-97", len(report["checks"]), "requests,",
          sum(c["result"]["error"] == 50001 for c in report["checks"]), "refusals and recoveries")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
