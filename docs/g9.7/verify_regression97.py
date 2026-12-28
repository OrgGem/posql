"""Account for every attempt, including failed LOAD-01 gates. Never synthesize a seal."""
from hashlib import sha256
import re


def load_result(data, seconds):
    assert (data["warmup_s"], data["duration_s"]) == seconds
    assert data["trials_per_level"] == 3 and data["small_p95_delta_limit_ms"] == 10
    assert data["errors"] == 0 and data["passed"] is False
    sequence = [(n, t) for n in (1, 5, 10) for t in (1, 2, 3)]
    differences = []
    for trial, case in zip(data["trials"], sequence, strict=True):
        assert (trial["clients"], trial["trial"]) == case
        for side in ("gateway", "direct"):
            view = trial[side]
            assert view["sessions_after"] == 0 and view["peak_sessions"] == case[0]
            assert all(view[size]["n"] > 0 for size in ("small", "large"))
        delta = round(trial["gateway"]["small"]["p95_ms"] - trial["direct"]["small"]["p95_ms"], 3)
        assert delta == trial["small_p95_delta_ms"]
        differences.append(delta)
    assert sum(d > 10 for d in differences) == data["over_limit"] > 0
    return data["over_limit"], max(differences)


def review(root, here, rev, load):
    import g81_verify as lab

    folder = here.parent / "regression"
    assert not (folder / "manifest.json").exists() and not (folder / "functional/coverage.json").exists()
    docs = load(here / "manifest.json")["regression"]
    evidence = {p.relative_to(folder).as_posix(): sha256(p.read_bytes()).hexdigest()
                for p in folder.rglob("*") if p.is_file() and p.resolve() == p}
    assert docs["reports"] == evidence and docs["sealed"] is False
    original = load(root / "docs/evidence/g9/b33ee2c/regression/manifest.json")
    expected = set(original["evidence"]) - {"functional/coverage.json"}
    assert set(evidence) == expected | {"checks.json"}
    report = load(folder / "checks.json")
    assert report["revision"] == rev and report["criteria"] == lab.CRITERIA
    jobs = report["checks"]
    schedule = dict(lab.g81_checks.checks())
    assert len(jobs) == 53 and jobs.keys() == schedule.keys()
    for name, attempts in jobs.items():
        for attempt in attempts:
            assert attempt["command"] == schedule[name] and attempt["seconds"] > 0
            assert re.fullmatch("[0-9a-f]{64}", attempt["log_sha256"])
        if name not in ("ci", "default"):
            assert attempts[-1]["exit"] == 0, name
    assert [k for k in sorted(jobs) if jobs[k][-1]["exit"]] == docs["failed"] == ["ci", "default"]
    assert sorted(jobs["rust"][-1]["ignored"]) == sorted(lab.g81_checks.IGNORED)
    assert all(jobs[name][-1]["exit"] == 0 for name in lab.g81_checks.IGNORED.values())
    for name, duration in (("default", (1, 4)), ("ci", (3, 8))):
        summaries = []
        for n, attempt in enumerate(jobs[name], 1):
            assert attempt["exit"] == 1
            trial = load(here / f"retries/{name}-{n}.json")
            summaries.append(load_result(trial, duration))
        assert trial == load(folder / f"legacy/load-{name}.json")
        print(f"FAIL LOAD-01 {name}, attempts (over 10 ms, peak delta): {summaries}")

    # Independent checks on the accepted functional outputs. G8.1's original
    # seal requires a green inventory and is intentionally absent here.
    func = folder / "functional"
    data = load(func / "lab.json")
    assert data["revision"] == rev and data["passed"] and data["criteria"] == lab.CRITERIA
    assert data["sha256"]["g7"] == report["controls"]["g7"]
    summary = dict(revision=rev, sha256=data["sha256"], images={})
    lab.validate_nocount(load(folder / "back/nocount.json"), summary)
    tls = sha256((root / "crates/posql-tds/src/tls.rs").read_bytes()).hexdigest()
    for kind in ("source", "offline"):
        for profile in lab.PROFILES:
            item = load(func / f"{kind}-{profile.split('-')[0]}.json")
            lab.validate_tls(item, tls, minimum=2)
            assert item["profile"] == profile
            assert summary["images"].setdefault(kind, item["image"]) == item["image"]
    assert len(set(summary["images"].values())) == 2
    plans = folder / "plans"
    lab.g81_pg.verify_limits(load(plans / "limits.json"), load(plans / "overflow.json"), rev)
    lab.g7_pg.verify_million(load(plans / "million-before.json"), load(plans / "million-after.json"), rev)
    lab.g7_pg.verify_million_pages(load(plans / "warm.json")["explain"], "after", warm=True)
    quick = load(folder / "quick/result.json")
    assert quick["passed"] and not quick["scored"]
    return summary
