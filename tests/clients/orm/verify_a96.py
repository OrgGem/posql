"""Offline verification for A96. No gateway, Docker, or application client required."""
from hashlib import sha256
import json
from pathlib import Path
import re

from g91 import ROOT, require

HERE = Path(__file__).resolve().parent
CASES = ROOT / "docs/g9.6/cases.json"
CATALOG = ROOT / "crates/posql-catalog/src/lab-v6.toml"


def digest(rows):
    return sha256(json.dumps(rows, separators=(",", ":")).encode()).hexdigest()


def rpc(report, spec):
    modes = ("linq", "dapper", "tedious")
    require(set(report["clients"]) == set(modes) and report["arguments"] == 236
            and report["build_feature"] == "posql-server/catalog-lab", "RPC-96 client inventory")
    seen = set()
    for ordinal, mode in enumerate(modes):
        entries = report["clients"][mode]
        require(set(entries) == {c["id"] for c in spec["cases"]}, f"RPC-96 {mode} inventory")
        for index, case in enumerate(spec["cases"]):
            key = case["id"]
            q = key[:3]
            actual = entries[key]
            pair = actual["session"], actual["request"]
            require(pair not in seen and min(pair) > 0 and actual["index"] == 32 * ordinal + index,
                    f"RPC-96 duplicate or reordered request {mode} {key}")
            seen.add(pair)
            args = dict(zip(spec["queries"][q]["params"], case["args"], strict=True))
            # Establish sharing from the two actual page arguments. Do not reuse
            # the observer's case list, especially for R36.03 where n == skip.
            shared = mode == "linq" and args.get("skip") == args["take"]
            top = q in ("R35", "R42")
            if mode != "linq":
                wire = [("@" + name, v) for name, v in args.items()]
            elif top:
                wire = [("@p", args["take"])] + [("@" + name, v) for name, v in args.items() if name != "take"]
            else:
                wire = ([("@n", args["n"])] if "n" in args else []) + [("@p", args["skip"])]
                if not shared:
                    wire.append((f"@p{len(wire)}", args["take"]))
            arguments = [dict(ordinal=i, name=name, kind="Int", token="0x26", max_bytes=4, value=v,
                              little_endian=v.to_bytes(4, "little", signed=True).hex())
                         for i, (name, v) in enumerate(wire, 1)]
            slots = ([1] if q == "R41" else []) + list(args.values())
            if top:
                slots.insert(0, slots.pop())
            elif shared:
                slots.pop()
            skip = 0 if top else len(slots) if shared else len(slots)-1
            require(actual["arguments"] == arguments and actual["pg_values"] == slots
                    and (actual["skip"], actual["take"]) == (skip, 1 if top else len(slots))
                    and actual["rpc_nometadata"] == (mode != "tedious") and actual["matched"]
                    and not actual["nocount"], f"RPC-96 {mode} {key} wire or PG slot mismatch")
            require(actual["digest"] == digest(case["rows"]) and actual["verified_rows"] == len(case["rows"]),
                    f"RPC-96 {mode} {key} changed ordered rows")


def guard_cases(domain, all_rows, cases):
    # (identity, protocol, result or rejection). Generate mandatory recovery
    # requests separately from the online harness.
    common = [("fetch-one", all_rows[:1]), ("fetch-empty", []), ("top-all", all_rows)]
    paired = common + [("top-0", []), ("top-1", all_rows[:1]), ("top-1001", None), ("top--1", None),
                       ("top-None", None), ("fetch-0", None), ("fetch-1000", all_rows),
                       ("fetch-1001", None), ("fetch--1", None), ("fetch-None", None),
                       ("offset--1", None), ("offset-None", None), ("offset-2147483648", None)]
    for name, rows in paired:
        for protocol in ("batch", "rpc"):
            yield f"{name}-{protocol}", protocol, rows
    for name, rows in [("shared-0", None), ("shared-1", all_rows[1:2]), ("shared-1000", []),
                       ("shared-1001", None), ("separate-ones", all_rows[1:2])]:
        yield name, "rpc", rows
    for name in ("extra", "missing", "duplicate", "bigint"):
        yield name, "rpc", None
    for name in ("unordered", "percent", "ties", "limit", "skip-only", "no-rows", "no-only"):
        yield name, "batch", None
    if domain == "distinct":
        yield "top-before-distinct", "batch", None
    if domain == "wrapped":
        for key in ("R40.01", "R40.02", "R40.03", "R40.04"):
            yield "ef-" + key, "rpc", cases[key]
    for name, rows in common:
        for protocol in ("batch", "rpc"):
            yield f"nocount-{name}-{protocol}", protocol, rows


