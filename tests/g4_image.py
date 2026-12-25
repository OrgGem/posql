#!/usr/bin/env python3
"""Send the requested SqlClient workload through the actual non-root image."""
from pathlib import Path
import argparse
import secrets
import subprocess as sp
import tempfile

from g4 import HOST, check, connections, held, identity, install_pg_certs, probe, tls_profile
from smoke import CLIENT, docker, lab_env, postgres


def verify(image, *, sales=False, tls_out=None):
    image_id = docker("image", "inspect", "--format", "{{.Id}}", image)
    sp.run(["dotnet", "restore", "--locked-mode", CLIENT], check=True)
    sp.run(["dotnet", "build", "--no-restore", CLIENT], check=True)
    with tempfile.TemporaryDirectory() as tmp, postgres(publish_tds=True) as (cid, pg):
        root = Path(tmp)
        upstream, frontend = root / "pg", root / "tds"
        identity(upstream)
        cert = identity(frontend)
        install_pg_certs(cid, upstream, frontend)
        tls_profile(cid, "good")
        password = secrets.token_hex(24)

        profile = []
        if sales:
            import g7_pg
            g7_pg.fixture(cid)
            profile = ["-e", "POSQL_SQL_PROFILE=sales-v2"]

        # Only the isolated mount is visible to UID 65532, never the CA private keys.
        mount = root / "mount"
        mount.mkdir()
        mount.chmod(0o755)
        for name, value in [
            ("pg-ca.pem", (upstream / "ca.pem").read_bytes()),
            ("gateway.pfx", (frontend / "server.pfx").read_bytes()),
            ("pfx", cert["POSQL_PFX_PASSWORD"].encode()),
            ("pg", pg["PGPASSWORD"].encode()),
            ("gateway", password.encode()),
        ]:
            path = mount / name
            path.write_bytes(value)
            path.chmod(0o444)

        # The PG container owns both ephemeral loopback port mappings. Sharing
        # its network namespace keeps the backend connection on 127.0.0.1.
        gateway = docker(
            "run", "--pull=never", "-d", "--network", f"container:{cid}",
            "--read-only", "--cap-drop=ALL", "--security-opt", "no-new-privileges",
            "--mount", f"type=bind,src={mount},dst=/run/posql,readonly",
            "-e", "POSQL_MODE=staging", "-e", "POSQL_BIND=0.0.0.0",
            "-e", "POSQL_HEALTH_PORT=8080",
            "-e", "POSQL_USER=lab", "-e", "POSQL_PFX=/run/posql/gateway.pfx",
            "-e", "POSQL_PASSWORD_FILE=/run/posql/gateway",
            "-e", "POSQL_PFX_PASSWORD_FILE=/run/posql/pfx",
            "-e", "PGUSER=posql_reader", "-e", "PGDATABASE=postgres",
            "-e", f"PGHOST={HOST}", "-e", "PGPASSWORD_FILE=/run/posql/pg",
            "-e", "POSQL_PG_CA=/run/posql/pg-ca.pem", *profile, image_id)
        try:
            client = dict(POSQL_USER="lab", POSQL_PASSWORD=password,
                          POSQL_PORT=docker("port", cid, "1433/tcp").rsplit(":", 1)[1],
                          SSL_CERT_FILE=str(frontend / "ca.pem"))
            with held(client) as read:
                connections(cid, 1)
                if sales:
                    sp.run(["dotnet", CLIENT / "bin/Debug/net10.0/PoSQL.Smoke.dll", "sales", "small"],
                           env=lab_env() | client, timeout=30, check=True)
                else:
                    probe(client, "replay")
                read()
            connections(cid, 0)
            if tls_out is not None:
                from g81_lab import tls_evidence
                from g5_load import save

                # Observe the same two SqlClient connections from the PG
                # namespace. The image never publishes the health listener.
                raw = docker("exec", cid, "bash", "-ec",
                             "exec 3<> /dev/tcp/127.0.0.1/8080; "
                             "printf 'GET /metrics HTTP/1.1\\r\\nHost: localhost\\r\\n"
                             "Connection: close\\r\\n\\r\\n' >&3; cat <&3")
                evidence = tls_evidence(raw)
                check(sum(evidence["suites"].values()) >= 2, "both SqlClient connections required")
                save(tls_out, dict(image=image_id, profile="sales-v2" if sales else "customers-v1",
                                   **evidence))
            docker("stop", "--time", "15", gateway)
            check(docker("inspect", "-f", "{{.State.ExitCode}}", gateway) == "0",
                  "gateway did not stop cleanly")
        finally:
            docker("rm", "-fv", gateway)
    case = "OPS-07" if sales else "CI-04"
    print(f"PASS {case} SqlClient -> gateway image -> PostgreSQL TLS, image={image_id}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image")
    parser.add_argument("--sales", action="store_true", help="exercise sales-v2 on fixture F")
    parser.add_argument("--tls-out", type=Path, help="require G8.1 negotiated suite counters")
    args = parser.parse_args()
    verify(args.image, sales=args.sales, tls_out=args.tls_out)
