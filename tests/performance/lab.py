"""Private posql-bench bridge. Only provisions disposable PostgreSQL/TLS and external clients."""
from contextlib import ExitStack, redirect_stdout
from decimal import Decimal
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import shutil
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]/"clients/orm"))
import fixture94 as fx
import fixture93
import fixture95
import g91
import g92
import g7_load
import g5_load
from g91 import require
from load import gateway, startup, gateway_cpu_seconds, rss_peak_kib
from smoke import admin, monitor, postgres, running


WRITE = threading.Lock()


def heartbeat(stop):
    while not stop.wait(7):
        emit(heartbeat=True)


def emit(**values):
    with WRITE:
        print(json.dumps(values, separators=(",", ":"), allow_nan=False), file=sys.__stdout__, flush=True)


def expected(cid, folder, item):
    aliases = {"R06v3":"R06", "R12v3":"R12", "R12v4":"R12", "R12v5":"R12",
               "R16v6":"R16", "R16v4":"R16", "R16v5":"R16", "R17v4":"R17", "R17v5":"R17"}
    code = aliases.get(item["code"], item["code"])
    require(code in {"T1","T2","R06","R12","O42"} | {f"R{i}" for i in range(15,43)}, "unknown reference")
    target = folder / (code + ".json")
    if not target.exists():
        sql = (fx.FIXTURES / (code.lower()+".sql")).read_text()
        n = item["n"]
        params = "smallint,int" if code == "R12" else "int"
        args = [-32768, 6] if code == "R12" else [4 if code == "R06" else n]
        if "args" in item:
            sys.path.insert(0, str(g91.ROOT / "docs/g9.6"))
            from check_scales import arguments
            args = item["args"]
            require(args == arguments(item["orders"])[item["code"]], "wrong workload arguments")
            params = ",".join(["int"] * len(args))
        require(all(type(x) is int for x in args), "integer fixture expected")
        # Retain SELECT order for the independent reference. Decimal and
        # bigint values cross JSON as strings, never as a JS floating-point SKU.
        raw = admin(cid, f"""
            BEGIN READ ONLY; SET LOCAL ROLE posql_reader;
            SET LOCAL search_path=pg_catalog,public;
            PREPARE ref({params}) AS SELECT COALESCE(json_agg(r),'[]')
              FROM ({sql}) r;
            EXECUTE ref({','.join(map(str,args))}); COMMIT;
        """)
        def unpack(fields):
            return [str(v) if isinstance(v, Decimal) or k in ("sku", "wide") else v for k, v in fields]
        rows = json.loads(raw, parse_float=Decimal, object_pairs_hook=unpack)
        if code in ("R22","R23","R24","R25","R26"):
            rows.sort(key=lambda v: (v[0] is not None, v[0]))
        require(len(rows) == item["rows"], "unexpected reference count "+code)
        if "args" in item:
            from check_scales import expected as scale_rows
            require(rows == scale_rows(item["orders"])[item["code"]], "wrong page oracle " + code)
        if code == "R20":
            require(sum(r[1] for r in rows) == item["orders"], "partial group input")
        if code == "R24":
            require(rows.count([None]) == 101, "lost duplicate nulls")
        if code in ("R06","R12"):
            fixture = g92.inventory() if code == "R06" else fixture93.inventory()
            case = next(x for x in fixture["cases"] if x["id"] == ("R06.02" if code == "R06" else "R12.04"))
            require(rows == case["rows"] and args == case["args"], "legacy oracle mismatch")
        target.write_text(json.dumps(dict(id=code, args=args, rows=rows),ensure_ascii=False))
    return target


def checkpoint(client, token):
    require(startup(client) == token, "missing barrier "+token)


def snapshot(port, rows):
    if not port:
        return {}
    # The last DONE may reach a worker just before the session increments
    # its duration and row counters. Never use a half-published boundary.
    deadline = time.monotonic() + 1
    while True:
        data = g5_load.metrics(port)
        queries = data["posql_queries_started_total"]
        if (queries == data["posql_query_duration_seconds_count"]
                and queries * rows == data["posql_rows_total"]):
            return data
        require(time.monotonic() < deadline, "unfinished results at measurement barrier")
        time.sleep(.01)