def guards(report, spec):
    rows = {c["id"]: c["rows"] for c in spec["cases"]}
    distinct = rows["R40.01"] + rows["R40.02"] + rows["R40.03"]
    domains = {
        "join": ("OrderId LineNo", [row[:2] for row in rows["R35.04"]]),
        "left": ("OrderId LineNo PaymentId?", rows["R38.01"] + rows["R38.02"] + rows["R38.03"]
                 + [[105, 1, None], [106, 1, None]]),
        "group": ("CustomerId Orders?", rows["R39.01"] + rows["R39.02"]),
        "distinct": ("PreviousOrderId?", distinct), "wrapped": ("PreviousOrderId?", distinct),
        "exists": ("OrderId", rows["R41.01"] + rows["R41.02"]),
    }
    require(set(report["domains"]) == set(domains) and report["metrics"] ==
            ["queries_started_total", "queries_rejected_total", "queries_failed_total"], "LIMIT-96 domains")
    counters = [0, 0, 0]
    for domain, (columns, all_rows) in domains.items():
        result = report["domains"][domain]
        require(result["initial"] == counters, f"LIMIT-96 {domain} initial PG counters")
        cases = []
        for name, protocol, expected in guard_cases(domain, all_rows, rows):
            cases.append((name, protocol, expected))
            if expected is None:
                cases.append((name + "-recover", "batch", []))
        require(len(result["checks"]) == len(cases), f"LIMIT-96 {domain} incomplete protocol matrix")
        for item, (name, protocol, expected) in zip(result["checks"], cases, strict=True):
            label = f"LIMIT-96 {domain} {name}"
            rejected = expected is None
            counters[int(rejected)] += 1
            require(item["id"] == name and item["protocol"] == protocol and item["counters"] == counters
                    and item["sessions"] == 1, f"{label} wrong order, counters or PG state")
            if name.startswith("ef-"):
                raw = CASES.with_name("linq.md").read_text()
                sql = re.search(r"-- R40 [^\n]*\n(.*?)\n```", raw, re.S)[1]
                case = next(c for c in spec["cases"] if c["id"] == name[3:])
                require(item["statement_sha256"] == sha256(sql.encode()).hexdigest() and
                        item["binds"] == [["p", case["args"][0], "Int"], ["p1", case["args"][1], "Int"]],
                        f"{label} changed EF statement or bindings")
            no_count = name.startswith("nocount-")
            require(item["nocount"] == no_count and item["error"] == (50001 if rejected else None)
                    and item["count"] == len(expected or []) and item["digest"] == digest(expected or [])
                    and item["metadata"] == ([] if rejected else [columns.split()]), f"{label} wrong reply")
            count = None if no_count or rejected else len(expected)
            if protocol == "batch":
                done = [["done", count, False]]
            elif rejected:
                done = [["proc", None, False, None]]
            else:
                done = [["in", count, True], ["proc", None, False, 0]]
            require(item["done"] == done and bool(item["binds"]) == (protocol == "rpc"), f"{label} TDS tokens")
        require(result["final"] == counters, f"LIMIT-96 {domain} final PG counters")
    require(counters == [329, 199, 0], "LIMIT-96 incomplete success, rejection or recovery")


def stream(report):
    require(not report["dirty"] and report["cancelled_active_page"] and report["independent_join_reads"] == 7
            and (report["successful_reads"], report["successful_rows"], report["expected_failures"])
            == (16, 2668, 4), "STREAM-96 totals or cancellation")
    lengths = {"page": [(0, 0), (1000, 13000), (1000, 13000), (1, 13), (0, 0), (1000, 13000)],
               "bytes": [(215, 1048575), (215, 1048576), (215, 1048576), (214, 1044962)],
               "late95": [(999, 9990)], "early95": [(0, 0)], "recover": [(1, 24)]}
    require(set(report["clients"]) == set(lengths), "STREAM-96 missing cases")
    for mode, expected in lengths.items():
        items = report["clients"][mode]["reports"]
        require([(r["rows"], r["rowBytes"]) for r in items] == expected, f"STREAM-96 {mode} payloads")
        for i, r in enumerate(items):
            failed = mode != "recover" and i == len(items)-1
            require(r["error"] == (50002 if failed else None) and r["closedAfterError"] == failed,
                    f"STREAM-96 {mode} incorrect terminal status")
            if mode == "page":
                require(r["slow"] == (i == 2) and r.get("skip") == [None, None, 0, 1000, 1001, None][i]
                        and r.get("take") == [0, 1000, 1000, 1000, 1, None][i], "STREAM-96 page sequence")
                done = [["done", None, False]] if failed else [["in", r["rows"], True], ["proc", None, False, 0]]
                require(r["done"] == done, "STREAM-96 incomplete page or false DONE")
    timings = report["tds_diagnostics"]
    sessions = {s["session"] for s in report["setups"] if 0 < s["tds_tls_us"] <= s["setup_us"]}
    require(len(sessions) == len(report["setups"]) == 7 and len(timings) == 16 and
            sum(t["rows"] for t in timings) == 2668 and len(report["failed_requests"]) == 4, "STREAM-96 events")
    events = timings + report["failed_requests"] + [report["attention"]]
    require(len({(t["session"], t["request"]) for t in events if t["session"] in sessions}) == 21,
            "STREAM-96 missing or overlapping events")
    for t in timings:
        require((0 < t["first_us"] <= t["total_us"]) if t["rows"] else t["first_us"] == 0,
                "STREAM-96 first-row timing")


