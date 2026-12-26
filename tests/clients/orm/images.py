#!/usr/bin/env python3
"""Repeat the G9.1 client matrix through an immutable image with a mounted catalog."""
import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import re
import subprocess as sp
import tempfile

from g91 import CATALOG, FILES, TEDIOUS, declare_schema, dotnet, g4, g7_lab, hashes, live_checks, require, save
from smoke import DOCKER, admin, docker, docker_env, lab_env, postgres


def get_health(cid, path, expected):
    raw = docker("exec", cid, "bash", "-ec",
                 "exec 3<> /dev/tcp/127.0.0.1/8080; "
                 f"printf 'GET {path} HTTP/1.1\\r\\nHost: localhost\\r\\n"
                 "Connection: close\\r\\n\\r\\n' >&3; cat <&3")
    require(raw.startswith(f"HTTP/1.1 {expected} "), "unexpected image health")
    return raw


def mounts(folder, tds, pg, login, catalog=CATALOG):
    mount = folder / "mount"
    mount.mkdir(mode=0o755)
    mount.chmod(0o755)
    # Only this directory inside the private temporary folder is mounted.
    for name, value in [
        ("pg.pem", Path(pg["POSQL_PG_CA"]).read_bytes()),
        ("gateway.pfx", Path(tds["POSQL_PFX"]).read_bytes()),
        ("catalog.toml", catalog.read_bytes()),
        ("pfx", tds["POSQL_PFX_PASSWORD"].encode()),
        ("pg", pg["PGPASSWORD"].encode()),
        ("gateway", login["POSQL_PASSWORD"].encode()),
    ]:
        path = mount / name
        path.write_bytes(value)
        path.chmod(0o444)
    return mount


@contextmanager
def image_gateway(image_id, cid, folder, tds, pg, login, cert, catalog=CATALOG):
    mount = mounts(folder, tds, pg, login, catalog)
    settings = dict(POSQL_MODE="staging", POSQL_BIND="0.0.0.0", POSQL_HEALTH_PORT="8080",
                    POSQL_USER="lab", POSQL_PFX="/run/lab/gateway.pfx",
                    POSQL_PASSWORD_FILE="/run/lab/gateway", POSQL_PFX_PASSWORD_FILE="/run/lab/pfx",
                    PGUSER="posql_reader", PGDATABASE="postgres", PGHOST=g4.HOST,
                    PGPASSWORD_FILE="/run/lab/pg", POSQL_PG_CA="/run/lab/pg.pem",
                    POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE="/run/lab/catalog.toml",
                    POSQL_PROFILE="1")
    env = [part for k, v in settings.items() for part in ("-e", f"{k}={v}")]
    gateway = docker("run", "--pull=never", "-d", "--network", f"container:{cid}",
                     "--read-only", "--cap-drop=ALL", "--security-opt", "no-new-privileges",
                     "--mount", f"type=bind,src={mount},dst=/run/lab,readonly", *env, image_id)
    try:
        g4.eventually(lambda: "PoSQL health on " in docker("logs", gateway),
                      "gateway did not verify the mounted catalog")
        get_health(cid, "/ready", 200)
        client = login | dict(POSQL_PORT=docker("port", cid, "1433/tcp").rsplit(":", 1)[1],
                              SSL_CERT_FILE=str(cert / "ca.pem"))
        yield gateway, client
    finally:
        docker("rm", "-fv", gateway)


def check_image(image, out):
    from g81_lab import tls_evidence
    require(not out.exists(), "choose a fresh report")
    image_id = docker("image", "inspect", "--format", "{{.Id}}", image)
    with tempfile.TemporaryDirectory() as tmp, postgres(publish_tds=True) as (cid, pg):
        folder = Path(tmp)
        pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
        declare_schema(cid)
        with image_gateway(image_id, cid, folder, tds, pg, login, cert) as (gateway, client):
            evidence = {}
            for mode in ("linq", "dapper", "tedious"):
                cmd = ["node", TEDIOUS] if mode == "tedious" else dotnet(mode)
                lines = sp.check_output(cmd, env=lab_env() | client, text=True, timeout=60)
                cases = [json.loads(line) for line in lines.splitlines()]
                require(len(cases) == (11 if mode == "tedious" else 10)
                        and {r["code"] for r in cases} >= {"R01", "R02", "R03"}
                        and all(r["metadata"] for r in cases), "missing image results")
                evidence[mode] = len(cases)
                g4.connections(cid, 0, seconds=5)
            tls = tls_evidence(get_health(cid, "/metrics", 200))
            require(sum(tls["suites"].values()) == 3, "expected three TLS clients")

            bounds = TEDIOUS.with_name("boundaries.mjs")
            admin(cid, """
                INSERT INTO public.customers(customer_id) VALUES (-2147483648), (2147483647);
                INSERT INTO public.customers(customer_id) SELECT generate_series(4, 999);
            """)
            edges = json.loads(sp.check_output(["node", bounds], env=lab_env() | client,
                                               text=True, timeout=45))
            require(edges == dict(nullInt=True, extremes=True, duplicateInit=50001, recovered=True,
                                  top=1000, partial=1000, overflow=50002, closed=True),
                    "incomplete RPC or streaming boundary checks")
            admin(cid, "DELETE FROM public.customers WHERE customer_id NOT BETWEEN 1 AND 3")
            g4.connections(cid, 0, seconds=5)
            drift = [
                ("collation", 'ALTER TABLE public.regions ALTER COLUMN region_code TYPE varchar(50) COLLATE "C"',
                 'ALTER TABLE public.regions ALTER COLUMN region_code TYPE varchar(50) COLLATE "default"'),
                ("nullable", "ALTER TABLE public.regions ALTER COLUMN is_active DROP NOT NULL",
                 "ALTER TABLE public.regions ALTER COLUMN is_active SET NOT NULL"),
                ("inherited_write", "CREATE ROLE region_writer; GRANT UPDATE ON public.regions TO region_writer;"
                 " GRANT region_writer TO posql_reader", "REVOKE region_writer FROM posql_reader"),
            ]
            for _, invalidate, restore in drift:
                admin(cid, invalidate)
                get_health(cid, "/ready", 503)
                admin(cid, restore)
                get_health(cid, "/ready", 200)

            # Exercise a renamed replacement and same-session statement reuse.
            class Image:
                def get(self, path, expected=200):
                    return get_health(cid, path, expected)

            service = Image()
            service.client = client
            checks = live_checks(cid, service)
            docker("stop", "--time", "15", gateway)
            require(docker("inspect", "-f", "{{.State.ExitCode}}", gateway) == "0",
                    "unclean image shutdown")
            raw = sp.check_output([*DOCKER, "logs", gateway], stderr=sp.STDOUT,
                                  text=True, env=docker_env())
            hits = [int(x) for x in re.findall(r"profile=pg [^\n]* select_hit=([01])", raw)]
            require(hits[-3:] == [0, 1, 0], "stale statement after OID replacement")
            save(out, dict(image=image_id, passed=True, profile="catalog-v1",
                           sha256=hashes({key: path for key, path in FILES.items() if key != "gateway"}
                                         | {"runner": Path(__file__), "boundaries": bounds}),
                           rpc=edges, invalidated=[case[0] for case in drift],
                           reads=evidence, live=checks, oid_select_hit=hits[-3:], tls=tls))
            print("PASS G9.1 image", image_id)



if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    check_image(args.image, args.out)
