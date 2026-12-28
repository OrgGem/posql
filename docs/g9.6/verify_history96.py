"""Replay the sealed 53-step inventory, G9.1–G9.5 applications and image formats 1–5."""
import importlib.util
import json
from pathlib import Path
import re
import sys
from unittest.mock import patch

if not __debug__:
    raise RuntimeError("verification requires assertions enabled")

# The G9.5 manifest pins the old diagnostic, its binary identities and the
# expected application records. No historical timing profiles are read here.
MANIFEST95 = "7f8269a5e90aa505a5b1bdc7e4e39030a2e0c493773f875b29642e7c75bc0949"
EXCLUDED = {"benchmarks", "attempts", "pause", "restart", "steps", "diagnose5", "features"}


def load(path):
    def unique(pairs):
        result = dict(pairs)
        assert len(result) == len(pairs), f"duplicate JSON key in {path}"
        return result

    return json.loads(path.read_bytes(), object_pairs_hook=unique)


def inventory(regression, folder, rev, reference):
    lock = load(folder / "manifest.json")
    assert lock["revision"] == rev and lock["criteria"] == regression.CRITERIA
    assert lock["pg_digest"] == regression.g7_pg.PG_DIGEST
    assert lock["tools"] == regression.tool_hashes()
    assert lock["baselines"] == reference["baselines"]
    assert lock["evidence"].keys() == reference["evidence"].keys()
    files = {str(p.relative_to(folder)) for p in folder.rglob("*") if p.is_file()}
    assert files == set(lock["evidence"]) | {"checks.json", "manifest.json"}
    assert all((folder / f).resolve() == folder / f for f in files)
    assert lock["evidence"] == regression.lab_files(folder)
    coverage = load(folder / "functional/coverage.json")
    assert load(folder / "checks.json") == {k:v for k,v in coverage.items() if k != "ignored"}
    jobs = coverage["checks"]
    assert len(jobs) == 53 and all(attempts[-1]["exit"] == 0 for attempts in jobs.values())
    assert set(lock["images"]) == {"source", "offline"} and len(set(lock["images"].values())) == 2
    assert regression.check_functional(folder, lock) == lock["images"]
    return lock


def images(prior, lock, views):
    assert views.keys() == lock["images"].keys()
    compatibility = {}
    for kind, formats in views.items():
        assert set(formats) == {f"format{i}" for i in range(1, 7)}
        for name, record in formats.items():
            assert record["image"] == lock["images"][kind]
            if name != "format1":
                assert record["revision"] == lock["revision"] and record["dirty"] is False
                assert record["sessions_after"] == 0
        original = prior.report("matrix91")["sha256"]
        assert all(formats["format1"]["sha256"][k] == v for k,v in original.items() if k != "gateway")
        # The caller checks the format 6 payload with verify_matrix96.Replay.image.
        compatibility[kind] = {k:v for k,v in formats.items() if k != "format6"}
    prior.check_images(lock, compatibility)


def check(root, here, rev):
    """Return the verified regression manifest to the G9.6 caller."""
    root, here = Path(root).resolve(), Path(here).resolve()
    assert re.fullmatch("[0-9a-f]{40}", rev)
    # Both versions export modules called check_scales and recheck. Keep
    # the whole import and replay isolated, including any exception path.
    with (patch.object(sys, "dont_write_bytecode", True), patch.object(sys, "path", sys.path.copy()),
          patch.dict(sys.modules)):
        for name in ("check_scales", "recheck"):
            sys.modules.pop(name, None)
        directory = root / "docs/g9.5"
        sys.path.insert(0, str(directory))
        spec = importlib.util.spec_from_file_location("history95", directory / "verify.py")
        prior = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(prior)
        assert prior.check_scales.HERE == directory and prior.regression.ROOT == root
        frozen = prior.HERE
        assert prior.sha(frozen / "manifest.json") == MANIFEST95
        archive = load(frozen / "manifest.json")
        baseline = load(frozen.parent / "regression/manifest.json")
        lock = inventory(prior.regression, here.parent / "regression", rev, baseline)
        gateway = lock["sha256"]["g8"]
        keys = {Path(k).stem for k in archive["reports"] if "/" not in k} - EXCLUDED
        assert len(keys) == 69
        reports = {name:load(here / f"{name}.json") for name in keys}
        lab = reports["rpc95"]["sha256"]["gateway"]
        assert lab == reports["rpc93"]["sha256"]["lab_binary"] and lab != gateway
        controls = {
            "baseline91": "134de1bd880e07b1c4694bc617598a68e4af400dcd8cee38a1a324e515e5b02b",
            "baseline92": "dedbb8cded69cc97fd5029bdd09f6dcce0a603461dc7f75d50d10c9bcb9c08c2",
            "base94": prior.prior.V3, "base95": prior.V4, "original94": prior.V4,
            "rpc94": lab, "rpc95": lab,
        }
        for name, report in reports.items():
            assert report.get("revision", rev) == rev and report.get("dirty", False) is False, name
            assert report.get("sessions_after", 0) == 0, name
            hashes = report.get("sha256", {})
            if name in controls or "gateway" in hashes:
                assert hashes["gateway"] == controls.get(name, gateway), name
        # G9.5's optional S0/S4/S6 diagnostics belong to the prior binaries.
        # Keep those two references separate from G9.6's own steps.json.
        for name in ("diagnose5", "steps", "matrix95"):
            path = frozen / f"{name}.json"
            assert prior.sha(path) == archive["reports"][path.name]
            if name == "matrix95":
                original = load(path)
                for key in ("clients", "cte"):
                    assert json.dumps(reports[name][key], sort_keys=True) == json.dumps(original[key], sort_keys=True)
            else:
                reports[name] = load(path)
        # Both matrix functions resolve report() through their module globals.
        # G9.5's application() also invokes G9.4's application() directly.
        for module in (prior, prior.prior):
            module.REV, module.GATEWAY, module.HERE = rev, gateway, here
            module.report = reports.__getitem__
        catalog = prior.sha(root / "crates/posql-catalog/src/lab-v5.toml")
        assert reports["matrix95"]["sha256"]["catalog"] == catalog
        prior.application(dict(lab_gateway=lab, catalog=catalog))
        images(prior, lock, reports["images"])
        return lock