def live(reload, overlap):
    require(reload["epochs"] == [1, 2, 3] and all(reload[name] for name in (
        "disabled", "unchanged", "idle_closed", "active_completed", "login_resumed", "signals_coalesced",
        "prevented_reuse", "cancelled", "disconnect", "shutdown_during_probe")), "LIVE-96 reload or shutdown")
    require(reload["rejected"] == ["syntax", "role", "id", "physical", "policy", "rename", "missing_column",
                                  "missing_table", "version", "price", "scale", "width", "composite_pk",
                                  "remove_edge", "nested_edge", "future", "probe_timeout"]
            and reload["drift"] == ["dropped_fk", "pending_fk", "left", "right", "collation", "write",
                                    "shipments_fk", "shipments_grant"], "LIVE-96 drift or format gates")
    require(overlap["columns"] == 16 and overlap["page_size"] == 1000 and len(overlap["replay"]) == 2
            and overlap["old_reader_checks"] == ["same", "malformed", "graph", "add", "rename"],
            "LIVE-96 paused reader coverage")
    for epoch, item in enumerate(overlap["replay"], 2):
        old = item["old"]
        require(item["current_epoch"] == epoch and item["prior_epoch"] == epoch - 1
                and item["live_old_transaction_after_publish"] and item["sessions_after"] == 0
                and old["closed"] and old["metadata"] and old["rows"] == item["verified_new_rows"] == 1000
                and old["done"] == [[1000, False]] and old["callback"] == "success", "LIVE-96 old result")
    require([(i["signal"], i["cause"], i["epoch"]) for i in overlap["interruptions"]] == [
        ("SIGHUP", "attention", 3), ("SIGHUP", "disconnect", 4), ("SIGTERM", "attention", 5),
        ("SIGTERM", "disconnect", 1)], "LIVE-96 missing interruptions")
    for i in overlap["interruptions"]:
        result = i["outcome"]
        require(i["pg_cancel_sent"] and i["live_reader_during_signal"] and i["sessions_after"] == 0
                and result["closed"] and 0 < result["rows"] < 1000 and not result["done"]
                and result["callback"] != "success", "LIVE-96 false completion or leaked session")


def unique(items):
    require(len(items) == len(dict(items)), "duplicate JSON keys in A96 evidence")
    return dict(items)


def check(folder):
    files = {"rpc96": ("observer", "observe96.py"), "guards96": ("runner", "guards96.py"),
             "stream96": ("runner", "stream96.py"), "reload96": ("reload", "reload.py"),
             "overlap96": ("observer", "overlap92.py")}
    reports = {}
    for name, (key, source) in files.items():
        path = folder / f"{name}.json"
        require(path.is_file(), f"missing A96 evidence {name}")
        report = reports[name] = json.loads(path.read_text(), object_pairs_hook=unique)
        hashes = report["sha256"]
        drained = name == "overlap96" or report["sessions_after"] == 0
        require(report["format"] == 6 and drained
                and re.fullmatch("[0-9a-f]{40}", report["revision"]) and re.fullmatch("[0-9a-f]{64}", hashes["gateway"])
                and hashes[key] == sha256((HERE / source).read_bytes()).hexdigest()
                and hashes.get("catalog96", hashes["catalog"]) == sha256(CATALOG.read_bytes()).hexdigest(),
                f"{name} source, format, revision or cleanup")
    require(len({r["revision"] for r in reports.values()}) == 1, "A96 combines multiple revisions")
    require(len({r["sha256"]["gateway"] for k, r in reports.items() if k != "rpc96"}) == 1,
            "A96 combines multiple gateway builds")
    spec = CASES.read_bytes()
    require(reports["rpc96"]["sha256"]["cases96"] == sha256(spec).hexdigest(), "RPC-96 changed fixture")
    rpc(reports["rpc96"], json.loads(spec))
    guards(reports["guards96"], json.loads(spec))
    stream(reports["stream96"])
    live(reports["reload96"], reports["overlap96"])
