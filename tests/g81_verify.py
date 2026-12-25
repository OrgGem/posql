#!/usr/bin/env python3
"""Seal the functional lab, validate the two screens, replay all 19 G8.1 gates."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess as sp

import g5_load
import g6_load
import g7_load
import g7_pg
import g8_load
import g8_verify
import g81_checks
import g81_diagnose
import g81_pg
import g81_series
import g81_sql
from g5_load import ROOT, hashes, iso, require, save
from g8_lab import CRITERIA, G7, PROFILES
from g8_verify import read


OWNERS = {"ORD-08": "B", "DATA-08": "C", "PLAN-08": "C", "ADM-08": "A",
          "PEER-08": "A", "LIFE-08": "A", "COMPAT-08": "D", "CAN-08": "A", "OPS-08": "D",
          "REG-08": "D", "LOAD-08": "D", "PERF-08": "D", "BACK-08": "D",
          "LOG-81": "A", "FAIR-81": "A", "AUTH-81": "A", "TLS-81": "A",
          "LIMIT-81": "B+C", "PROOF-81": "D"}
SIMULATED = {
    "fair": ["fair_last_slot_accepts_ten_new_promotions_and_preserves_pending_permits",
             "fair_last_slot_can_be_claimed_only_once_by_concurrent_new_peers",
             "fair_reservation_preserves_small_and_single_peer_limits",
             "readiness_allows_reserved_capacity_and_rechecks_after_probe"],
    "auth": ["auth_boundaries_and_shared_ip_use_monotonic_time_without_reset_on_success",
             "auth_history_survives_success_and_full_sessions_without_revoking_existing_sessions",
             "auth_fixed_window_and_cooldown_apply_to_pending_logins_without_extension",
             "auth_cooldown_before_verification_has_one_generic_response_and_no_pg",
             "auth_cooldown_at_promotion_has_one_generic_response_and_no_pg",
             "completed_denial_is_distinct_from_a_failed_response_write",
             "full_history_preserves_live_entries_and_prefers_expired_then_failed"],
    "io": ["session_io_distinguishes_login_denial_from_write_failure",
           "session_io_counts_idle_timeout_and_truncation_but_not_clean_eof"],
    "log": ["log_bounded_under_backpressure_counts_errors_recovers_and_closes",
            "log_drain_respects_session_deadline_while_stalled"],
    "tls": ["only_explicit_fresh_tls12_suites_can_proceed_to_login",
            "missing_identity_is_rejected_without_library_details"],
}
METRICS = {"preauth_rejected", "peer_limit_rejected", "cooldown_rejected", "peer_evictions",
           "prelogin_timeouts", "login_timeouts", "sessions_rejected", "login_failures",
           "preauth_reserved_rejected", "login_cooldown_rejected"}


def subset(data, *keys):
    return {key: data[key] for key in keys}


def tool_hashes():
    paths = [*sorted((ROOT/"tests").glob("*.py")), *sorted((ROOT/"tests/clients/dotnet").glob("*.cs")),
             ROOT/"Cargo.lock", ROOT/"tests/clients/dotnet/packages.lock.json",
             ROOT/"crates/posql-tds/src/tls.rs", ROOT/".github/workflows/g8.yml"]
    return hashes({str(p.relative_to(ROOT)): p for p in paths if p.name != "mssql_rust.py"})


def validate_coverage(report, lock):
    require(report["revision"] == lock["revision"] and report["criteria"] == CRITERIA,
            "wrong inventory revision")
    controls = report["controls"]
    require(subset(controls, "g5", "g6", "g7") == subset(lock["sha256"], "g5", "g6", "g7"),
            "different control binaries")
    jobs = report["checks"]
    required = dict(g81_checks.checks())
    require(jobs.keys() == required.keys(), "incomplete inventory")
    for name, template in required.items():
        check = jobs[name][-1]
        require(check["exit"] == 0 and check["command"] == template
                and re.fullmatch("[a-f0-9]{64}", check["log_sha256"]), "invalid check " + name)
    rust = jobs["rust"][-1]
    require(rust["ignored"] == sorted(g81_checks.IGNORED)
            and report["ignored"] == g81_checks.IGNORED, "uncovered ignored test")
    passed = {name.split("::")[-1] for name in rust["passed"]}
    for group, cases in SIMULATED.items():
        require(set(cases) <= passed, "missing unit test " + group)
    require(jobs["python"][-1]["passed"] > 0, "Python tests not run")


def validate_nocount(data, lock):
    require(data["baseline"] == G7 and data["sha256"] == subset(lock["sha256"], "g7", "g8")
            and data["sessions_after"] == data["locks_after"] == 0 and 0 < data["drained_ms"] <= 10000
            and data["queries"] == 3 and data["sets"] == 2, "missing G7 token rehearsal")
    previous = 0
    for row, state, flags, count in zip(data["observations"], ("initial", "ON", "OFF"),
                                        (17, 1, 17), (256, 0, 256), strict=True):
        require((row["state"], row["token"], row["flags"], row["reported"], row["verified_rows"])
                == (state, "DONEINPROC", flags, count, 256)
                and previous < row["elapsed_ms"] <= data["drained_ms"], "invalid DONE_COUNT")
        previous = row["elapsed_ms"]


def validate_tls(row, policy, minimum=1):
    allowed = {f"posql_tls_ecdhe_{key}_aes{bits}_gcm_total"
               for key in ("rsa", "ecdsa") for bits in (128, 256)}
    suites = row["suites"]
    require(row["version"] == "TLSv1.2" and row["policy"] == policy and suites.keys() == allowed
            and all(type(n) is int and n >= 0 for n in suites.values())
            and sum(suites.values()) >= minimum, "missing forward-secret TLS evidence")


def check_overflow(rows):
    cases = ("page-boundary", "page-implicit", "page-large-top",
             "page-no-top", "page-overflow", "page-boundary")
    for row, case in zip(rows, cases, strict=True):
        ok = case == "page-boundary"
        checkpoint = 256 if case in ("page-implicit", "page-large-top") else None
        require(row == dict(mode=case, queries=9 if ok else 2 if checkpoint else 1,
                            completed_rows=4001 if ok else checkpoint or 0, partial_rows=0 if ok else 1000,
                            error=None if ok else 50002, previous=checkpoint, checkpoint=checkpoint,
                            closed_by_gateway=not ok), "overflow/checkpoint mismatch")


def check_functional(root, lock):
    files, rev = lock["sha256"], lock["revision"]
    func, plans = root/"functional", root/"plans"
    coverage = read(func, "coverage.json")
    validate_coverage(coverage, lock)
    lab = read(func, "lab.json")
    require(lab["revision"] == rev and lab["criteria"] == CRITERIA and lab["baseline"] == G7
            and lab["passed"] and lab["sha256"] == subset(files, "g7", "g8", "client", "debug")
            and lab["sales-v2"]["million"] == g7_pg.MILLION_SHA256, "wrong functional build")
    validate_nocount(read(root/"back", "nocount.json"), lock)
    policy = lock["tools"]["crates/posql-tds/src/tls.rs"]
    tls, logs, overflow = [read(root, f) for f in ("functional/tls.json", "functional/log.json",
                                                  "plans/overflow-client.json")]
    for report in (tls, logs, overflow):
        require(report["revision"] == rev and report["criteria"] == CRITERIA
                and report["sha256"] == subset(files, "g7", "g8")
                and set(report["profiles"]) == set(PROFILES), "wrong supplemental lab")
    images = {}
    for profile in PROFILES:
        short = profile.split("-")[0]
        sales = short == "sales"
        page = lab[profile]
        admission = page["admission"]
        require(admission["at_capacity"] == 50002 and 2900 <= admission["deadline_ms"] < 5000
                and admission["counters"] == dict.fromkeys(METRICS, 0) | dict(
                    preauth_rejected=1, sessions_rejected=1, prelogin_timeouts=1)
                and page["peer"] == dict.fromkeys(METRICS, 0) | dict(
                    peer_limit_rejected=1, cooldown_rejected=1, login_failures=1), "admission deltas")
        back = page["back"]
        require(all(0 <= back[k] <= 10000 for k in ("drained_ms", "restored_ms", "refused_ms"))
                and back["sessions_after"] == back["locks_after"] == 0
                and (back["queries"], back["verified_rows"], back["rejected"])
                == ((12, 2502, 0) if sales else (11, 2501, 11)), "rollback mismatch")
        check_overflow(overflow["profiles"][profile])
        log = logs["profiles"][profile]
        require(log["attempted"] == log["written"] > 0 and log["rows"] == 256
                and log["clean_session_io_errors"] == 0 and log["cancellations"] == 1
                and log["depth_after"] == log["errors"] == log["dropped"] == 0
                and log["rss_kib"] > 0 and 0 < log["depth"] <= log["peak"] <= 1024
                and all(0 < log[k] <= 3000 for k in ("drained_ms", "paused_shutdown_ms")),
                "incomplete log recovery")
        validate_tls(tls["profiles"][profile], policy)
        for kind in ("source", "offline"):
            item = read(func, f"{kind}-{short}.json")
            validate_tls(item, policy, minimum=2)
            require(item["profile"] == profile and images.setdefault(kind, item["image"]) == item["image"]
                    and item["image"], "different image per profile")
    g81_sql.verify_compiler(read(plans, "compiler-sql.json"), rev, files["compiler_sql"])
    g81_pg.verify_direct(read(plans, "direct-sql.json"), rev, subset(files, "pg_load", "sales_load"))
    g81_pg.verify_limits(read(plans, "limits.json"), read(plans, "overflow.json"), rev)
    g7_pg.verify_million(read(plans, "million-before.json"), read(plans, "million-after.json"), rev)
    warm = read(plans, "warm.json")
    require(not warm["scored"] and warm["warmups_per_shape"] == 10 and warm["revision"] == rev
            and not warm["dirty"] and warm["plan_cache_mode"] == "auto", "missing warm plans")
    g7_pg.verify_million_pages(warm["explain"], "after", warm=True)
    check_legacy(root, lock, coverage["controls"])
    return images


def check_legacy(root, lock, controls):
    files = lock["sha256"]
    for name in ("load-ci", "load-default"):
        job = read(root/"legacy", name+".json")
        require(job["passed"] and len(job["trials"]) == 9 and job["over_limit"] == job["errors"] == 0,
                "legacy load " + name)
    g5 = read(root/"legacy", "g5-lab.json")
    g6 = read(root/"legacy", "lab.json")
    g7 = read(root, "lab.json")
    for version, doc, base in ((5, g5, g5_load.G4), (6, g6, g6_load.G5), (7, g7, g7_load.G6)):
        require(doc["baseline"] == base and doc["sha256"][f"g{version-1}"] == controls[f"g{version-1}"]
                and doc["sha256"][f"g{version}"] == files["g8"], "different recovery binary")
        if version == 5:
            require(doc["sha256"]["load"] == files["client"] and doc["sha256"]["probe"] == files["debug"],
                    "different G5 clients")
        else:
            require(doc["revision"] == lock["revision"] and doc["sha256"]["client"] == files["debug"],
                    "different lab client or revision")
    require(g6["pages"]["rejected"] == 22 and g6["pages"]["rejected_executed"] == 0
            and g7["sqlclient"]["rejected"] == [0, 2, 24, 0, 4]
            and g7["sqlclient"]["sessions"] == [8, 5, 1, 0, 9]
            and g7["sqlclient"]["large"] == [0, 17, 0, 0, 5004]
            and g7["missing_orders_503"] and not g7["quick"], "incomplete compatibility checks")
    require(len(g7["stall_ms"]) == 4 and max(g7["stall_ms"].values()) < 3000
            and len(g7["cancel"]) == 5 and all(0 <= c["cleanup_ms"] < (7000 if c["bad_ca"] else 3000)
                                               for c in g7["cancel"]), "cancellation incomplete")
    for name, count in (("customers", 6), ("sales-l", 7)):
        pg = read(root/"plans", name+".json")
        require(pg["tls"] and pg["sessions_after"] == 0 and pg["reuse"] and pg["reprepare"]
                and len(pg["explain"]) == count, "missing PG results " + name)
    for name, count, a, b in (("legacy", 8, controls["old"], files["g8"]),
                               ("g7-g8", 6, files["g7"], controls["g8"]),
                               ("pg", 6, controls["g8"], files["g8"])):
        doc = read(root/"diagnosis", name+".json")
        require(doc["sha256"] == dict(baseline=a, candidate=b, client=files["client"])
                and not doc["scored"] and doc["revision"] == lock["revision"]
                and doc["verified_pg_tls"] == (name != "legacy") and len(doc["trials"]) == count
                and all(t["sessions_after"] == 0 and t["n"] > 0 and t["elapsed_us"] >= 15000000
                        and "compile" in t["stages"] and "pg_"+str(t["rows"]) in t["stages"]
                        and "tds_"+str(t["rows"]) in t["stages"] for t in doc["trials"]),
                "incomplete stage diagnostics " + name)


def check_screen(root, lock):
    reports = {}
    for version in ("g8", "g81"):
        for workload in ("customers", "sales"):
            name = f"diagnosis/{version}/{workload}"
            folder = root/name
            manifest = read(folder, "manifest.json")
            binary = (lock["sha256"]["g8"] if version == "g81"
                      else read(root/"functional", "coverage.json")["controls"]["g8"])
            require(manifest["sha256"] == dict(g7=lock["sha256"]["g7"], g8=binary,
                                                client=lock["screen"]["client"])
                    and manifest["baseline"] == G7 and manifest["criteria"] == CRITERIA
                    and not manifest["dirty"] and not manifest["profile"]
                    and manifest["schedule"] == list(g81_diagnose.schedule(workload))
                    and (manifest["warmup_s"], manifest["duration_s"]) == (15, 60)
                    and manifest["revision"] == lock["screen"]["revision"]
                    and read(folder, "screen.json")["tool_sha256"] == lock["screen"]["runner"],
                    "wrong screen inputs")
            require_placement(manifest, lock)
            rows = [json.loads(line) for line in (folder/"trials.jsonl").read_text().splitlines()]
            report = g81_diagnose.evaluate(workload, rows)
            require(report == read(folder, "result.json"), "inconsistent screen")
            reports[name] = report
    return reports


def require_placement(m, lock):
    require(m["cpu_affinity"] == lock["cpu_affinity"] and m["pg_same_affinity"] == lock["pg_same_affinity"]
            and m["image"] == lock["image"] and m["postgres"].startswith("17.12 ")
            and m["pg_settings"] == ["128MB", "4MB", "on"]
            and m["rustc"].startswith("rustc 1.95.0 ") and m["dotnet_sdk"] == "10.0.405"
            and m["sqlclient"] == "6.1.8", "different CPU placement or environment")


def lab_files(root):
    # Deliberately exclude the long series and rebuildable summary files.
    names = ["lab.json", "legacy/lab.json", "legacy/g5-lab.json", "legacy/load-default.json",
             "legacy/load-ci.json", "back/nocount.json", "diagnosis/pg.json", "diagnosis/g7-g8.json",
             "diagnosis/legacy.json"]
    for group in ("functional", "plans", "quick", "extra"):
        names += [str(p.relative_to(root)) for p in sorted((root/group).rglob("*.json*"))]
    return hashes({name: root/name for name in names})


def screen_tools(source):
    # The short, unscored comparison may use a separate, frozen checkout.
    # Both screens must use byte-identical clients. SDK metadata embeds HEAD.
    def git(where, *args):
        return sp.check_output(["git", *args], cwd=where, text=True).strip()

    require(not git(source, "status", "--porcelain"), "dirty screening checkout")
    tree = git(source, "rev-parse", "HEAD:tests/clients/dotnet")
    require(tree == git(ROOT, "rev-parse", "HEAD:tests/clients/dotnet"), "different client source")
    return dict(revision=git(source, "rev-parse", "HEAD"), client_tree=tree,
                client=hashes({"client": source/g5_load.DOTNET.relative_to(ROOT)})["client"],
                runner=hashes({"g81_diagnose.py": source/"tests/g81_diagnose.py"}))


def seal(args):
    root = args.root
    require(not (root/"manifest.json").exists(), "refusing to replace seal")
    lock = dict(revision=g81_checks.revision(), criteria=CRITERIA, created_utc=iso(),
                sha256=g81_series.pin_binaries(args), tools=tool_hashes(), screen=screen_tools(args.screen_source),
                cpu_affinity=sorted(os.sched_getaffinity(0)),
                pg_same_affinity=os.environ.get("POSQL_LAB_PIN_PG") == "1",
                image=read(root/"plans", "million-after.json")["image"],
                pg_digest=g7_pg.PG_DIGEST, evidence=lab_files(root),
                baselines=dict(g4=g5_load.G4, g5=g6_load.G5, g6=g7_load.G6, g7=G7, g8=g81_pg.G8))
    lock["images"] = check_functional(root, lock)
    save(root/"manifest.json", lock)
    print("PASS functional lab sealed", lock["revision"])


def preflight(root):
    lock = read(root, "manifest.json")
    require(lock["criteria"] == CRITERIA and lock["tools"] == tool_hashes()
            and lock["evidence"] == lab_files(root) and lock["pg_digest"] == g7_pg.PG_DIGEST,
            "changed tools, plan or evidence")
    require(lock["images"] == check_functional(root, lock), "changed images")
    screens = check_screen(root, lock)
    require(all(screens["diagnosis/g81/"+work]["passed"] for work in ("customers", "sales")),
            "G8.1 screen rejected, preserve results and investigate")
    print("PASS unscored screen 9/9 and two A/A controls")
    return lock, screens


def verify(root):
    lock, screens = preflight(root)
    files = lock["sha256"]
    for group, module, options, _, _ in g81_series.groups():
        m = read(root/group, "manifest.json")
        require_placement(m, lock)
        digest = g81_series.group_digest(module, options[0], files)
        if module is g8_load:
            for name, value in m["tool_sha256"].items():
                require(lock["tools"]["tests/"+name] == value, "measured with different tools")
        require(m["sha256"] == digest, "incorrect binary in "+group)
    result = g8_verify.verify(root, [root/"perf"/k for k in g8_load.WORKLOADS], criteria=CRITERIA)
    require(result["revision"] == lock["revision"], "wrong candidate")
    proof = dict(criteria=CRITERIA, revision=lock["revision"], screens=screens,
                 source_files=hashes({str(p.relative_to(root)): p for p in [root/"manifest.json", *[
                     root/group/name for group, *_ in g81_series.groups()
                     for name in ("manifest.json", "progress.json", "trials.jsonl", "result.json")]]}))
    # All non-load assertions run before constructing this decision. A complete
    # comparison that missed an SLO is still a valid measurement.
    decisions = {gate: dict(owner=owner, passed=result["gates"].get(gate, True))
                 for gate, owner in OWNERS.items()}
    return result, proof, dict(revision=lock["revision"], criteria=CRITERIA, gates=decisions,
                               passed=sum(d["passed"] for d in decisions.values()),
                               lab=lock["revision"] if result["passed"] else G7, staging="0/11")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    for command in ("seal", "screen", "replay"):
        child = sub.add_parser(command)
        child.add_argument("root", type=Path)
        if command == "seal":
            child.add_argument("--screen-source", type=Path, default=ROOT)
            for v in (5, 6, 7):
                child.add_argument(f"--g{v}", type=Path, required=True)
        elif command == "replay":
            child.add_argument("--write", action="store_true", help="write summaries to a new run")
    args = parser.parse_args()
    if args.command == "seal":
        seal(args)
    elif args.command == "screen":
        preflight(args.root)
    else:
        load, proof, result = verify(args.root)
        for filename, report in (("load-result.json", load), ("proof.json", proof), ("result.json", result)):
            path = args.root/filename
            if args.write and not path.exists():
                save(path, report)
            else:
                require(read(args.root, filename) == report, f"mismatch in {filename}")
        print(json.dumps(result, indent=2))
        return int(not load["passed"])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
