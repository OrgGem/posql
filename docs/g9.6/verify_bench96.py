"""Offline BENCH-96 replay. No gateway, driver, container or live database needed."""
from collections import Counter
import gzip
from hashlib import sha256
import json
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys
import tempfile
import tomllib
from unittest.mock import patch

if not __debug__:
    raise RuntimeError("verification requires assertions enabled")

SPEC = "4f6171a27aab2fb27f0c376e289f7649434b4d410996f078c04bd5f76f28cf17"
CLIENT = "tests/clients/orm/efcore/bin/Release/net10.0/PoSQL.Orm.dll"
COUNTS = {
    "quick": (3, 12, 21, 27, 30, 30, 30),
    "control": (13, 0, 0, 0, 0, 0, 13),
    "regression": (0, 0, 0, 0, 0, 200, 200),
    "full": (0, 0, 0, 0, 0, 0, 358),
}
# Same seven tables, row counts and per-table digests as G9.5 quick0, reg5 and full6.
FIXTURES = {
    1000: "ec377953526e9a9175f7c4dada1734099e37e3849f4cccec949cdc60c279e9b5",
    10000: "8f798309d87edbd4de79c273b039bd49e1bb05c610b77f6a6fe2755cf46c1e10",
    100000: "b83c9cbf59a121615b85849cd97db8204dfea5583b0d8fed125aed7dfb603211",
}


def unique(pairs):
    data = dict(pairs)
    assert len(data) == len(pairs), "duplicate JSON key"
    return data


def load(path):
    return json.loads(path.read_bytes(), object_pairs_hook=unique)


def same(actual, expected, message):
    # In particular, a boolean is not a count and JSON null is not zero.
    def canonical(value):
        return json.dumps(value, sort_keys=True, allow_nan=False)
    assert canonical(actual) == canonical(expected), message


def sha(path):
    with path.open("rb") as stream:
        digest = sha256()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
        return digest.hexdigest()


def workload(root):
    spec = root / "tests/performance/workloads/g96.toml"
    assert sha(spec) == sha(root / "docs/g9.6/bench.toml") == SPEC
    config = tomllib.loads(spec.read_text())
    # G9.5 has modules with the same names. Avoid reusing or replacing its helpers.
    with (patch.dict(sys.modules), patch.object(sys, "path", sys.path.copy()),
          patch.object(sys, "dont_write_bytecode", True)):
        sys.modules.pop("recheck", None)
        sys.path.insert(0, str(root / "docs/g9.6"))
        helper = runpy.run_path(str(root / "docs/g9.6/check_scales.py"))
    oracles = {}
    for scale, n in config["orders"].items():
        args, answers = helper["arguments"](n), helper["expected"](n)
        for code, case in config["cases"].items():
            params = case["args"] if "args" in case else case["by_scale"][scale]
            assert params == args[code] and len(answers[code]) == case["rows"]
            query = "R16" if code in ("R16v5", "R16v6") else code
            data = dict(id=query, args=params, rows=answers[code])
            oracles[n, code] = sha256(json.dumps(data, ensure_ascii=False).encode()).hexdigest()
    return config, oracles


def schedule(config, profile, stage):
    p = config["profiles"][profile]
    scale = p["scale"]
    assert stage in p["stages"]
    steps, group = [], 0
    for client, codes in sorted(p["cases_by_client"].items()):
        for sessions in sorted(p["sessions"]):
            groups = {}
            for code in codes:
                case = config["cases"][code]
                if case["stage"] <= stage:
                    groups.setdefault((case["format"], case["stage"]), []).append(code)
            for (version, first), members in sorted(groups.items()):
                group += 1
                for code in members:
                    case = config["cases"][code]
                    base = dict(group=group, code=code, format=version, client=client, sessions=sessions,
                                baseline="v5" if version == 5 else f"S{first}", orders=config["orders"][scale],
                                rows=case["rows"], n=None, warm=p["warm_seconds"], duration=p["measure_seconds"],
                                args=case["args"] if "args" in case else case["by_scale"][scale])
                    if p["paired"] and code == members[0]:
                        for pair, order in enumerate(("12", "21", "12"), 1):
                            steps.extend(dict(base, side="A"+side, pair=pair, calibration=True) for side in order)
                    steps.append(dict(base, side="pg" if p["paired"] else "B", pair=0, calibration=False))
                    if p["paired"]:
                        for pair, order in enumerate(config["comparison_order"], 1):
                            steps.extend(dict(base, side=side, pair=pair, calibration=False) for side in order)
    assert len(steps) == COUNTS[profile][stage]
    return steps


