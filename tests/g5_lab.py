#!/usr/bin/env python3
"""G5 lab-only phase diagnostics and G5 → G4 recovery on two TLS endpoints."""
import argparse
import errno
from math import ceil
from pathlib import Path
import secrets
import socket
import tempfile
import time

import g4
from g5_load import DOTNET, G4, RELEASE, fixture, hashes, require, save
from load import gateway, percentiles, sessions
from smoke import admin, certs, monitor, postgres, running


def summarize(rows):
    require(rows, "missing timing samples")
    result = {"n": len(rows)}
    for field in sorted(rows[0].keys() - {"session", "request"}):
        values = sorted(row[field] for row in rows)
        result[field] = {f"p{p}": values[ceil(p * len(values) / 100) - 1] for p in (50, 95, 99)}
    return result


def timings(log, n, size, shape):
    # One session only. PG emits no correlation labels. Pair by order and
    # verify both the sequence and number of requests before taking percentiles.
    events = {"pg": [], "compile": [], "tds": []}
    for line in log.splitlines():
        if "profile=" not in line:
            continue
        fields = dict(pair.split("=", 1) for pair in line.split())
        kind = fields.pop("profile")
        values = {key: int(v) for key, v in fields.items()}
        seq = len(events[kind]) + 1
        require(values.get("request", seq) == seq, "unexpected request order")
        if kind != "compile":
            require(values["rows"] == (1 if seq % 2 else size), "profile row mismatch")
        events[kind].append(values)
    require(all(len(v) == 2*n for v in events.values()), "incomplete server diagnostics")
    table = events["pg"][1::2]
    require(all(row["catalog_hit"] == row["select_hit"] == int(i > 0)
                for i, row in enumerate(table)), "unexpected statement reuse")
    if shape == "names" and size == 256:
        require(all(r["packets"] == 3 and r["bytes"] == 7755 for r in events["tds"][1::2]),
                "unexpected wire layout")
    return {kind: summarize(records[1::2]) for kind, records in events.items()}


def diagnostic(folder, pg, creds, observer, candidate, size, shape, enabled):
    with tempfile.TemporaryFile(mode="w+") as log:
        with gateway(pg, creds, folder, binary=candidate, profile=log if enabled else None) as (_, env):
            with running(["dotnet", DOTNET, "load", "1", "0", "2", str(size), shape], env) as client:
                stdout, _ = client.communicate("GO\nMEASURE\nDUMP\n", timeout=25)
                require(client.returncode == 0, "diagnostic workload failed")
            g4.eventually(lambda: sessions(observer) == 0, "sessions remain after diagnostic")
        lines = stdout.splitlines()
        require(lines[:2] == ["READY", "WARMED"] and lines[2].startswith("FINISHED "),
                "diagnostic client did not synchronize")
        require(int(lines[2].split()[1]) >= 2_000_000, "short diagnostic")
        stats = percentiles("\n".join(lines[3:]), 1, ("small", "large", "first", "tail"))
        stats.update(rows=size, shape=shape, profile=enabled)
        if enabled:
            log.seek(0)
            stats["server"] = timings(log.read(), stats["large"]["n"], size, shape)
        print(f"PASS diagnostic {shape} {size} profile={int(enabled)} n={stats['large']['n']}")
        return stats


def require_refused(client):
    # SqlClient can spend the connection timeout retrying a closed listener.
    # A successful TCP open, even followed by TDS 50002, fails this check.
    with socket.socket() as sock:
        sock.settimeout(1)
        result = sock.connect_ex((g4.HOST, int(client["POSQL_PORT"])))
    require(result == errno.ECONNREFUSED, f"expected ECONNREFUSED, connect_ex returned {result}")


def recovery(folder, cid, pg, login, base, candidate):
    # Two different login roles allow pg_stat_activity to distinguish gateways.
    source, first, second = folder / "pg", folder / "original", folder / "candidate"
    g4.identity(source)
    old_cert, new_cert = g4.identity(first), g4.identity(second)
    g4.install_pg_certs(cid, source, second)
    g4.tls_profile(cid, "good")
    secure = pg | dict(PGHOST=g4.HOST, POSQL_PG_CA=str(source / "ca.pem"))
    password = secrets.token_hex(24)
    admin(cid, f"""
        CREATE ROLE posql_candidate LOGIN PASSWORD '{password}';
        GRANT USAGE ON SCHEMA public TO posql_candidate;
        GRANT SELECT ON public.customers TO posql_candidate;
    """)
    alternate = secure | dict(PGUSER="posql_candidate", PGPASSWORD=password)
    fixture(cid, 256)
    with g4.gateway(first, secure, old_cert, login, binary=base) as old, g4.gateway(
            second, alternate, new_cert, login, binary=candidate) as new:
        old.get("/ready")
        new.get("/ready")
        g4.probe(new.client, "read256")
        g4.connections(cid, 0)
        with g4.held(new.client) as read:
            g4.connections(cid, 1, candidate=1)
            report = {}

            def mark(name):
                report[name] = (time.monotonic() - start) * 1000

            start = time.monotonic()
            new.process.terminate()
            g4.eventually(lambda: new.metric("draining") == 1, "no SIGTERM drain")
            new.get("/ready", 503)
            mark("ready_503_ms")
            require_refused(new.client)
            mark("refused_ms")
            read()
            mark("held_read_ms")
            g4.probe(old.client, "read256")
            mark("verified_ms")
            require(old.metric("rows_total") == 256, "wrong recovery row count")
            g4.connections(cid, 1, candidate=1)
            mark("candidate_only_ms")
        mark("held_closed_ms")
        require(new.process.wait(timeout=12) == 0, "drain failed")
        mark("exited_ms")
        g4.connections(cid, 0)
        mark("clean_ms")
        print("BACK-05 elapsed since SIGTERM", report, flush=True)
        require(report["clean_ms"] < 10_000, "drain deadline exceeded")
        require(old.metric("sessions_active") == 0, "G4 still active")
    print(f"PASS BACK-05 read 256 via G4 in {report['verified_ms']:.1f} ms, clean in {report['clean_ms']:.1f} ms")
    return report | dict(sessions_after=0)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--g4", type=Path, required=True)
    cli.add_argument("--candidate", type=Path, default=RELEASE / "posql-server")
    cli.add_argument("--out", type=Path, required=True)
    args = cli.parse_args()
    require(not args.out.exists(), "output exists")
    files = dict(g4=args.g4, g5=args.candidate, load=DOTNET, probe=g4.PROBE[1])
    digest = hashes(files)
    require(digest["g4"] != digest["g5"], "expected different binaries")
    login = dict(POSQL_USER="lab", POSQL_PASSWORD=secrets.token_hex(24))
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        creds = login | certs(folder)
        results = []
        with monitor(cid) as observer:
            for shape in ("names", "id", "unicode"):
                for size in ((1, 16, 256, 1000) if shape == "names" else (256,)):
                    fixture(cid, size, unicode=shape == "unicode")
                    for enabled in (False, True):
                        results.append(diagnostic(folder, pg, creds, observer, args.candidate,
                                                  size, shape, enabled))
        back = recovery(folder, cid, pg, login, args.g4, args.candidate)
        require(hashes(files) == digest, "binaries changed")
        save(args.out, dict(baseline=G4, sha256=digest, diagnostics=results, rollback=back))


if __name__ == "__main__":
    main()
