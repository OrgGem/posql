"""Verify 53 functional checks, the G9.1–G9.6 clients and image formats 1–6 offline."""
import importlib.util
from pathlib import Path
import re
import sys
from unittest.mock import patch

if not __debug__:
    raise RuntimeError("verification requires assertions enabled")

# Only use the signed-off application records and SQL oracle. Old development
# runs, scorecards, performance schedules and binaries are outside this replay.
MANIFEST96 = "ce72fe967532da6e4a67310f25a28ecb3068917fc8a7361849a4e40c138a9a38"
EXCLUDED = {"benchmarks", "diag2", "diag6", "features", "steps"}
MATRICES = ("matrix92", "matrix93", "matrix", "matrix95", "matrix96")


def history(root, here, rev, previous):
    """Replay older application reports separately from the unsealed 53-step inventory."""
    import verify_regression97

    directory = root / "docs/g9.5"
    sys.path.insert(0, str(directory))
    spec = importlib.util.spec_from_file_location("history95", directory / "verify.py")
    prior = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(prior)
    load = previous.load
    summary = verify_regression97.review(root, here, rev, load)
    frozen = prior.HERE
    assert prior.sha(frozen / "manifest.json") == previous.MANIFEST95
    archive = load(frozen / "manifest.json")
    keys = {Path(k).stem for k in archive["reports"] if "/" not in k} - previous.EXCLUDED
    assert len(keys) == 69
    reports = {key: load(here / f"{key}.json") for key in keys}
    for name in ("diagnose5", "steps"):
        assert prior.sha(frozen / f"{name}.json") == archive["reports"][f"{name}.json"]
        reports[name] = load(frozen / f"{name}.json")
    for module in (prior, prior.prior):
        module.REV, module.GATEWAY, module.HERE = rev, summary["sha256"]["g8"], here
        module.report = reports.__getitem__
    lab = reports["rpc95"]["sha256"]["gateway"]
    catalog = prior.sha(root / "crates/posql-catalog/src/lab-v5.toml")
    prior.application(dict(lab_gateway=lab, catalog=catalog))
    legacy = {}
    assert reports["images"].keys() == summary["images"].keys()
    for kind, formats in reports["images"].items():
        assert set(formats) == {f"format{i}" for i in range(1, 8)}
        legacy[kind] = {k: v for k, v in formats.items() if k != "format7"}
    previous.images(prior, summary, legacy)
    return summary


def compare(root, here, frozen, lock, matrices):
    """Check all 69 earlier records plus 15 final G9.6 reports against the sealed inventory."""
    assert matrices.sha(frozen / "manifest.json") == MANIFEST96
    archive = matrices.load(frozen / "manifest.json")
    names = [name for name in archive["reports"] if "/" not in name and Path(name).stem not in EXCLUDED]
    assert len(names) == 84
    current = dict(gateway=lock["sha256"]["g8"],
                   lab_gateway=matrices.load(here / "rpc95.json")["sha256"]["gateway"],
                   client=matrices.load(here / "matrix96.json")["sha256"]["client"])
    assert all(re.fullmatch("[0-9a-f]{64}", h) for h in current.values())
    assert len(set(current.values())) == 3
    # A field called "client" can identify a .NET assembly or one of several
    # JS clients. Resolve by the previous digest, preserving control binaries.
    replacements = {archive[key]: digest for key, digest in current.items()}
    for path, digest in archive["inputs"].items():
        candidate = matrices.sha(root / path)
        if candidate != digest:
            replacements[digest] = candidate

    for name in names:
        baseline = frozen / name
        assert matrices.sha(baseline) == archive["reports"][name], name
        old, now = matrices.load(baseline), matrices.load(here / name)
        assert now.keys() == old.keys(), name
        if "revision" in old:
            assert now["revision"] == lock["revision"], name
        assert now.get("dirty", False) is False and now.get("sessions_after", 0) == 0, name
        if "sha256" in old:
            expected = {key: replacements.get(value, value) for key, value in old["sha256"].items()}
            matrices.same(now["sha256"], expected, (name, "inputs"))
        # Compare the actual client records, including SQL, bind order, metadata
        # and row digests. The lifecycle checks use fresh session IDs and clocks.
        if name == "images.json":
            for kind in old:
                for field in ("profile", "rpc", "invalidated", "reads", "live", "oid_select_hit"):
                    matrices.same(now[kind]["format1"][field], old[kind]["format1"][field], (kind, field))
        for field in ("clients", "cte", "rejected", "variants", "reads", "cte_reads",
                      "combinations", "stage", "step", "format", "image"):
            if field == "clients" and (name.startswith("stream") or name in ("rpc95.json", "rpc96.json")):
                continue
            if field in old:
                matrices.same(now[field], old[field], (name, field))
    return current


def applications(root, here, rev):
    import verify_a96
    import verify_c96
    import verify_history96
    import verify_matrix96 as matrices

    frozen = root / "docs/evidence/g9/b33ee2c/g9.6"
    lock = history(root, here, rev, verify_history96)
    current = compare(root, here, frozen, lock, matrices)
    # Replay builds its independent SQL oracle from the historical format 5
    # refusals. Supply the current client identity for all subsequent checks.
    replay = matrices.Replay(root, frozen)
    replay.here = here
    replay.inputs["client"] = current["client"]
    replay.candidate = replay.report("matrix96")
    replay.matrix(replay.candidate)
    replay.matrix(replay.report("legacy96"), 0, fmt=5)
    replay.matrix(replay.report("renamed96"), remap=True)
    replay.mapped(replay.report("map96"))
    replay.walk(replay.report("walk96"), replay.candidate)
    replay.back(replay.report("back96"))
    verify_a96.check(here)
    verify_c96.check(here)

    images = replay.report("images")
    for kind, image_id in lock["images"].items():
        views = images[kind]
        replay.image(views["format6"], image_id)
        for i, key in enumerate(MATRICES, 2):
            view, report = views[f"format{i}"], replay.report(key)
            expected = {k: v for k, v in report["sha256"].items() if k != "gateway"}
            matrices.same(view["sha256"], expected, (kind, key, "inputs"))
            for field in ("clients", "cte", "rejected", "variants", "reads", "cte_reads"):
                if field in report:
                    matrices.same(view[field], report[field], (kind, key, field))
    return lock


def check(root, here, rev):
    """Return the verified binary and image IDs for cross-checks with the G9.7 reports."""
    root, here = Path(root).resolve(), Path(here).resolve()
    # Releases share module names such as recheck. Keep the caller's imports
    # and module search path intact even when a malformed report fails a gate.
    with (patch.object(sys, "dont_write_bytecode", True), patch.object(sys, "path", sys.path.copy()),
          patch.dict(sys.modules)):
        for name in ("check_scales", "recheck", "verify_history96", "verify_matrix96",
                     "verify_a96", "verify_c96"):
            sys.modules.pop(name, None)
        sys.path[:0] = [str(root / "docs/g9.6"), str(root / "tests/clients/orm")]
        return applications(root, here, rev)
