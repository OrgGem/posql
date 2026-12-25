#!/usr/bin/env python3
"""Run the non-scoring G8.1 lab inventory. Keep raw output outside the evidence tree."""
import argparse
import os
from pathlib import Path
import re
import shlex
import subprocess as sp
import tempfile
import time

from g5_load import ROOT, RELEASE, hashes, iso, require, save
from g8_lab import CRITERIA
from g8_verify import read
from smoke import certs, lab_env


IGNORED = dict(postgres_stalled_tls="g4", postgres_stalled_page="g4",
               postgres_stalled_join="g7-lab", postgres_sales="sales-l",
               postgres_sales_million="million", postgres_customer_limits="limits",
               postgres_pages="customers", measure_compile="compile")


def checks():
    # Arguments here are templates. Expand *after* splitting, with no shell.
    yield "format", "cargo fmt --all --check"
    yield "clippy", "cargo clippy --locked --workspace --all-targets -- -D warnings"
    yield "rust", "cargo test --locked --workspace --all-targets"
    yield "doctest", "cargo test --locked --workspace --doc"
    yield "python", "python3 -m unittest discover -s tests -v"
    for wf in sorted((ROOT/".github/workflows").glob("*.yml")):
        yield "lint-"+wf.stem, "docker --host=unix:///var/run/docker.sock run --rm --pull=never " \
                              f"--network none -i rhysd/actionlint:1.7.9 - < {wf.relative_to(ROOT)}"
    yield "release", ("cargo build --locked --release --bin posql-server --example pg_load "
                      "--example sales_load --example compiler_sql --example response_bench")
    yield "restore", "dotnet restore --locked-mode tests/clients/dotnet"
    yield "dotnet", "dotnet build --no-restore tests/clients/dotnet"
    yield "client", "dotnet build --no-restore -c Release tests/clients/dotnet"
    yield "compile", ("cargo test --release --locked -p posql-compiler --lib tests::measure_compile "
                      "-- --ignored --exact --nocapture")
    yield "response", "{release}/examples/response_bench"
    yield "response-tls", "{release}/examples/response_bench --tls"
    yield "pg", "bash .agents/skills/posql-db/scripts/check.sh pg"
    yield "reference", "bash pg-reference (docs/acceptance.md)"
    yield "smoke", "python3 tests/smoke.py"
    yield "g4", "python3 tests/g4.py"
    yield "default", "python3 tests/load.py > {out}/legacy/load-default.json"
    yield "ci", "python3 tests/load.py --warmup 3 --duration 8 > {out}/legacy/load-ci.json"
    yield "compiler-sql", ("python3 tests/g81_sql.py --binary {release}/examples/compiler_sql "
                           "--out {out}/plans/compiler-sql.json")
    yield "direct-sql", ("python3 tests/g81_pg.py --out {out}/plans --direct-only "
                         "--pg-load {release}/examples/pg_load --sales-load {release}/examples/sales_load")
    for version in (5, 6, 7):
        v = f"g{version}"
        base = f"--g{version-1} {{g{version-1}}}"
        dest = {5: "legacy/g5-lab", 6: "legacy/lab", 7: "lab"}[version]
        yield v+"-lab", f"python3 tests/{v}_lab.py {base} --out {{out}}/{dest}.json"
        if version == 7:
            yield "g7-functional-quick", "python3 tests/g7_lab.py --quick"
        for mode in (("probe",) if version == 5 else ("probe", "quick")):
            yield v+"-"+mode, f"python3 tests/{v}_load.py {mode} {base} --out {{out}}/extra/{v}-{mode}"
    yield "diagnose", "python3 tests/g7_diagnose.py --baseline {old} --out {out}/diagnosis/legacy.json"
    yield "profile-before", ("python3 tests/g7_diagnose.py --g81 --baseline {g7} --candidate {g8} "
                             "--out {out}/diagnosis/g7-g8.json")
    yield "profile-after", ("python3 tests/g7_diagnose.py --g81 --baseline {g8} "
                            "--out {out}/diagnosis/pg.json")
    yield "customers", "python3 tests/g6_pg.py --out {out}/plans/customers.json"
    yield "sales-l", "python3 tests/g7_pg.py --out {out}/plans/sales-l.json"
    yield "million", ("python3 tests/g7_pg.py --million --baseline {g7src} "
                      "--baseline-target {g7target} --out {out}/plans")
    yield "limits", "python3 tests/g81_pg.py --out {out}/plans --baseline-target {g8target}"
    yield "g8-quick", "python3 tests/g8_lab.py --quick"
    yield "g8-lab", "python3 tests/g8_lab.py --g7 {g7} --out {out}/functional"
    yield "g81-lab", "python3 tests/g81_lab.py --g7 {g7} --out {out}"
    yield "quick", "python3 tests/g8_load.py quick --g7 {g7} --out {out}/quick"
    yield "source-build", ("docker --host=unix:///var/run/docker.sock build --secret id=cargo_ca,src={ca} "
                           "--build-arg REVISION={revision} --progress=plain -t posql:g81 .")
    for kind, image in (("source", "posql:g81"), ("offline", "posql:g81-offline")):
        if kind == "offline":
            yield "offline-build", "sh deploy/build-local.sh " + image
        yield kind+"-image", "python3 deploy/check-image.py "+image+(
            " --revision {revision}" if kind == "source" else "")
        for profile in ("customers", "sales"):
            name = kind+"-"+profile
            yield name, (f"python3 tests/g4_image.py {image} " + ("--sales " if profile == "sales" else "")
                         + f"--tls-out {{out}}/functional/{name}.json")


