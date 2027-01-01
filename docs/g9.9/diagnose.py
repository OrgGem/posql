#!/usr/bin/env python3
"""One unscored LOAD-01 comparison, with the existing Rust stage timers enabled."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import secrets
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path.cwd() / "tests"))
import load
from g7_diagnose import cpu


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("baseline", "candidate", "out"):
        parser.add_argument("--"+key, type=Path, required=True)
    args = parser.parse_args()
    if args.out.exists() or subprocess.check_output(["git", "status", "--porcelain"]):
        raise ValueError("need new destination and clean candidate")
    if "POSQL_SQL_PROFILE" in os.environ or "POSQL_CATALOG_FILE" in os.environ:
        raise ValueError("need default customers-v1")
    config = argparse.Namespace(warmup=1, duration=4)
    data = dict(revision=subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
                scored=False, profile="customers-v1", clients=10, warmup_s=1, duration_s=4,
                client=sha(load.DOTNET), probe=sha(Path(__file__)))
    with tempfile.TemporaryDirectory() as tmp, load.postgres() as (cid, pg), load.monitor(cid) as observer:
        folder = Path(tmp)
        credentials = load.certs(folder) | dict(POSQL_USER="lab", POSQL_PASSWORD=secrets.token_hex(24))
        load.admin(cid, """
          INSERT INTO public.customers
          SELECT id, 'customer-' || id, id FROM generate_series(4, 256) AS id;
          ANALYZE public.customers;
        """)
        driver = load.RELEASE / "examples/pg_load"
        data["driver"] = sha(driver)
        data["direct"] = load.measure(observer, [driver], pg, config, 10)
        for name in ("baseline", "candidate"):
            binary = getattr(args, name)
            before = cpu()
            with tempfile.TemporaryFile(mode="w+") as log:
                with load.gateway(pg, credentials, folder, binary=binary, profile=log) as (server, login):
                    client = load.measure(observer, ["dotnet", load.DOTNET, "load"], login, config, 10, server)
                after = cpu()
                log.seek(0)
                totals = {}
                for line in log:
                    if "profile=" not in line:
                        continue
                    event = dict(p.split("=",1) for p in line.split() if "=" in p)
                    stage = event["profile"]
                    if stage not in ("compile", "pg", "tds"):
                        continue
                    key = stage+"-"+event.get("rows", "all")
                    values = totals.setdefault(key, {})
                    for field, value in event.items():
                        if field.endswith("_us"):
                            values.setdefault(field, []).append(int(value))
            timings = {}
            for key, values in totals.items():
                timings[key] = {field:dict(n=len(v), p95_us=sorted(v)[(95*len(v)+99)//100-1])
                                for field,v in values.items()}
            data[name] = dict(sha256=sha(binary), client=client, stages_including_warmup=timings,
                              cpu={k: after[k]-before[k] for k in before})
    args.out.write_text(json.dumps(data, separators=(",",":"))+"\n")


if __name__ == "__main__":
    main()
