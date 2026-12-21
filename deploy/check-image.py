#!/usr/bin/env python3
"""Check a local image using generated credentials, no network, no database."""

import argparse
import json
from pathlib import Path
import secrets
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests"))
from smoke import certs, docker


def check(image, revision):
    metadata = json.loads(docker("image", "inspect", image))[0]
    config = metadata["Config"]
    if config["User"] != "65532:65532" or config["Entrypoint"] != ["/usr/local/bin/posql-server"]:
        raise RuntimeError("Unexpected user or entrypoint")
    if config.get("ExposedPorts") != {"1433/tcp": {}}:
        raise RuntimeError("Unexpected exposed ports")
    if any(not entry.startswith("PATH=") for entry in (config.get("Env") or [])):
        raise RuntimeError("Unexpected variables in image")
    actual = config["Labels"]["org.opencontainers.image.revision"]
    if revision and actual != revision:
        raise RuntimeError("Revision label does not match checkout")
    image_id = metadata["Id"]
    print(f"Image ID {image_id} revision={actual} bytes={metadata['Size']} user={config['User']}")
    with tempfile.TemporaryDirectory() as tmp:
        directory = Path(tmp)
        credential = certs(directory)
        # The parent is mode 0700. Only the child directory is mounted, so the
        # gateway cannot read the CA private key, the unencrypted key or CSR.
        mount = directory / "mount"
        mount.mkdir()
        mount.chmod(0o755)
        for name in ["server.pfx", "ca.pem"]:
            (directory / name).rename(mount / name)
        for name, value in [("pfx", credential["POSQL_PFX_PASSWORD"]),
                            ("gateway", secrets.token_hex(24)), ("pg", secrets.token_hex(24))]:
            (mount / name).write_text(value)
        for path in mount.iterdir():
            path.chmod(0o444)
        common = [
            "run", "--pull=never", "--detach", "--network", "none", "--read-only",
            "--security-opt", "no-new-privileges", "--cap-drop=ALL",
            "--mount", f"type=bind,src={mount},dst=/run/posql,readonly",
            "-e", "POSQL_MODE=staging", "-e", "POSQL_USER=lab",
            "-e", "POSQL_PFX=/run/posql/server.pfx", "-e", "PGHOST=127.0.0.1",
            "-e", "PGUSER=reader", "-e", "PGDATABASE=postgres",
            "-e", "POSQL_PASSWORD_FILE=/run/posql/gateway",
            "-e", "PGPASSWORD_FILE=/run/posql/pg",
            "-e", "POSQL_PFX_PASSWORD_FILE=/run/posql/pfx",
        ]
        # A broken linker or unreadable files must not count as a policy pass.
        cid = docker(*common, image_id)
        try:
            until = time.monotonic() + 15
            while docker("inspect", "-f", "{{.State.Running}}", cid) == "true":
                if time.monotonic() >= until:
                    raise RuntimeError("Container started without a staging CA")
                time.sleep(.2)
            state = docker("inspect", "-f", "{{.State.ExitCode}}", cid)
            if state != "1" or "POSQL_PG_CA" not in logs(cid):
                raise RuntimeError("Expected a missing PostgreSQL CA error")
        finally:
            docker("rm", "-fv", cid)
        cid = docker(*common, "-e", "POSQL_PG_CA=/run/posql/ca.pem", image_id)
        try:
            until = time.monotonic() + 15
            while "PoSQL listening on 127.0.0.1:1433" not in logs(cid):
                if time.monotonic() >= until:
                    raise RuntimeError("Container failed to start")
                time.sleep(.2)
            docker("stop", "--time", "15", cid)
            if docker("inspect", "-f", "{{.State.ExitCode}}", cid) != "0":
                raise RuntimeError("Expected a clean SIGTERM shutdown")
        finally:
            docker("rm", "-fv", cid)
    print("PASS CI-04 image policy, missing CA, read-only startup and SIGTERM")


def logs(cid):
    # Docker sends the server's stderr separately. Capture both streams locally
    # without publishing unfiltered logs to the build report.
    import subprocess
    from smoke import DOCKER, docker_env

    return subprocess.check_output([*DOCKER, "logs", cid], env=docker_env(), text=True,
                                   stderr=subprocess.STDOUT)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image")
    parser.add_argument("--revision")
    args = parser.parse_args()
    check(args.image, args.revision)
