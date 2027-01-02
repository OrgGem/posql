#!/usr/bin/env python3
"""Check automatic NVARCHAR selection on one Tedious TLS connection from the candidate root."""
import argparse
import json
from pathlib import Path
import re
import select
import subprocess as sp
import sys
import tempfile

ROOT = Path.cwd()
sys.path.insert(0, str(ROOT / "tests/clients/orm"))
import fixture95
import g910
from g91 import g4, g7_lab, hashes, require, save
from smoke import admin, lab_env, postgres

HERE = Path(__file__).resolve().parent
JS = HERE / "width.mjs"
SOURCES = dict(check=Path(__file__), probe=JS, catalog=g910.CATALOG, fixture=Path(fixture95.__file__),
               connection=g910.TEDIOUS.with_name("connection92.mjs"), lock=g910.TEDIOUS.with_name("package-lock.json"))
CASES = ((4000, 1), (4001, 2), (4000, 3))


def verify(report, revision, release_hash):
    require(re.fullmatch("[0-9a-f]{40}", revision) and report["revision"] == revision, "revision mismatch")
    require(re.fullmatch("[0-9a-f]{64}", release_hash) and
            report["sha256"] == hashes(SOURCES) | dict(gateway=release_hash), "changed width probe or gateway")
    require(report["format"] == 10 and report["postgres"] == "17.12" and report["tedious"] == "18.6.1"
            and report["sessions_after"] == 0, "wrong width lab")
    require(len(set(report["backend_pids"])) == 1 and len(report["backend_pids"]) == 4 and
            type(report["backend_pids"][0]) is int and report["backend_pids"][0] > 0, "not one TLS session")
    for actual, (units, digit) in zip(report["events"], CASES, strict=True):
        wide = units > 4000
        wanted = dict(units=units, wire=dict(sent=True, packets=3,
                      declaration="@bag nvarchar(max)" if wide else "@bag nvarchar(4000)",
                      maximum=65535 if wide else 8000, plp=wide, bytes=2*units, intact=True),
                      callback=50001 if wide else "ok", errors=[50001] if wide else [],
                      metadata=[] if wide else [[["Id", "Int", 0]]], rows=[] if wide else [[digit]],
                      done=[["proc", None, False, None]] if wide else [["in", 1, True], ["proc", None, False, 0]],
                      delta=[0, 1, 0, 0] if wide else [1, 0, 0, 1])
        require(g910.same(actual, wanted), f"unexpected {units}-unit outcome {actual}")


def exercise(cid, service, report):
    def sample():
        require(service.metric("sessions_active") == 1, "expected one active gateway session")
        backend = admin(cid, """
            SELECT pid FROM pg_stat_activity JOIN pg_stat_ssl USING(pid)
            WHERE usename='posql_reader' AND ssl;
        """)
        report["backend_pids"].append(int(backend))
        return [int(service.metric(k+"_total")) for k in
                ("queries_started", "queries_rejected", "queries_failed", "rows")]

    with sp.Popen(["node", JS], stdin=sp.PIPE, stdout=sp.PIPE,
                  text=True, env=lab_env() | service.client) as client:
        def receive():
            require(select.select([client.stdout], [], [], 12)[0], "Tedious probe stalled")
            line = client.stdout.readline()
            require(line, "Tedious closed unexpectedly")
            return json.loads(line)

        try:
            report["tedious"] = receive()["tedious"]
            before = sample()
            for case in CASES:
                print(json.dumps(case), file=client.stdin, flush=True)
                event = receive()
                after = sample()
                event["delta"] = [a-b for a, b in zip(after, before, strict=True)]
                report["events"].append(event)
                before = after
            client.stdin.close()
            require(client.wait(timeout=10) == 0 and not client.stdout.read(), "unexpected Tedious exit or result")
        finally:
            if client.poll() is None:
                client.kill()


def run(binary, out):
    require(not out.exists() and not sp.check_output(["git", "status", "--porcelain"]),
            "require clean candidate and new output")
    files = SOURCES | dict(gateway=binary.resolve())
    report = dict(revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
                  sha256=hashes(files), format=10, events=[], backend_pids=[])
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        report["postgres"] = admin(cid, "SHOW server_version").split()[0]
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        fixture95.install(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(g910.CATALOG))
        with g4.gateway(cert, pg, tds, login, binary=files["gateway"]) as service:
            service.get("/ready")
            exercise(cid, service, report)
            g4.connections(cid, 0, seconds=5)
            service.get("/ready")
        report["sessions_after"] = 0
    require(report["sha256"] == hashes(files), "input drift")
    verify(report, report["revision"], report["sha256"]["gateway"])
    save(out, report)
    print("PASS WIDTH-910. 4000 intact, 4001 MAX/PLP rejected before execution, next RPC succeeded")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    run(args.binary, args.out)