def reference(log):
    doc = (ROOT/"docs/acceptance.md").read_text().split("## Chạy lại phần PostgreSQL")[1]
    script = doc.split("```bash\n")[1].split("\n```")[0]
    expected = doc.split("```text\n")[1].split("\n```")[0]
    actual = sp.check_output(["bash", "-ec", script], text=True, stderr=log)
    require(actual.strip() == expected, "SQL reference mismatch")
    print("PASS pg-reference.sql", file=log)
    return 0


def run_check(name, template, params, log):
    if name == "reference":
        return reference(log)
    command, _, output = template.partition(" > ")
    command, _, input_path = command.partition(" < ")
    args = [part.format(**params) for part in shlex.split(command)]
    env = os.environ.copy()
    with tempfile.TemporaryDirectory() as tmp:
        if name in ("response", "response-tls"):
            env = lab_env() | certs(Path(tmp)) | {"SSL_CERT_FILE": tmp+"/ca.pem"}
        if name == "smoke":
            env.update(POSQL_PG_CA="/nonexistent-staging-ca", PGPASSWORD_FILE="/nonexistent-staging-password")
        with open(input_path or os.devnull, "rb") as source:
            if output:
                with open(output.format(**params), "w") as dest:
                    return sp.call(args, stdin=source, stdout=dest, stderr=log, env=env)
            return sp.call(args, stdin=source, stdout=log, stderr=sp.STDOUT, env=env)


def revision():
    require(not sp.check_output(["git", "status", "--porcelain"], cwd=ROOT), "dirty checkout")
    return sp.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()


def run(args):
    require(Path.cwd() == ROOT, "run from repo root")
    out = args.out.resolve()
    logs = args.logs.resolve()
    require(not logs.is_relative_to(out), "keep raw logs outside publishable evidence")
    logs.mkdir(parents=True, exist_ok=True)
    for sub in ("legacy", "diagnosis", "extra", "plans"):
        (out/sub).mkdir(parents=True, exist_ok=True)
    history = out/"checks.json"
    report = dict(revision=revision(), criteria=CRITERIA, started_utc=iso(),
                  controls=hashes({k: getattr(args, k) for k in ("g4", "g5", "g6", "g7", "g8", "old")}),
                  checks={})
    if history.exists():
        old = read(out, "checks.json")
        require(args.resume and all(old[k] == report[k] for k in ("controls", "revision", "criteria")),
                "resume requires same revision and controls")
        report = old
    params = vars(args) | dict(revision=report["revision"], release=RELEASE)
    for name, cmd in checks():
        results = report["checks"].setdefault(name, [])
        if results and results[-1]["exit"] == 0:
            continue
        require(revision() == report["revision"], "source changed")
        print(iso(), name, flush=True)
        start = time.monotonic()
        path = logs/f"{name}-{len(results)+1}.log"
        attempt = dict(command=cmd, start=iso(), exit=None)
        results.append(attempt)
        save(history, report)
        with path.open("x") as log:
            code = run_check(name, cmd, params, log)
        attempt.update(exit=code, seconds=round(time.monotonic()-start, 2),
                       log_sha256=hashes({"log": path})["log"])
        if name == "rust":
            status = re.findall(r"^test ([\w:]+) \.\.\. (ok|ignored)", path.read_text(), re.M)
            attempt["ignored"] = sorted(t.split("::")[-1] for t, state in status if state == "ignored")
            attempt["passed"] = sorted(t for t, state in status if state == "ok")
        if name == "python":
            match = re.search(r"^Ran (\d+) tests? in ", path.read_text(), re.M)
            attempt["passed"] = int(match[1]) if match else 0
        save(history, report)
        require(code == 0, f"{name} exited {code}, inspect {path}")
    require(revision() == report["revision"], "source changed")
    report["ignored"] = IGNORED
    save(out/"functional/coverage.json", report)
    print("PASS G8.1 regression and both images", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("out", "logs", "g4", "g5", "g6", "g7", "g8", "old", "g7src", "g7target", "g8target"):
        parser.add_argument("--"+arg, type=Path, required=True)
    parser.add_argument("--ca", default="/etc/ssl/certs/ca-certificates.crt")
    parser.add_argument("--resume", action="store_true", help="preserve earlier failures and skip passed checks")
    run(parser.parse_args())
