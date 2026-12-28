#!/usr/bin/env python3
"""BENCH-96 S5. Invoke in the same pinned worktree after pausing at 21/200."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile


def require(ok, message):
    if not ok:
        raise ValueError(message)


def read(path):
    return json.loads(path.read_bytes())


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def changed(value):
    return ("1" if value[0] == "0" else "0") + value[1:]


def inspect_pause(src):
    manifest = read(src / "manifest.json")
    progress = read(src / "progress.json")
    plan = manifest["plan"]
    require((manifest["schema"], manifest["profile"], manifest["stage"], len(plan))
            == (4, "g96:regression", 5, 200), "expected the S5 regression profile")
    require((progress["phase"], progress["done"], progress["total"], progress["step"])
            == ("paused", 21, 200, plan[20]), "expected a pause at 21/200")
    require([p["group"] for p in plan[:22]] == [1]*13 + [2]*9
            and [p["side"] for p in plan[19:22]] == ["pg", "A", "B"]
            and plan[20]["code"] == "R35", "unexpected group boundary")
    attempts = read(src / "attempts.json")
    require(len(attempts) == 1 and attempts[0]["resume"] is False
            and read(src / "failure-1.json")["progress"] == progress
            and not (src / "checksums.json").exists(), "not the first interrupted attempt")
    require(sorted(p.name for p in src.glob("group-*")) == ["group-1.json", "group-1.sha256"],
            "only the first group may be committed")
    require([r["step"] for r in read(src / "group-1.json")] == plan[:13], "wrong completed group")
    digest = sha(src / "group-1.json")
    identity = sha(src / "manifest.json") + sha(src / "fixture.json") + digest
    require(hashlib.sha256(identity.encode()).hexdigest() == (src / "group-1.sha256").read_text(),
            "original group seal mismatch")
    return dict(progress=progress, completed_group=digest, rejected={})


def mutate(path, keys, edit):
    data = read(path)
    target = data
    for key in keys[:-1]:
        target = target[key]
    last = keys[-1]
    new = edit(target[last])
    require(new != target[last], "ineffective mutation")
    target[last] = new
    path.write_text(json.dumps(data, separators=(",", ":")))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("runner", "dir", "bins", "out"):
        parser.add_argument("--" + arg, type=Path, required=True)
    args = parser.parse_args()
    src, out = args.dir.resolve(strict=True), args.out.resolve()
    require(not out.is_relative_to(src) and not out.exists(), "use a new output outside the paused run")
    report = inspect_pause(src)
    mismatch = "completed or mismatched run"
    cases = [
        ("revision", "manifest", ["inputs", "revisions", "B"], changed, mismatch),
        ("binary_hash", "manifest", ["inputs", "hashes", "B"], changed, mismatch),
        ("path", "manifest", ["plan", 20, "client"], lambda _: "linq", mismatch),
        ("profile", None, None, None, mismatch),
        ("args", "manifest", ["plan", 20, "args", 0], lambda n: n + 1, mismatch),
        ("operation", "manifest", ["plan", 20, "code"], lambda _: "R37", mismatch),
        ("machine", "manifest", ["inputs", "machine"], changed, mismatch),
        ("dataset", "fixture", ["order_lines", 1], changed, "different lab data"),
        ("samples", "group-1", [0, "sample", "samples_us", 0], lambda n: n + 1, "group checksum mismatch"),
    ]
    for name, file, keys, edit, expected in cases:
        with tempfile.TemporaryDirectory(dir=src.parent) as tmp:
            dest = shutil.copytree(src, Path(tmp) / "run")
            (dest / "pause").touch()  # Bound the run if a rejection regresses.
            if file:
                mutate(dest / (file + ".json"), keys, edit)
            profile = "g96:quick" if name == "profile" else "g96:regression"
            cmd = [args.runner.resolve(), "resume", profile, "5", args.bins, dest]
            run = subprocess.run(cmd, capture_output=True, text=True)
            errors = run.stderr.strip().splitlines()
            require(run.returncode == 1 and not run.stdout.strip() and errors
                    and errors[-1] == f'Error: "{expected}"'
                    and not any("Traceback" in line or "panicked" in line
                                or line.startswith("Error:") for line in errors[:-1]),
                    f"{name} did not produce the expected refusal ({run.returncode}): {run.stderr[-350:]}")
            if expected == mismatch:
                require(read(dest / "attempts.json") == read(src / "attempts.json")
                        and read(dest / "progress.json") == report["progress"],
                        f"{name} passed the input check")
            else:
                # PostgreSQL must have reached the fixture or group check with no new measurements.
                failed = read(dest / "failure-2.json")["progress"]
                require(failed == read(dest / "progress.json") and failed["phase"] == "setup"
                        and failed["total"] == 200, f"unexpected phase for {name}")
            report["rejected"][name] = expected
            print(f"{name} rejected ({expected})", flush=True)
    require(inspect_pause(src) == {**report, "rejected": {}}, "source changed during checks")
    with out.open("x") as stream:
        json.dump(report, stream, sort_keys=True, indent=2)
        stream.write("\n")


if __name__ == "__main__":
    main()
