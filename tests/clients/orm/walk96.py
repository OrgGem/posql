#!/usr/bin/env python3
"""WALK-96. Compare ordered TDS pages to whole reads on disposable fixtures only."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

import g96
from g96 import admin, fx, g4, g7_lab, g92, hashes, postgres, recheck, require, save
from check_scales import SCALES, arguments, expected, execute


def whole(cid, code, values):
    # Only closed fixture prefixes are allowed. No CLI strings reach EXECUTE.
    fixed = recheck.CURSORS[0] if code == "R42" else recheck.WALKS[code][0]
    require(values == fixed and all(type(n) is int for n in values), "unexpected walk prefix")
    query = recheck.READS[code][2]
    types = "(" + ",".join("int" for _ in values) + ")" if values else ""
    binds = "(" + ",".join(map(str, values)) + ")" if values else ""
    raw = admin(cid, f"""
        BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
        SET LOCAL ROLE posql_reader;
        SET LOCAL search_path=pg_catalog,public;
        PREPARE ordered{types} AS SELECT json_agg(r) FROM ({query}) AS r;
        EXECUTE ordered{binds};
        ROLLBACK;
    """)
    return json.loads(raw, object_pairs_hook=lambda pairs: [v for _, v in pairs])


def walks(cid):
    pages = []
    for code, (fixed, count) in recheck.WALKS.items():
        rows = whole(cid, code, fixed)
        require(len(rows) == count, code)
        for i, start in enumerate(range(0, count + 2, 2)):
            pages.append(dict(id=f"{code}.{i+1:02}", args=fixed + [start, 2], rows=rows[start:start+2]))
        require(not pages[-1]["rows"], "missing empty page")
    lines = whole(cid, "R42", recheck.CURSORS[0])
    require(len(lines) == 7, "line count")
    cursor = [100, 0]
    for i, pair in enumerate(recheck.CURSORS):
        require(cursor == pair, "continuation key")
        rows = lines[i*2:i*2+2]
        pages.append(dict(id=f"R42.{i+1:02}", args=cursor + [2], rows=rows))
        if rows:
            cursor = rows[-1][:2]
    require(len(pages) == 31 and not pages[-1]["rows"], "incomplete walk")
    return pages


def exercise(cid, service, folder, scale):
    data = recheck.inventory()
    inputs = folder / "pages.json"
    client = service.client | {"TZ": "UTC"}

    def read(cases):
        return g96.paged(cid, client, dict(data, cases=cases), inputs, False, snapshots=False)

    if scale:
        cases = []
        for key in ("R42", "O42"):
            args = arguments(scale)[key]
            rows = execute(cid, key, args)
            require(rows == expected(scale)[key], "reference mismatch")
            cases.append(dict(id=key + ".01", args=args, rows=rows))
        require(cases[0]["rows"] == cases[1]["rows"], "seek/offset mismatch")
        data["queries"]["O42"] = dict(data["queries"]["R42"], params=["skip", "take"])
        return read(cases)

    result = dict(fixed=read(walks(cid)))
    wrapped = [dict(c, id=c["id"].replace("R40", "W40"))
               for c in data["cases"] if c["id"].startswith("R40.")]
    save(inputs, dict(cases=wrapped))
    result["wrapped"] = g92.execute(cid, client, ["node", g96.TEDIOUS, inputs, "matrix"])
    for request, observed in zip(wrapped, result["wrapped"], strict=True):
        require(observed["id"] == request["id"] and observed["metadata"]
                and observed["digest"] == g96.digest(request["rows"]), "wrapped DISTINCT")
    changes = []
    for statement in (None, "INSERT INTO public.orders VALUES(107,1,106)",
                      "DELETE FROM public.orders WHERE order_id=107"):
        if statement:
            admin(cid, statement)
        rows = whole(cid, "R37", [])
        changes.append(dict(first=rows[:4], clients=read([
            dict(id="R37.01", args=[0, 2], rows=rows[:2]),
            dict(id="R37.02", args=[2, 2], rows=rows[2:4]),
        ])))
    require(changes[0]["first"] == changes[2]["first"]
            and changes[0]["first"][1] == changes[1]["first"][2] == [104, 102], "OFFSET drift")
    return dict(result, changes=changes)


def run(args):
    require(not args.out.exists(), "use a new evidence path")
    report = dict(revision=subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
                  sha256=hashes(dict(binary=args.binary, gateway_catalog=g96.CATALOG, client=g96.CLIENT,
                                      tedious=g96.TEDIOUS, harness=Path(__file__))))
    scales = SCALES if args.seek_only else {"walk": None, **SCALES}
    for name, scale in scales.items():
        with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
            folder = Path(tmp)
            pg, cert, tds, login = g7_lab.secure_pg(cid, pg, folder)
            fx.install(cid, orders=scale)
            pg.update(POSQL_SQL_PROFILE="catalog-v1", POSQL_CATALOG_FILE=str(g96.CATALOG))
            with g4.gateway(cert, pg, tds, login, binary=args.binary) as service:
                service.get("/ready")
                before = service.metric("queries_started_total")
                report[name] = exercise(cid, service, folder, scale)
                require(service.metric("queries_started_total") - before == (6 if scale else 115),
                        "unexpected execution count")
                service.get("/ready")
            g4.connections(cid, 0)
    save(args.out, report)
    if args.seek_only:
        print("PASS SEEK-96 18 seek/offset")
        return
    print("PASS WALK-96 93 fixed, 4 wrapped, 18 changing, 18 seek/offset")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--seek-only", action="store_true", help="S1 checks without S2–S4 operations")
    run(p.parse_args())
