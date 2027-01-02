"""G9.10 plan. Verify EF capture, independent PostgreSQL outputs and optional TLS against G9.9."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import select
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ORM = HERE.parents[1] / "tests/clients/orm"
sys.path.insert(0, str(ORM))
import fixture95
from g91 import g4, g7_lab, require
from smoke import admin, lab_env, postgres

GATEWAY = "f45ef395e39bf298ce6734097dfabd0514f09ed04da92cc090d618d0afbefc0f"
CATALOG = fixture95.CATALOG.with_name("lab-v9.toml")
EF_CLIENT = "bin/Release/net10.0/PoSQL.Orm.dll"


def inventory():
    subprocess.run(["sha256sum", "--check", "--quiet", "inputs.sha256"], cwd=HERE, check=True)
    cases = json.loads((HERE / "cases.json").read_text())["cases"]
    return cases


def build_client(folder):
    for name in ("PoSQL.Orm.csproj", "packages.lock.json"):
        shutil.copyfile(ORM / "efcore" / name, folder / name)
    for name in ("cases.json", "commands.jsonl"):
        shutil.copyfile(HERE / name, folder / name)
    shutil.copyfile(HERE / "linq.cs", folder / "Program.cs")
    (folder / "offline").mkdir()
    for cmd in (["dotnet", "restore", "--locked-mode", "--source", "offline", "-p:NuGetAudit=false"],
                ["dotnet", "build", "-c", "Release", "--no-restore"]):
        subprocess.run(cmd, cwd=folder, env=lab_env(), check=True, timeout=120)
    commands = subprocess.check_output(["dotnet", EF_CLIENT], cwd=folder, env=lab_env(), timeout=120)
    require(commands == (HERE / "commands.jsonl").read_bytes(), "offline EF command drift")
    (folder / "actual.jsonl").write_bytes(commands)
    subprocess.run(["dotnet", EF_CLIENT, "--edges"], cwd=folder, env=lab_env(), check=True, timeout=120)


def probe(folder, binary, cid, pg, cases, client_dir):
    require(sha256(binary.read_bytes()).hexdigest() == GATEWAY, "expected G9.9 release 4d7da84")
    if client_dir is None:
        client_dir = folder
        build_client(client_dir)
    else:
        for name in ("cases.json", "commands.jsonl"):
            require((client_dir / name).read_bytes() == (HERE / name).read_bytes(), f"stale {name}")
    records = [json.loads(s) for s in (HERE / "compiler-v9.jsonl").read_text().splitlines()]
    records = [r for r in records if r["id"].startswith("R")]
    pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
    pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(CATALOG))
    with g4.gateway(cert, pg, tds, login, binary=binary) as service:
        service.get("/ready")
        start = service.metric("queries_started_total")
        accepted = []
        with subprocess.Popen(["dotnet", EF_CLIENT, "--lab"],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                              cwd=client_dir, text=True, env=lab_env() | service.client) as client:
            try:
                for case, record in zip(cases, records, strict=True):
                    key = case["id"]
                    require(record["id"] == key, "case order")
                    require(select.select([client.stdout], [], [], 30)[0], f"timeout {key}")
                    line = client.stdout.readline()
                    require(line, f"EF failed {key}")
                    item = json.loads(line)
                    if record["v9"]["compiled"]:
                        expected = {"id": key, "result": case["rows"]}
                        accepted.append(key)
                    else:
                        expected = {"id": key, "error": 50001}
                    require(json.dumps(item, sort_keys=True) == json.dumps(expected, sort_keys=True),
                            f"unexpected EF outcome {key}")
                    require(service.metric("queries_started_total") == start + len(accepted),
                            f"unexpected executor count {key}")
                    if key == "R73.01":
                        g4.connections(cid, 1)
                    print(key, file=client.stdin, flush=True)
                client.stdin.close()
                require(client.wait(timeout=15) == 0 and not client.stdout.read(), "extra EF calls")
            finally:
                if client.poll() is None:
                    client.kill()
        g4.connections(cid, 0, seconds=5)
        service.get("/ready")
        require(service.metric("queries_started_total") == start + len(accepted), "final PG count")
        print("G9.9 EF/TLS", len(accepted), "correct,", len(cases) - len(accepted), "rejected 50001")
        print("Accepted", accepted)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, help="Optional G9.9 release from 4d7da84")
    parser.add_argument("--reference", type=Path, help="Rust probe built by preflight.sh")
    parser.add_argument("--build-client", type=Path, help="Build and check EF offline, then exit")
    parser.add_argument("--client-dir", type=Path, help="Reuse the client built by preflight.sh")
    args = parser.parse_args()
    cases = inventory()
    if args.build_client:
        if args.reference or args.binary or args.client_dir:
            parser.error("--build-client is offline only")
        build_client(args.build_client)
        sys.exit(0)
    with postgres() as (cid, pg):
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PostgreSQL 17.12")
        fixture95.install(cid)
        if args.reference:
            subprocess.run([args.reference.resolve()], check=True, env=lab_env() | pg, timeout=25)
        if args.binary:
            with tempfile.TemporaryDirectory() as path:
                probe(Path(path), args.binary.resolve(), cid, pg, cases, args.client_dir)