def identities(here, rev, config):
    dev = here / "development"
    records = {}
    for i, count in enumerate((420, 444, 480, 504, 516, 516, 516)):
        data = load(dev / f"matrix{i}.json" if i < 6 else here / "matrix96.json")
        assert data["stage"] == i and data["format"] == 6 and data["dirty"] is False
        assert data["reads"] == count and data["cte_reads"] == 16 and data["sessions_after"] == 0
        assert re.fullmatch("[0-9a-f]{40}", data["revision"])
        assert all(re.fullmatch("[0-9a-f]{64}", data["sha256"][k]) for k in ("gateway", "client"))
        records[f"S{i}"] = (data["revision"], data["sha256"]["gateway"], data["sha256"]["client"])
    assert records["S6"][0] == rev
    # The v5 preflight ran from S0, but the frozen gateway came from G9.5.
    old = load(dev / "base-v5.json")
    assert old["revision"] == records["S0"][0] and old["format"] == 5 and old["dirty"] is False
    assert old["reads"] == 420 and old["cte_reads"] == 16 and old["sessions_after"] == 0
    assert old["sha256"]["gateway"] == config["reference_sha256"]
    records["v5"] = (config["reference_gateway"], config["reference_sha256"], old["sha256"]["client"])
    return records


def tools(root):
    # Check the runner's complete source inventory, independently of the manifest.
    names = {"Cargo.lock", "tests/performance/lab.py", "tests/g7_load.py", "tests/g5_load.py",
             "tests/load.py", "tests/smoke.py", "docs/g9.6/check_scales.py", "docs/g9.6/recheck.py",
             "tests/performance/workloads/g95.toml", "tests/performance/workloads/g96.toml"}
    names.update(f"docs/g9.{i}/cases.json" for i in range(2, 7))
    names.update(f"crates/posql-catalog/src/lab-v{i}.toml" for i in range(3, 7))
    names.update(f"tests/clients/orm/{key}" for key in (
        "g91.py", "g92.py", "fixture93.py", "fixture94.py", "fixture95.py", "orders.sql",
        "products.sql", "shipments.sql", "tedious/connection92.mjs", "tedious/g94.mjs",
        "tedious/package-lock.json", "efcore/packages.lock.json"))
    queries = [f"r{i:02}" for i in (6, 12, *range(15, 43))]
    names.update(f"tests/performance/fixtures/{key}.sql"
                 for key in queries + ["scale94", "scale95", "o42", "t1", "t2"])
    assert len(names) == 66, "changed runner inputs"
    return {key: sha(root / key) for key in names}


def check_inputs(settings, binaries, plan, stage, hashes, environment):
    ids = {step["baseline"] for step in plan}
    chosen = {key: binaries[key] for key in ids}
    chosen["B"] = binaries[f"S{stage}"]
    assert settings["revisions"] == {key: data[0] for key, data in chosen.items()}
    assert settings["hashes"] == {key: data[1] for key, data in chosen.items()}
    assert settings["pin_pg"] is True and settings["pg"] == 170012
    assert settings["affinity"].split() == ["Cpus_allowed_list:", "0-4"]
    assert re.fullmatch("[0-9a-f]{64}", settings["machine"])
    assert settings["versions"].keys() == {"node", "dotnet", "python3"}
    assert all(settings["versions"].values())
    runner = settings["tools"]["posql-bench"]
    assert re.fullmatch("[0-9a-f]{64}", runner)
    assert settings["tools"] == {**hashes, CLIENT: chosen["B"][2], "posql-bench": runner}
    for key, value in dict(machine=settings["machine"], versions=settings["versions"], runner=runner).items():
        assert environment.setdefault(key, value) == value, f"changed {key}"


