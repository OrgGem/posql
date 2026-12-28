"""Offline APP/WALK/MAP/BACK-96 replay, including the S0–S5 development gates."""
from collections import Counter
from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import re
import runpy
import sys
import tomllib
from unittest.mock import patch

if not __debug__:
    raise RuntimeError("verification requires assertions enabled")

# Freeze all 420 earlier client observations and 16 CTEs at G9.5. The SQL
# fingerprint covers one complete Dapper and Tedious command per R35–R42
# from the S0 v5 rejection run, independent of the successful v6 results.
MATRIX95 = "94674af91ac8a4a5756500f25d024ef787ee52f0442207a8ab7ce4a18bef28b0"
SQL96 = "ef59e8668159011f6cefce6bea939a34abb7250e4a161543683a18cb2de241d1"
CLIENTS = {"linq", "dapper", "tedious"}
TOTALS = (420, 444, 480, 504, 516, 516, 516)


def load(path):
    def unique(pairs):
        fields = dict(pairs)
        assert len(fields) == len(pairs), f"duplicate JSON key in {path}"
        return fields

    return json.loads(path.read_bytes(), object_pairs_hook=unique)


def canonical(data):
    # Exact JSON types matter, especially false vs 0 and true vs 1.
    return json.dumps(data, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()


def same(actual, expected, label):
    assert canonical(actual) == canonical(expected), label


def sha(path):
    return sha256(path.read_bytes()).hexdigest()


def helpers(root):
    # The two releases use the same import names for incompatible oracles.
    # Restore both the module cache and import paths even on failure.
    with (patch.object(sys, "dont_write_bytecode", True), patch.object(sys, "path", sys.path.copy()),
          patch.dict(sys.modules)):
        for name in ("recheck", "check_scales", "g96", "map96"):
            sys.modules.pop(name, None)
        sys.path.insert(0, str(root / "docs/g9.5"))
        prior = runpy.run_path(str(root / "docs/g9.5/verify.py"))
        original = prior["HERE"] / "matrix95.json"
        assert sha(original) == MATRIX95
        previous = load(original)
        prior["matrix"](previous)

        for name in ("recheck", "check_scales"):
            sys.modules.pop(name, None)
        sys.path.insert(0, str(root / "docs/g9.6"))
        import map96
        import check_scales
        assert map96.ROOT == root and check_scales.HERE == root / "docs/g9.6"
        return previous, map96, check_scales


def renamed(text):
    for i, entry in enumerate(tomllib.loads(text)["tables"]):
        name = entry["physical"][1]
        text = text.replace(f'["public", "{name}"]', f'["public", "Area {i}.{name}"]')
        for column in entry["columns"]:
            col = column["column"]
            text = text.replace(f'column = "{col}"', f'column = "Item.{col}"')
    return {"catalog": sha256(text.encode()).hexdigest()}


def walk_cases(root, oracle):
    # Reconstruct the full ordered scans from the small tables. Never use
    # the first or last row in a *reported* page as the next seek anchor.
    fx = load(root / "docs/g9.4/cases.json")["fixture"]
    customers = load(root / "docs/g9.2/cases.json")["fixture"]["Customers"]["rows"]
    shipments = load(root / "docs/g9.5/cases.json")["fixture"]["Shipments"]["rows"]
    orders = fx["Orders"]["rows"]
    lines = sorted([i, j, qty] for i, j, _, qty, _ in fx["OrderLines"]["rows"])
    counts = Counter(buyer for _, buyer, _ in orders)
    whole = {
        "R36": [[c, None] for c, *_ in customers if c not in counts] +
               [[buyer, i] for i, buyer, _ in sorted(orders)],
        "R37": sorted([[i, p] for i, _, p in orders], key=lambda r: (-(r[1] or 0), r[0])),
        "R38": [[i, j, payment] for i, j, _ in lines for payment in
                (sorted(p for p, order, _ in fx["Payments"]["rows"] if order == i) or [None])],
        "R39": [[buyer, n] for buyer, n in sorted(counts.items())],
        "R40": [[None]] + [[p] for p in sorted({p for _, _, p in orders if p is not None})],
        "R41": [[i] for i in sorted({i for _, i, day in shipments if day is not None and day <= 9})],
    }
    pages = []
    for code, (prefix, n) in oracle.WALKS.items():
        assert len(whole[code]) == n
        for start in range(0, n + 2, 2):
            pages.append(dict(id=f"{code}.{start//2+1:02}", args=prefix + [start, 2],
                              rows=whole[code][start:start+2]))
        assert not pages[-1]["rows"]
    for i, pair in enumerate(oracle.CURSORS):
        assert pair == ([100, 0] if not i else pages[-1]["rows"][-1][:2])
        pages.append(dict(id=f"R42.{i+1:02}", args=pair + [2], rows=lines[2*i:2*i+2]))
    assert len(pages) == 31 and not pages[-1]["rows"]
    old = whole["R37"][:4]
    new = [[107, 106], *old[:3]]
    assert old[1] == new[2] == [104, 102]
    return pages, (old, new, old)


class Replay:
    def __init__(self, root, here):
        self.root, self.here = root, here
        self.old, self.mapping, self.scales = helpers(root)
        self.app = self.mapping.g96
        data = self.app.recheck.inventory()
        self.cases = data["cases"]
        self.queries = data["queries"] | {"W40": {"params": ["p", "p1"]},
                                          "O42": {"params": ["skip", "take"]}}
        self.catalog = {5: sha(self.app.fx.CATALOG), 6: sha(self.app.CATALOG)}
        self.remap = renamed(self.app.CATALOG.read_text())
        self.linq = dict(re.findall(r"-- (R[0-9.]+) [^\n]+\n(.*?)\n```",
                                    (self.app.SPEC / "linq.md").read_text(), re.S))
        assert len(self.linq) == 12
        base = self.report("development/base-v5")
        self.sql = {k: {r["id"][:3]: r["command"]["sql"] for r in base["rejected"][k]
                        if r["id"].endswith(".01")} for k in ("dapper", "tedious")}
        assert sha256(canonical(self.sql)).hexdigest() == SQL96
        self.inputs = dict(cases96=self.app.recheck.SHA256, linq=sha(self.app.SPEC / "linq.md"),
                           oracle=sha(Path(self.app.recheck.__file__)), harness96=sha(Path(self.app.__file__)),
                           tedious96=sha(self.app.TEDIOUS), client=base["sha256"]["client"])
        self.pages, self.changes = walk_cases(root, self.app.recheck)

    def report(self, name):
        return load(self.here / (name + ".json"))

    def command(self, mode, code, binds):
        if code == "W40":
            assert mode == "tedious"
            sql = " ".join(self.linq["R40"].split()).replace("( ", "(").replace(" )", ")")
        elif code == "O42":
            if mode == "linq":
                sql = re.sub(r"WHERE .*\n", "", self.linq["R42"].replace(" TOP(@p)", ""))
                sql += "\nOFFSET @p ROWS FETCH NEXT @p1 ROWS ONLY"
            else:
                sql = "SELECT" + self.sql[mode]["R42"].split(")", 1)[1].split(" WHERE ")[0]
                sql += " ORDER BY o.Id,l.LineNo OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY"
        elif mode == "linq":
            sql = self.linq[code]
            if "OFFSET" in sql and binds[-1][0] == "@p":
                sql = re.sub(r"FETCH NEXT @p[12]", "FETCH NEXT @p", sql)
                assert sql == self.linq.get(code + ".02", sql)
        else:
            sql = self.sql[mode][code]
        types = [dict(name=name, type="Int") for name, _ in binds]
        if mode != "tedious":
            for param in types:
                # EF infers @n nullability from Shipments.DeliveredDay.
                nullable = mode == "linq" and code == "R41" and param["name"] == "@n"
                param.update(size=0, precision=0, scale=0, nullable=nullable)
        return dict(sql=sql, types=types)

    def page(self, mode, case, reject=False):
        key, rows = case["id"], case["rows"]
        code = key[:3]
        binds = self.app.binds(case, self.queries[code], mode)
        row = dict(id=key, binds=binds, command=self.command(mode, code, binds))
        if reject:
            return dict(row, error=50001)
        n = len(rows)
        row.update(metadata=True, verifiedRows=n, digest=sha256(canonical(rows)).hexdigest())
        if mode == "tedious":
            row["done"] = [["in", n, True], ["proc", None, False, 0]]
        return row

    def expect(self, actual, cases, reject=False):
        assert set(actual) == (CLIENTS if cases else set())
        for mode, entries in actual.items():
            assert len(entries) == len(cases), mode
            for entry, case in zip(entries, cases, strict=True):
                same(entry, self.page(mode, case, reject), (mode, case["id"]))

    def matrix(self, data, stage=6, *, fmt=6, remap=False, image=None):
        assert data["dirty"] is False and data["image"] == image
        assert data["started"] < data["finished"] and data["postgres"].startswith("17.12 ")
        assert re.fullmatch("[0-9a-f]{40}", data["revision"])
        assert all(re.fullmatch("[0-9a-f]{64}", v) for v in data["sha256"].values())
        assert ("gateway" in data["sha256"]) == (image is None)
        assert (self.inputs | {"catalog": self.catalog[fmt]}).items() <= data["sha256"].items()
        assert ("remap" in data) == remap
        if remap:
            same(data["remap"], self.remap, "physical names")
        for key, value in dict(format=fmt, stage=stage, reads=TOTALS[stage],
                               sessions_after=0, cte_reads=16).items():
            same(data[key], value, key)
        same(data["cte"], self.old["cte"], "16 CTEs")
        yes, no = [], []
        for case in self.cases:
            (yes if self.app.FIRST[case["id"][:3]] <= stage else no).append(case)
        assert 420 + 3 * len(yes) == data["reads"]
        assert set(data["clients"]) == CLIENTS
        for mode, entries in data["clients"].items():
            same(entries[:140], self.old["clients"][mode], (mode, "R01–R34"))
            if stage >= 4:
                counts = [row["verifiedRows"] for row in entries]
                assert (len(counts), sum(counts), counts.count(0)) == (172, 340, 43)
                assert sum(len(row["binds"]) for row in entries[140:]) == (76 if mode == "linq" else 80)
        self.expect({mode: rows[140:] for mode, rows in data["clients"].items() if rows[140:]}, yes)
        self.expect(data["rejected"], no, True)

    def image(self, report, image_id):
        assert image_id and report["revision"] == self.candidate["revision"]
        self.matrix(report, image=image_id)

    def walk(self, data, base, seek_only=False):
        self.build(data, base, "binary")
        h = data["sha256"]
        assert h["gateway_catalog"] == self.catalog[6] and h["tedious"] == self.inputs["tedious96"]
        assert h["harness"] == sha(Path(self.app.__file__).with_name("walk96.py"))
        keys = {"revision", "sha256", "S", "M", "L"}
        assert set(data) == (keys if seek_only else keys | {"walk"})
        for name, scale in self.scales.SCALES.items():
            args, rows = self.scales.arguments(scale), self.scales.expected(scale)
            assert rows["O42"] == rows["R42"] and len(rows["O42"]) == 100
            self.expect(data[name], [dict(id=k + ".01", args=args[k], rows=rows[k]) for k in ("R42", "O42")])
        if seek_only:
            return
        walk = data["walk"]
        self.expect(walk["fixed"], self.pages)
        wrapped = [dict(c, id="W40" + c["id"][3:]) for c in self.cases if c["id"].startswith("R40.")]
        same(walk["wrapped"], [self.page("tedious", c) for c in wrapped], "wrapped DISTINCT")
        for change, first in zip(walk["changes"], self.changes, strict=True):
            same(change["first"], first, "OFFSET after INSERT/DELETE")
            self.expect(change["clients"], [dict(id=f"R37.{i+1:02}", args=[2*i, 2],
                                                rows=first[2*i:2*i+2]) for i in range(2)])

    def build(self, data, base, field="gateway"):
        assert data["revision"] == base["revision"]
        assert data["sha256"][field] == base["sha256"]["gateway"]
        assert data["sha256"]["client"] == self.inputs["client"]

    def mapped(self, data):
        self.build(data, self.candidate)
        expected = self.inputs | dict(catalog96=self.catalog[6], runner=sha(Path(self.mapping.__file__)))
        assert expected.items() <= data["sha256"].items()
        assert data["postgres"] == self.candidate["postgres"]
        self.mapping.verify(data)
        self.expect(data["clients"], self.cases)

    def back(self, data):
        self.build(data, self.candidate)
        h = data["sha256"]
        assert h["old"] == self.old["sha256"]["gateway"]
        assert h["v5"] == self.catalog[5] and h["v6"] == self.catalog[6]
        assert h["runner"] == sha(Path(self.app.__file__).with_name("back96.py"))
        assert h["runner96"] == self.inputs["harness96"]
        for run, n in zip(data["runs"], (3, 9), strict=True):
            stamp = run["snapshots"][0]
            assert re.fullmatch("[0-9a-f]{64}", stamp)
            part = slice(10) if n == 3 else slice(10, 140)
            expected = dict(customers=n, snapshots=[stamp]*4, drained_rows=n, ready_while_draining=503,
                            refused_new=True, rejected_format6=True, sessions_after=0,
                            reads=30 if n == 3 else 390, cte_reads=0 if n == 3 else 16,
                            clients={m: rows[part] for m, rows in self.old["clients"].items()},
                            cte={} if n == 3 else self.old["cte"])
            same(run, expected, f"BACK-96 {n} customers")
        assert data["runs"][0]["snapshots"] != data["runs"][1]["snapshots"]

    def negative(self):
        # No file checksum is consulted here. Recompute the ordered digest
        # after dropping/reordering rows and replacing a NULL by an empty page.
        def reject(mode, key, **changes):
            copy = deepcopy(self.candidate)
            target = next(r for r in copy["clients"][mode][140:] if r["id"] == key)
            target.update(changes)
            try:
                self.matrix(copy)
            except AssertionError:
                return
            raise AssertionError(f"accepted changed {mode} {key} {list(changes)}")

        rows = self.cases[2]["rows"]
        for altered in (rows[:-1], rows[::-1]):
            reject("dapper", "R35.03", verifiedRows=len(altered), digest=self.app.digest(altered))
        reject("linq", "R40.01", verifiedRows=0, digest=self.app.digest([]))
        reject("tedious", "R42.02", id="R42.01")
        reject("linq", "R37.02", binds=[["@p", 2], ["@p1", 2]])
        reject("dapper", "R39.01", binds=[["@n", True], ["@skip", 0], ["@take", 2]])
        reject("linq", "R41.04", metadata=False)
        reject("tedious", "R40.01", done=[["in", 0, True], ["proc", None, False, 0]])

    def verify(self):
        steps = [self.report(f"development/matrix{i}") for i in range(6)]
        for i, step in enumerate(steps):
            self.matrix(step, i)
        self.candidate = self.report("matrix96")
        self.matrix(self.candidate)
        base = self.report("development/base-v5")
        self.matrix(base, 0, fmt=5)
        assert base["sha256"]["gateway"] == self.old["sha256"]["gateway"]
        assert base["revision"] == steps[0]["revision"]
        for name, step in (("development/base-s0gw", steps[0]), ("legacy96", self.candidate)):
            legacy = self.report(name)
            self.build(legacy, step)
            self.matrix(legacy, 0, fmt=5)
        for name, i, step in (("development/remap4", 4, steps[4]), ("renamed96", 6, self.candidate)):
            renamed_data = self.report(name)
            self.build(renamed_data, step)
            self.matrix(renamed_data, i, remap=True)
        self.walk(self.report("development/seek1"), steps[1], True)
        self.walk(self.report("walk96"), self.candidate)
        self.mapped(self.report("map96"))
        self.back(self.report("back96"))
        self.negative()


def check(root, here):
    replay = Replay(Path(root).resolve(), Path(here).resolve())
    replay.verify()
    return replay
