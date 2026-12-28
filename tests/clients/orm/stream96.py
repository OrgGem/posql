#!/usr/bin/env python3
"""STREAM-96. Read through the final page, profile TLS streaming, and cancel a running page."""
import argparse
from pathlib import Path
import subprocess as sp
import tempfile

import fixture95 as fx
import reload
import stream93
import stream94
import stream95
from g91 import ROOT, g4, g7_lab, hashes, require, save
from smoke import postgres

CLIENT = stream93.CLIENT.with_name("stream96.mjs")
CATALOG = fx.CATALOG.with_name("lab-v6.toml")
CHECKS = {
    "page": [(0, 0), (1000, 13000), (1000, 13000), (1, 13), (0, 0), (1000, 13000)],
    # Same independent wide-projection and cardinality checks as format 5.
    **{mode: stream95.CHECKS[mode] for mode in ("bytes", "late95", "early95", "recover")},
}


def run(args):
    require(not args.out.exists(), "use a new evidence path")
    files = dict(gateway=args.binary.resolve(), catalog=CATALOG, shipments=fx.DDL, runner=Path(__file__),
                 products=stream93.fx.DDL, orders=stream94.fx.DDL, fixture93=Path(stream93.__file__),
                 fixture94=Path(stream94.__file__), fixture95=Path(stream95.__file__), client=CLIENT,
                 control=stream93.CLIENT, peer=reload.JS, peer_runner=Path(reload.__file__),
                 connection=CLIENT.with_name("connection92.mjs"), lock=CLIENT.with_name("package-lock.json"))
    report = dict(sha256=hashes(files), format=6, clients={},
                  revision=sp.check_output(["git", "rev-parse", "HEAD"], text=True, cwd=ROOT).strip(),
                  dirty=bool(sp.check_output(["git", "status", "--porcelain"], cwd=ROOT)))
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        stream95.fixture(cid)
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(CATALOG), POSQL_PROFILE="1")
        with g4.gateway(cert, pg, tds, login, binary=files["gateway"]) as gateway:
            gateway.get("/ready")
            stream95.stream(cid, gateway, report, checks=CHECKS, page_client=CLIENT)
            stream95.diagnostics(gateway, report)
        g4.connections(cid, 0, seconds=5)
    require(report["sha256"] == hashes(files), "changed inputs")
    save(args.out, report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    run(parser.parse_args())
