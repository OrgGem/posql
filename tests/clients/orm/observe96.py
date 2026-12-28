#!/usr/bin/env python3
"""RPC-96. Check 236 INTN(4) arguments in 96 sequential, synthetic page RPCs."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess as sp
import tempfile

import fixture95 as fx
import g92
import g91
from g91 import CLIENT, ROOT, g4, g7_lab, hashes, require, save
from observe95 import OPTIONS, TYPE
from smoke import postgres

TEDIOUS = g91.TEDIOUS.with_name("g96.mjs")
CASES = ROOT / "docs/g9.6/cases.json"
CATALOG = fx.CATALOG.with_name("lab-v6.toml")
PAGE = re.compile(r"^session=(\d+) request=(\d+) profile=paging index=(\d+) matched=true "
                  r"nocount=false slots=(\d+) skip=(\d+) take=(\d+)$", re.M)


def expected(mode, case, data):
    key = case["id"][:3]
    roles = data["queries"][key]["params"]
    values = dict(zip(roles, case["args"], strict=True))
    top = "skip" not in roles
    # SQL order is independent of driver argument order. R41 has a literal slot.
    ordered = ["take", *roles[:-1]] if top else list(roles)
    if mode == "linq":
        if case["id"] in ("R36.02", "R37.02", "R38.02", "R39.02"):
            require(values["skip"] == values["take"], "invalid EF sharing")
            ordered.pop()
        names = {"skip": "p", "take": "p" if top else "p2" if "n" in roles else "p1"}
        args = [["@" + names.get(k, k), values[k]] for k in ordered]
    else:
        args = [["@" + k, values[k]] for k in roles]
    slots = ([1] if key == "R41" else []) + [values[k] for k in ordered]
    return dict(binds=args, pg_values=slots, skip=0 if top else len(slots) - int("take" in ordered),
                take=1 if top else len(slots))


def line(item):
    return " ".join(f"{k}={v}" for k, v in item["binds"]) + "|" + " ".join(map(str, item["pg_values"]))


def observe(cid, gateway, mode, cases, oracle, offset):
    cmd = (["node", TEDIOUS, CASES, "matrix"] if mode == "tedious"
           else ["dotnet", CLIENT, "g96", mode, CASES])
    start = gateway.log.stat().st_size
    reads = g92.execute(cid, gateway.client, cmd)

    def events():
        log = gateway.log.read_bytes()[start:].decode()
        return TYPE.findall(log), OPTIONS.findall(log), PAGE.findall(log)

    n = sum(len(e["binds"]) for e in oracle)
    require(n == (76 if mode == "linq" else 80), "incorrect fixture argument count")
    g4.eventually(lambda: [len(group) for group in events()] == [n, 32, 32],
                  f"{mode} incorrect decoded values, PG values, or missing RPC diagnostics")
    wire, options, pages = events()
    result = {}
    for index, (case, read, flag, page, item) in enumerate(zip(cases, reads, options, pages, oracle, strict=True)):
        sid, rid, ordinal, slots, skip, take = map(int, page)
        key = case["id"]
        require(ordinal == offset + index and slots == len(item["pg_values"]) and
                (skip, take) == (item["skip"], item["take"]), f"wrong PG slot layout {key}")
        require(read["id"] == key and read["metadata"] and read["verifiedRows"] == len(case["rows"])
                and read["binds"] == item["binds"], f"unexpected application result {key}")
        require((flag == "true") == (mode != "tedious"), f"unexpected RPC_NOMETADATA flag {key}")
        arguments = []
        for position, (name, value) in enumerate(item["binds"], 1):
            require(wire.pop(0) == (str(position), "Int", "0x26", "4"), f"unexpected INTN type info {key}")
            arguments.append(dict(ordinal=position, name=name, kind="Int", token="0x26", max_bytes=4,
                                  value=value, little_endian=value.to_bytes(4, "little", signed=True).hex()))
        digest = hashlib.sha256(json.dumps(case["rows"], separators=(",", ":")).encode()).hexdigest()
        require(read["digest"] == digest, f"wrong ordered rows {key}")
        result[key] = dict(session=sid, request=rid, index=ordinal, rpc_nometadata=flag == "true",
                           nocount=False, arguments=arguments, pg_values=item["pg_values"], skip=skip, take=take,
                           matched=True, verified_rows=read["verifiedRows"], digest=digest)
    require(not wire and len(result) == 32, "unexpected arguments or duplicate IDs")
    print("PASS RPC-96", mode, n, "arguments and PG slot values")
    return result


def run(args):
    require(not args.out.exists(), "use a fresh report path")
    require(not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT), "dirty candidate")
    files = g92.FILES | dict(gateway=args.binary.resolve(), observer=Path(__file__), catalog96=CATALOG,
                            observer95=Path(__file__).with_name("observe95.py"),
                            observer94=Path(__file__).with_name("observe94.py"), fixture95=Path(fx.__file__),
                            shipments=fx.DDL, cases96=CASES, tedious96=TEDIOUS)
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                  format=6, build_feature="posql-server/catalog-lab", sha256=hashes(files), clients={})
    data = json.loads(CASES.read_text())
    cases = data["cases"]
    oracle = {mode: [expected(mode, c, data) for c in cases] for mode in g92.CLIENTS}
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        fx.install(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(CATALOG), POSQL_PROFILE="1",
                  POSQL_LAB_PAGING="\n".join(line(row) for items in oracle.values() for row in items))
        with g4.gateway(cert, pg, tds, login, binary=files["gateway"]) as gateway:
            gateway.get("/ready")
            for i, mode in enumerate(g92.CLIENTS):
                report["clients"][mode] = observe(cid, gateway, mode, cases, oracle[mode], i * 32)
            for metric, count in (("queries_started", 96), ("queries_failed", 0), ("queries_rejected", 0),
                                  ("rows", 156)):
                require(gateway.metric(metric + "_total") == count, f"unexpected {metric}")
            keys = {(v["session"], v["request"]) for group in report["clients"].values() for v in group.values()}
            require(len(keys) == 96 and [len(p.findall(gateway.log.read_text())) for p in (TYPE, OPTIONS, PAGE)]
                    == [236, 96, 96], "missing or duplicate RPC events")
            gateway.get("/ready")
        g4.connections(cid, 0, seconds=5)
    require(report["sha256"] == hashes(files), "observer inputs changed")
    save(args.out, report | dict(sessions_after=0, arguments=236))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