def observation(step, row, oracle):
    same(row["step"], step, "wrong step or argument list")
    assert row.keys() == {"step", "sample"}
    s = row["sample"]
    first = step["client"] != "linq" and step["side"] != "pg"
    vectors = {"workers", "cold_us", "samples_us"} | ({"first_us"} if first else set())
    counters = {"elapsed_us", "setup_ms", "cleanup_us", "rss_kib", "cpu_us",
                "sessions_after", "locks_after", "verified_rows"}
    assert s.keys() == vectors | counters | {"oracle"} and s["oracle"] == oracle
    assert all(type(s[k]) is int and 0 <= s[k] < 2**64 for k in counters)
    assert all(type(s[k]) is list and all(type(x) is int and 0 < x < 2**64 for x in s[k])
               for k in vectors)
    n = len(s["samples_us"])
    assert n == sum(s["workers"]) > 0 and len(s["workers"]) == len(s["cold_us"]) == step["sessions"]
    assert s["verified_rows"] == n * step["rows"] and s["rss_kib"] > 0
    assert s["elapsed_us"] >= step["duration"] * 1_000_000 and s["cleanup_us"] <= 5_000_000
    assert s["sessions_after"] == s["locks_after"] == 0
    values = sorted(s["samples_us"])
    qps = n * 1_000_000.0 / s["elapsed_us"]
    stats = dict(n=n, qps=qps, rows_per_second=qps * step["rows"], p99_diagnostic=n < 1000)
    for p in (50, 95, 99):
        stats[f"p{p}"] = values[(n*p-1)//100]
    if first:
        assert len(s["first_us"]) == n
        assert all(a <= b for a, b in zip(s["first_us"], s["samples_us"]))
        stats["first_p95_us"] = sorted(s["first_us"])[(n*95-1)//100]
    return stats


def cells(plan, stats, hashes):
    i, calibrated, result = 0, {}, []
    while i < len(plan):
        s = plan[i]
        calibration = s["calibration"]
        pairs, median = [], None
        if not calibration and s["side"] != "pg":
            status = "diagnostic"
            i += 1
        else:
            if not calibration:
                i += 1  # PG reference, outside the paired measurements.
            enough = True
            for _ in range(3):
                a, b = stats[i:i+2]
                if plan[i]["side"] in ("A2", "B"):
                    a, b = b, a
                enough &= min(a["n"], b["n"]) >= 100
                pairs.append([b["p95"]/a["p95"], b["qps"]/a["qps"]])
                i += 2
            latencies, throughputs = zip(*pairs)
            median = [sorted(latencies)[1], sorted(throughputs)[1]]
            if calibration:
                ok = (enough and all(0.90 <= x <= 1.10 for x in latencies)
                      and sum(0.95 <= x <= 1.05 for x in latencies) >= 2)
                calibrated[s["group"]] = ok
                status = "calibrated" if ok else "inconclusive"
            elif hashes[s["baseline"]] == hashes["B"]:
                status = "initial"
            elif not enough or not calibrated[s["group"]]:
                status = "inconclusive"
            elif sum(x > 1.10 for x in latencies) >= 2 or sum(x < 0.90 for x in throughputs) >= 2:
                status = "warning"
            else:
                status = "stable"
        result.append(dict(group=s["group"], code=s["code"], sessions=s["sessions"], client=s["client"],
                           calibration=calibration, pairs_r_t=pairs, median_r_t=median, status=status))
    return result


def pause(src, raw, plan, attempts, done):
    report = load(src.parent / "rejected.json")
    failure = load(src / "failure-1.json")
    p = report["progress"]
    same(failure["progress"], p, "pause marker differs from original failure")
    assert attempts[0]["utc"] <= p["utc"] <= failure["utc"] <= attempts[1]["utc"] <= done["utc"]
    assert p["phase"] == "paused" and p["done"] == 21 and p["total"] == 200
    same(p["step"], plan[20], "wrong pause point")
    assert [s["group"] for s in plan[:22]] == [1]*13 + [2]*9
    assert [s["side"] for s in plan[19:22]] == ["pg", "A", "B"]
    with raw.open("rb") as source:
        group = b"[" + b",".join(next(source).removesuffix(b"\n") for _ in range(13)) + b"]"
    assert sha256(group).hexdigest() == report["completed_group"], "group 1 changed on resume"
    keys = ("revision", "binary_hash", "path", "profile", "args", "operation", "machine")
    expected = dict.fromkeys(keys, "completed or mismatched run")
    expected.update(dataset="different lab data", samples="group checksum mismatch")
    assert report["rejected"] == expected, "missing or incorrect resume rejection"


def rust_verify(bench, src, raw, profile, stage, plan):
    planned = subprocess.check_output([bench, "plan", "g96:" + profile, str(stage)])
    same(json.loads(planned), plan, "Rust schedule differs")
    for name in ("manifest", "attempts", "summary", "fixture", "checksums"):
        shutil.copyfile(src / (name + ".json"), raw.parent / (name + ".json"))
    message = subprocess.check_output([bench, "verify", raw.parent], text=True)
    assert message.strip() == f"BENCH-96 verified {len(plan)} runs"
    if profile == "quick" and stage == 5:
        # A new digest cannot make a truncated worker sample valid.
        lines = raw.read_bytes().splitlines(keepends=True)
        row = json.loads(lines[0])
        row["sample"]["samples_us"].pop()
        lines[0] = (json.dumps(row) + "\n").encode()
        raw.write_bytes(b"".join(lines))
        path = raw.parent / "checksums.json"
        path.write_text(json.dumps({**load(path), "samples.jsonl": sha(raw)}))
        invalid = subprocess.run([bench, "verify", raw.parent], capture_output=True)
        assert invalid.returncode == 1 and b"incomplete or mismatched samples" in invalid.stderr


def profile_report(src, profile, stage, plan, binaries, hashes, environment, oracles, bench):
    interrupted = (profile, stage) == ("regression", 5)
    sealed = {"manifest.json", "fixture.json", "attempts.json", "summary.json"}
    files = sealed | {"progress.json", "checksums.json", "samples.jsonl.gz"}
    if interrupted:
        files.add("failure-1.json")
    assert {p.name for p in src.iterdir()} == files, src
    checks = load(src / "checksums.json")
    assert checks.keys() == sealed | {"samples.jsonl"}
    assert all(sha(src / name) == checks[name] for name in sealed)
    assert checks["fixture.json"] == FIXTURES[plan[0]["orders"]], "dataset differs from G9.5"
    meta = load(src / "manifest.json")
    settings = meta.pop("inputs")
    same(meta, dict(schema=4, profile="g96:" + profile, stage=stage, plan=plan, spec=SPEC), src.name)
    check_inputs(settings, binaries, plan, stage, hashes, environment)
    done = load(src / "progress.json")
    assert done["phase"] == "done" and done["done"] == done["total"] == len(plan)
    attempts = load(src / "attempts.json")
    same([a["resume"] for a in attempts], [False, True] if interrupted else [False], "attempts")
    assert all(type(a["utc"]) is int for a in [*attempts, done])
    budget = sum(s["warm"] + s["duration"] for s in plan)
    elapsed = done["utc"] - attempts[0]["utc"]
    assert elapsed >= budget
    stats = []
    with tempfile.TemporaryDirectory() as tmp:
        raw = Path(tmp) / "samples.jsonl"
        with gzip.open(src / "samples.jsonl.gz", "rb") as stream, raw.open("wb") as target:
            for step, line in zip(plan, stream, strict=True):
                assert line.endswith(b"\n")
                row = json.loads(line, object_pairs_hook=unique)
                stats.append(observation(step, row, oracles[step["orders"], step["code"]]))
                target.write(line)
        assert sha(raw) == checks["samples.jsonl"], "raw sample digest mismatch"
        if interrupted:
            pause(src, raw, plan, attempts, done)
        results = cells(plan, stats, settings["hashes"])
        same(load(src / "summary.json"), dict(cells=results, observations=stats), src.name + " summary")
        if bench is not None:
            rust_verify(bench, src, raw, profile, stage, plan)
    return dict(runs=len(plan), queries=sum(row["n"] for row in stats), attempts=len(attempts),
                elapsed_wall_s=elapsed, budget_s=budget,
                status=dict(Counter(c["status"] for c in results)),
                comparisons=dict(Counter(c["status"] for c in results
                                         if not c["calibration"] and c["status"] != "diagnostic")))


def check(root, here, rev, bench=None):
    """Validate all evidence, independently of whether all 55 S6 comparisons are stable."""
    config, oracles = workload(root)
    binaries, hashes = identities(here, rev, config), tools(root)
    profiles = {profile + str(i): (profile, i) for i in range(7)
                for profile in COUNTS if COUNTS[profile][i]}
    folder = here / "bench"
    assert {p.name for p in folder.iterdir()} == set(profiles) | {"rejected.json"}
    reports, environment = {}, {}
    for name, (profile, stage) in profiles.items():
        plan = schedule(config, profile, stage)
        reports[name] = profile_report(folder / name, profile, stage, plan, binaries,
                                       hashes, environment, oracles, bench)
    final = [r for name, r in reports.items() if name.endswith("6")]
    assert sum(r["runs"] for r in reports.values()) == 937
    assert sum(r["budget_s"] for r in reports.values()) == 12529
    assert sum(r["runs"] for r in final) == 601
    assert sum(sum(r["comparisons"].values()) for r in final) == 55
    return reports
