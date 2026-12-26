#!/usr/bin/env python3
"""Additional NUM/TIME/BYTES-93 observations on a clean Rust release and disposable TLS lab."""
import argparse
from pathlib import Path
import subprocess as sp
import sys
import tempfile

ROOT = Path.cwd()
sys.path.insert(0, str(ROOT / "tests/clients/orm"))
import g93 as lab
from g93 import admin, fx, g4, g7_lab, g91, g92, hashes, postgres, require, save

SCRIPT = Path(__file__).with_suffix(".mjs")
# Separate from the frozen 180 cases. Dates are chosen by PG calendar arithmetic.
FIXTURE = r"""
INSERT INTO public.products
(product_id, sku, tier, stock, price, published_on, updated_at, external_id, tag, label, ratio)
VALUES
(-2147483648, '-9223372036854775808', 0, -32768, 1,
 DATE '1900-02-28', TIMESTAMP '1900-02-28 23:59:59.999',
 '00000000-0000-0000-0000-000000000000', decode('00','hex'), repeat(U&'e\0301',40), 1.25),
(2147483647, '9223372036854775807', 255, 32767, 1,
 DATE '1900-02-28' + 1, TIMESTAMP '1900-03-01 00:00:00', NULL, NULL, repeat('é',40), 1.25),
(101, 101, 1, NULL, 1, DATE '2000-02-28' + 1, TIMESTAMP '2000-02-29 23:59:59.999',
 NULL, NULL, NULL, 1.25),
(102, 102, 2, NULL, 1, DATE '2000-02-28' + 2, TIMESTAMP '2000-03-01 00:00:00',
 NULL, NULL, NULL, 1.25);
"""


def revision():
    require(not sp.check_output(["git", "--no-optional-locks", "status", "--porcelain"]),
            "dirty candidate")
    return sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip()


def run(args):
    require(not args.out.exists(), "use a new output path")
    inputs = dict(gateway=g91.GATEWAY, observer=Path(__file__), client_script=SCRIPT,
                  catalog=fx.CATALOG, cases=fx.CASES, ddl=fx.DDL, fixture=Path(fx.__file__),
                  runner=Path(lab.__file__), node_lock=g91.TEDIOUS.with_name("package-lock.json"))
    report = dict(revision=revision(), dirty=False, sha256=hashes(inputs), started_utc=lab.utc(),
                  format=3, zones={})
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, Path(tmp))
        g91.declare_schema(cid)
        fx.products(cid)
        admin(cid, FIXTURE)
        require(admin(cid, "SELECT count(*) FROM public.products") == "10", "fixture")
        pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(fx.CATALOG))
        with g4.gateway(cert, pg, tds, login, binary=g91.GATEWAY) as service:
            service.get("/ready")
            for zone in ["UTC", "Asia/Ho_Chi_Minh"]:
                admin(cid, "ALTER ROLE posql_reader SET timezone = '" + zone + "'")
                before = g7_lab.counters(service)
                [data] = g92.execute(cid, service.client | {"TZ": zone}, ["node", SCRIPT])
                _, started, rejected, failed, rows = (
                    x - y for x, y in zip(g7_lab.counters(service), before, strict=True))
                require(data["zone"] == zone and data["useUTC"] == (zone == "UTC"), "clock mode")
                require((started, rejected, failed, rows) == (18, 1, 4, 13),
                        f"unexpected counters {(started, rejected, failed, rows)}")
                require(len(data["reads"]) == started - failed and len(data["overflow"]) == failed
                        and len(data["rejections"]) == rejected, "missing client observations")
                data.update(started=started, rejected=rejected, failed=failed, rows=rows)
                report["zones"][zone] = data
                service.get("/ready")
                print("PASS NUM/TIME/BYTES-93", zone, started, "started,", rejected, "rejected")
        g4.connections(cid, 0, seconds=5)
    require(report["revision"] == revision() and report["sha256"] == hashes(inputs), "inputs changed")
    report.update(sessions_after=0, finished_utc=lab.utc())
    save(args.out, report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    run(parser.parse_args())
