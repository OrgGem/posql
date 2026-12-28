#!/usr/bin/env python3
"""LIMIT-96 and META-96. Observe TDS replies and PG session state after each command."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess as sp
import tempfile

import fixture95 as fx
import g91
import reload
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import lab_env, monitor, postgres

SCRIPT = g91.TEDIOUS.with_name("guards96.mjs")
CATALOG = fx.CATALOG.with_name("lab-v6.toml")
SPEC = ROOT / "docs/g9.6"
# Independent expected rows in the final order. The join intentionally hides
# its first sort field. COUNT metadata must stay nullable even for known counts.
DOMAINS = {
    "join": (1, "o.Id AS OrderId, l.LineNo FROM dbo.Orders AS o INNER JOIN dbo.OrderLines AS l "
             "ON l.OrderId=o.Id", "l.Quantity DESC, o.Id, l.LineNo", "OrderId LineNo",
             [[103, 1], [101, 2], [106, 1], [101, 1], [102, 1], [103, 2], [105, 1]]),
    "left": (2, "o.Id AS OrderId, l.LineNo, p.Id AS PaymentId FROM dbo.Orders AS o "
             "INNER JOIN dbo.OrderLines AS l ON o.Id=l.OrderId LEFT JOIN dbo.Payments AS p ON o.Id=p.OrderId",
             "o.Id, l.LineNo, p.Id", "OrderId LineNo PaymentId?",
             [[101, 1, 101], [101, 1, 102], [101, 2, 101], [101, 2, 102], [102, 1, 103],
              [103, 1, None], [103, 2, None], [105, 1, None], [106, 1, None]]),
    "group": (3, "o.CustomerId, COUNT(*) AS Orders FROM dbo.Orders AS o GROUP BY o.CustomerId "
              "HAVING COUNT(*) >= 1", "o.CustomerId", "CustomerId Orders?", [[1, 2], [2, 2], [3, 1], [4, 1]]),
    "distinct": (3, "o.PreviousOrderId FROM dbo.Orders AS o", "o.PreviousOrderId",
                 "PreviousOrderId?", [[None], [101], [102], [105]]),
    "wrapped": (3, "d.PreviousOrderId FROM (SELECT DISTINCT o.PreviousOrderId FROM dbo.Orders AS o) AS d",
                "d.PreviousOrderId", "PreviousOrderId?", [[None], [101], [102], [105]]),
    "exists": (4, "o.Id AS OrderId FROM dbo.Orders AS o WHERE EXISTS (SELECT 1 FROM dbo.Shipments AS s "
               "WHERE s.OrderId=o.Id AND s.DeliveredDay <= 9)", "o.Id", "OrderId", [[101], [104], [106]]),
}
METRICS = ("queries_started_total", "queries_rejected_total", "queries_failed_total")
PG = """SELECT count(*) || ',' || count(*) FILTER (WHERE xact_start IS NOT NULL OR
        EXISTS (SELECT FROM pg_locks l WHERE l.pid=a.pid AND l.locktype='relation'))
        FROM pg_stat_activity a WHERE a.usename='posql_reader';"""


def snapshot(service, observe):
    metrics = dict(line.split() for line in service.get("/metrics").splitlines() if line.startswith("posql_"))
    require(observe(PG) == "1,0", "expected one idle PG session without transaction or relation locks")
    return [int(metrics["posql_" + key]) for key in METRICS]


def check_domain(domain, client, service, observe):
    _, body, order, columns, rows = DOMAINS[domain]
    start = "SELECT DISTINCT " if domain == "distinct" else "SELECT "
    tail = body + " ORDER BY " + order
    prefix = start + tail
    def top(n):
        return f"{start}TOP ({n}) {tail}"

    def page(s, n):
        return f"{prefix} OFFSET {s} ROWS FETCH NEXT {n} ROWS ONLY"

    before = snapshot(service, observe)
    initial = before
    checks = []
    nocount = False

    def send(sql, params=None):
        client.send(json.dumps(dict(sql=sql, params=params)))
        return client.receive()

    def check(name, sql, expected, params=None):
        nonlocal before
        reply = send(sql, params)
        after = snapshot(service, observe)
        delta = [a - b for a, b in zip(after, before)]
        before = after
        if expected is None:
            require(reply["error"] == 50001 and not reply["rows"] and not reply["metadata"]
                    and delta == [0, 1, 0], f"{domain}/{name} did not reject before PG {reply}")
        else:
            count = None if nocount else len(expected)
            done = ([["in", count, True], ["proc", None, False, 0]] if params is not None
                    else [["done", count, False]])
            require(reply == dict(error=None, rows=expected, metadata=[columns.split()], done=done)
                    and delta == [1, 0, 0], f"{domain}/{name} wrong result {reply}")
        binds = [[p[0], p[1], p[2] if len(p) > 2 else "Int"] for p in (params or [])]
        checks.append(dict(id=("nocount-" if nocount else "") + name,
                           protocol="rpc" if params is not None else "batch", nocount=nocount, binds=binds,
                           statement_sha256=sha256(sql.encode()).hexdigest(),
                           metadata=reply["metadata"], done=reply["done"], count=len(reply["rows"]),
                           digest=sha256(json.dumps(reply["rows"], separators=(",", ":")).encode()).hexdigest(),
                           error=reply["error"], counters=after, sessions=1))
        if expected is None:
            check(name + "-recover", top(0), [])

    def pair(name, sql, params, expected):
        literal = sql
        for key, value, *_ in params:
            literal = literal.replace("@" + key, "NULL" if value is None else str(value))
        check(name + "-batch", literal, expected)
        check(name + "-rpc", sql, expected, params)

    for nocount in (False, True):
        toggled = send("SET NOCOUNT " + ("ON" if nocount else "OFF"))
        require(toggled == dict(error=None, metadata=[], rows=[], done=[["done", None, False]]), "SET response")
        # Reversed RPC order. Distinct names must be preserved for equal values.
        pair("fetch-one", page("@skip", "@take"), [["take", 1], ["skip", 0]], rows[:1])
        pair("fetch-empty", page("@skip", "@take"), [["take", 1], ["skip", 2147483647]], [])
        pair("top-all", top("@take"), [["take", 1000]], rows)
        if nocount:
            continue
        for take in (0, 1, 1001, -1, None):
            pair(f"top-{take}", top("@take"), [["take", take]], [] if take == 0 else rows[:1] if take == 1 else None)
        for take in (0, 1000, 1001, -1, None):
            pair(f"fetch-{take}", page("@skip", "@take"), [["take", take], ["skip", 0]],
                 rows if take == 1000 else None)
        for skip in (-1, None, 2147483648):
            param = ["skip", skip, "BigInt"] if skip == 2147483648 else ["skip", skip]
            pair(f"offset-{skip}", page("@skip", "@take"), [param, ["take", 1]], None)
        for size in (0, 1, 1000, 1001):
            check(f"shared-{size}", page("@p", "@p"), {1: rows[1:2], 1000: []}.get(size), [["p", size]])
        check("separate-ones", page("@s", "@t"), rows[1:2], [["t", 1], ["s", 1]])
        for name, args in [("extra", [["p", 1], ["q", 1]]), ("missing", [["q", 1]]),
                           ("duplicate", [["p", 1], ["P", 2]]), ("bigint", [["p", 1, "BigInt"]])]:
            check(name, top("@p"), None, args)
        for name, invalid in [("unordered", start + "TOP (1) " + body), ("percent", top(1).replace("(1)", "(1) PERCENT")),
                              ("ties", top(1).replace("(1)", "(1) WITH TIES")), ("limit", prefix + " LIMIT 1"),
                              ("skip-only", prefix + " OFFSET 1 ROWS"),
                              ("no-rows", page(0, 1).replace("1 ROWS ONLY", "1 ONLY")),
                              ("no-only", page(0, 1).removesuffix(" ONLY"))]:
            check(name, invalid, None)
        if domain == "distinct":
            check("top-before-distinct", "SELECT TOP (1) DISTINCT " + tail, None)
        if domain == "wrapped":
            # Replay EF's exact derived source, whitespace, aliases and bind
            # names through a different TDS driver, outside the matrix.
            raw = (SPEC / "linq.md").read_text().split("-- R40 @p=", 1)[1]
            sql = raw.split("\n", 1)[1].split("\n```", 1)[0]
            for case in json.loads((SPEC / "cases.json").read_text())["cases"]:
                if case["id"].startswith("R40."):
                    skip, take = case["args"]
                    check("ef-" + case["id"], sql, case["rows"], [["p", skip], ["p1", take]])
    print("PASS LIMIT-96", domain, len(checks), "requests including rejection recovery")
    return dict(initial=initial, final=before, checks=checks)


def run(args):
    require(not args.out.exists(), "use a fresh evidence path")
    files = dict(gateway=args.binary.resolve(), script=SCRIPT, catalog=CATALOG, runner=Path(__file__),
                 session=Path(reload.__file__), fixture=Path(fx.__file__), connection=SCRIPT.with_name("connection92.mjs"),
                 ef=SPEC / "linq.md", cases=SPEC / "cases.json",
                 node_lock=SCRIPT.with_name("package-lock.json"))
    report = dict(format=6, revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  sha256=hashes(files), metrics=METRICS, domains={})
    with postgres() as (cid, pg), tempfile.TemporaryDirectory() as tmp:
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(CATALOG))
        with g4.gateway(cert, pg, tds, login, binary=files["gateway"]) as service, monitor(cid) as observe:
            service.get("/ready")
            with sp.Popen(["node", SCRIPT], env=lab_env() | service.client, bufsize=0,
                          stdin=sp.PIPE, stdout=sp.PIPE) as process:
                try:
                    client = reload.Session(process)
                    client.expect("ready")
                    for domain, (stage, *_) in DOMAINS.items():
                        if args.stage >= stage:
                            report["domains"][domain] = check_domain(domain, client, service, observe)
                    process.stdin.close()
                    require(process.wait(timeout=8) == 0, "Tedious did not finish")
                finally:
                    if process.poll() is None:
                        process.kill()
            g4.connections(cid, 0, seconds=5)
            service.get("/ready")
    require(hashes(files) == report["sha256"], "changed inputs")
    save(args.out, report | dict(sessions_after=0))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--out", type=Path, required=True)
    cli.add_argument("--stage", type=int, choices=range(1, 7), default=6)
    run(cli.parse_args())
