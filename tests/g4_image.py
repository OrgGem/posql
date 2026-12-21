#!/usr/bin/env python3
"""Send the three-row SqlClient workload through the actual non-root image."""
from pathlib import Path
import argparse
import secrets
import subprocess as sp
import tempfile

from g4 import HOST, check, connections, held, identity, install_pg_certs, probe, tls_profile
from smoke import CLIENT, docker, postgres


def verify(image):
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
            "-e", "POSQL_USER=lab", "-e", "POSQL_PFX=/run/posql/gateway.pfx",
            "-e", "POSQL_PASSWORD_FILE=/run/posql/gateway",
            "-e", "POSQL_PFX_PASSWORD_FILE=/run/posql/pfx",
            "-e", "PGUSER=posql_reader", "-e", "PGDATABASE=postgres",
            "-e", f"PGHOST={HOST}", "-e", "PGPASSWORD_FILE=/run/posql/pg",
            "-e", "POSQL_PG_CA=/run/posql/pg-ca.pem", image_id)
        try:
            client = dict(POSQL_USER="lab", POSQL_PASSWORD=password,
                          POSQL_PORT=docker("port", cid, "1433/tcp").rsplit(":", 1)[1],
                          SSL_CERT_FILE=str(frontend / "ca.pem"))
            with held(client) as read:
                connections(cid, 1)
                probe(client, "replay")
                read()
            connections(cid, 0)
            docker("stop", "--time", "15", gateway)
            check(docker("inspect", "-f", "{{.State.ExitCode}}", gateway) == "0",
                  "gateway did not stop cleanly")
        finally:
            docker("rm", "-fv", gateway)
    print(f"PASS CI-04 SqlClient -> gateway image -> PostgreSQL TLS, image={image_id}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image")
    verify(parser.parse_args().image)
