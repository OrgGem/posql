#!/usr/bin/env python3
"""META-95. Observe the 96 scoped and 16 CTE RPCs sequentially on a catalog-lab gateway."""
import argparse
from pathlib import Path
import re
import subprocess as sp
import tempfile

import fixture93
import fixture94
import fixture95 as fx
import g92
import g94
import g95
from g91 import CLIENT, ROOT, g4, g7_lab, hashes, require, save
from observe94 import TYPE
from smoke import postgres

OPTIONS = re.compile(r"^profile=rpc_options nometadata=(true|false)$", re.M)
SCOPED = re.compile(r"^session=(\d+) request=(\d+) profile=scoped rpc=(true|false) nocount=(true|false) slots=(\d+)$", re.M)
SLOTS = dict(R27=2, R28=2, R29=1, R30=3, R31=1, R32=1, R33=2, R34=1, T1=1, T2=1)


def observe(cid, gateway, mode, path, cases):
    # One client at a time, one argument per RPC. Codec events carry only type
    # and option information. Names and values are checked in the client API.
    cmd = (["node", g95.TEDIOUS, path, "matrix"] if mode == "tedious"
           else ["dotnet", CLIENT, "g95", mode, path])
    start = gateway.log.stat().st_size
    reads = g92.execute(cid, gateway.client, cmd)

    def events():
        log = gateway.log.read_bytes()[start:].decode()
        return TYPE.findall(log), OPTIONS.findall(log), SCOPED.findall(log)

    g4.eventually(lambda: all(len(group) == len(cases) for group in events()), "incomplete RPC diagnostics")
    result = {}
    for case, read, wire, flag, scoped in zip(cases, reads, *events(), strict=True):
        case_id = case["id"]
        require(read["id"] == case_id and read["metadata"] and read["verifiedRows"] == len(case["rows"]),
                "incomplete result")
        if mode != "tedious":
            (param,) = read["command"]["types"]
            require(param["name"] == "@n" and param["type"] == "Int", "unexpected SqlClient argument")
        require(wire == ("1", "Int", "0x26", "4"), "unexpected argument ordinal, type, token or width")
        session, request, rpc, nocount, slots = scoped
        require(rpc == "true" and nocount == "false" and int(slots) == SLOTS[case_id.split(".")[0]],
                "unexpected request mode or slot count")
        require((flag == "true") == (mode != "tedious"), "unexpected RPC_NOMETADATA flag")
        result[case_id] = dict(session=int(session), request=int(request), rpc_nometadata=flag == "true",
                               nocount=False, ordinal=1, token=wire[2], max_bytes=4, kind=wire[1],
                               pg_slots=int(slots), verified_rows=read["verifiedRows"])
    print("PASS META-95", mode, len(result), "single INTN(4) arguments")
    return result


def run(args):
    require(not args.out.exists(), "use a fresh report path")
    require(not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT), "dirty candidate")
    inputs = g92.FILES | dict(gateway=args.binary.resolve(), observer=Path(__file__), catalog95=fx.CATALOG,
                              observer94=Path(__file__).with_name("observe94.py"), fixture95=Path(fx.__file__),
                              runner95=Path(g95.__file__), shipments=fx.DDL, cases95=fx.CASES,
                              ctes=fx.CASES.with_name("cte.sql"), products=fixture93.DDL, orders=fixture94.DDL,
                              tedious94=g94.TEDIOUS, tedious95=g95.TEDIOUS)
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  format=5, build_feature="posql-server/catalog-lab", sha256=hashes(inputs), clients={})
    cases = fx.inventory()["cases"]
    extra = g95.ctes()
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        cte_file = Path(tmp) / "ctes.json"
        save(cte_file, extra)
        fx.install(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(fx.CATALOG), POSQL_PROFILE="1")
        with g4.gateway(cert, pg, tds, login, binary=inputs["gateway"]) as gateway:
            gateway.get("/ready")
            for mode in g92.CLIENTS:
                fields = observe(cid, gateway, mode, fx.CASES, cases)
                if mode != "linq":
                    fields.update(observe(cid, gateway, mode, cte_file, extra["cases"]))
                report["clients"][mode] = fields
            require(gateway.metric("queries_started_total") == 112 and gateway.metric("queries_failed_total") == 0
                    and gateway.metric("queries_rejected_total") == 0, "unexpected execution counters")
            keys = {(v["session"], v["request"]) for group in report["clients"].values() for v in group.values()}
            require(len(keys) == 112 and all(len(pattern.findall(gateway.log.read_text())) == 112
                                             for pattern in (TYPE, OPTIONS, SCOPED)), "missing or duplicate RPCs")
            gateway.get("/ready")
        g4.connections(cid, 0, seconds=5)
    require(report["sha256"] == hashes(inputs), "changed observer input")
    save(args.out, report | dict(sessions_after=0, arguments=112))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