def measure(cid, observer, pg, cert, creds, folder, item):
    path = expected(cid, folder, item)
    code, mode = item["code"], item["client"]
    workers, warm, duration = item["sessions"], item["warm"], item["duration"]
    args = [str(workers), str(warm), str(duration), path]
    port = None
    require(g7_load.lab.sessions(observer) == 0, "leaked session on entry")
    with ExitStack() as stack:
        if item["side"] == "pg":
            env = pg
            cmd = [sys.argv[1], "postgres", code, *args]
            server = None
        else:
            catalog = {3: fixture93.CATALOG, 4: fx.CATALOG, 5: fixture95.CATALOG,
                       6: fixture95.CATALOG.with_name("lab-v6.toml")}[item["format"]]
            settings = pg | {"POSQL_SQL_PROFILE":"catalog-v1", "POSQL_CATALOG_FILE":str(catalog)}
            server, env = stack.enter_context(gateway(settings, creds, cert, binary=item["binary"], secure=True))
            port = int(server.stdout.readline().strip().rsplit(":",1)[1])
            cmd = (["node", g91.TEDIOUS.with_name("g94.mjs"), path, "bench", code,
                    str(warm), str(duration), str(workers)] if mode == "tedious"
                   else ["dotnet", g91.CLIENT, "bench94", mode, code, *args])
        start = time.monotonic()
        with running(cmd, env | {"TZ":"UTC"}) as client:
            checkpoint(client, "READY")
            setup_ms = int((time.monotonic()-start)*1000)
            pids = g7_load.tls_sessions(observer, workers)
            emit(phase="warmup")
            g5_load.send(client, "GO")
            checkpoint(client, "WARMED")
            before = snapshot(port, item["rows"])
            process = server or client
            emit(phase="measure")
            cpu = gateway_cpu_seconds(process)
            started = time.monotonic()
            g5_load.send(client, "MEASURE")
            if duration == 30:
                # The barrier reader itself permits 30 seconds.
                time.sleep(duration)
            checkpoint(client, "FINISHED")
            spent = time.monotonic()-started
            cpu_us = round((gateway_cpu_seconds(process)-cpu)*1_000_000)
            rss = rss_peak_kib(process)
            require(spent >= duration - .002, "measurement shorter than requested")
            require(g7_load.tls_sessions(observer, workers) == pids, "backend changed")
            emit(phase="verify")
            after = snapshot(port, item["rows"])
            raw, _ = client.communicate("DUMP\n",timeout=40)
            require(client.returncode == 0, "worker failure")
            result = json.loads(raw)
        cleanup = g7_load.cleanup(observer,pids,port)
        count = len(result["samples_us"])
        if port:
            for name, goal in (("queries_started_total",count),("rows_total",count*item["rows"]),
                               ("queries_failed_total",0),("queries_rejected_total",0),
                               ("query_duration_seconds_count",count)):
                key="posql_"+name
                require(after[key]-before[key] == goal, "counter mismatch: "+key)
        result.update(setup_ms=setup_ms, cleanup_us=round(cleanup*1_000_000), rss_kib=rss,
                      cpu_us=cpu_us, sessions_after=0, locks_after=0,
                      verified_rows=count*item["rows"], oracle=hashlib.sha256(path.read_bytes()).hexdigest())
        emit(result=result)


def fingerprint(cid, scale, scoped):
    # Hash canonical text in primary-key order. Only fixed identifiers from the lab.
    tables = [("customers","customer_id",109), ("regions","region_id",2),
              ("products","product_id",6), ("orders","order_id",scale),
              ("order_lines","order_id,line_no",2*scale-(200 if scoped else 0)),
              ("payments","payment_id",2*scale)]
    if scoped:
        tables.append(("shipments", "shipment_id", scale))
    data = {}
    for table, key, rows in tables:
        count, digest = admin(cid, f"""
            SET DateStyle='ISO, YMD';
            SELECT count(*), encode(sha256(convert_to(
                string_agg(t::text, chr(10) ORDER BY {key}), 'UTF8')), 'hex')
            FROM public.{table} AS t;
        """).split("|")
        require(int(count) == rows and len(digest)==64, "wrong data "+table)
        data[table] = [rows, digest]
    return data


def main():
    scale = int(sys.argv[2])
    version = int(sys.argv[3])
    require(version in (3,4,5,6), "unknown lab format")
    scoped = version >= 5
    require(shutil.disk_usage(".").free > (2_500_000_000 if scale == 1_000_000 else 1_300_000_000),
            "insufficient workspace for disposable PostgreSQL")
    with tempfile.TemporaryDirectory() as temp, postgres(parallel_lab=True) as (cid, pg):
        folder = Path(temp)
        pg, cert, tds, login = g7_load.secure_pg(cid, pg, folder)
        (fixture95 if scoped else fx).install(cid, orders=scale)
        require(admin(cid, "SHOW server_version_num") == "170012", "expected PG 17.12")
        with monitor(cid) as observer:
            emit(phase="ready", fixture=fingerprint(cid,scale,scoped))
            for line in sys.stdin:
                item = json.loads(line)
                require(item["orders"] == scale, "wrong scale")
                require(item["format"] in ((version,) if scoped else (3,4)), "wrong fixture")
                measure(cid, observer, pg, cert, tds | login, folder, item)


if __name__ == "__main__":
    stop = threading.Event()
    thread = threading.Thread(target=heartbeat, args=(stop,), daemon=True)
    thread.start()
    try:
        with redirect_stdout(sys.stderr):
            main()
    finally:
        stop.set()
        thread.join()
