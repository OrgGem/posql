#!/usr/bin/env python3
"""G4 staging-mode checks in a local lab. Never use an external PostgreSQL host."""

from contextlib import contextmanager
from http.client import HTTPConnection
import os
from pathlib import Path
import re
import select
import secrets
import subprocess as sp
import tempfile
import time

from smoke import CLIENT, ROOT, admin, certs, docker, lab_env, lock_probe, monitor, postgres, running

BINARY = Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")) / "debug/posql-server"
PROBE = ["dotnet", CLIENT / "bin/Debug/net10.0/PoSQL.Smoke.dll", "probe"]
HOST = "127.0.0.1"


def check(ok, reason):
    if not ok:
        raise RuntimeError(reason)


def eventually(condition, reason, seconds=3):
    end = time.monotonic() + seconds
    while not condition():
        if time.monotonic() >= end:
            raise RuntimeError(reason)
        time.sleep(0.05)


def identity(folder):
    folder.mkdir()
    return certs(folder)


def install_pg_certs(cid, trusted, untrusted):
    # Issue a second leaf signed by the right CA but missing the IP SAN.
    (trusted / "wrong.ext").write_text(
        "subjectAltName=DNS:other.invalid\nextendedKeyUsage=serverAuth\n")
    sp.run(["openssl", "x509", "-req", "-days", "1", "-in", "server.csr",
            "-CA", "ca.pem", "-CAkey", "ca.key", "-CAcreateserial",
            "-out", "wrong.pem", "-extfile", "wrong.ext"],
           cwd=trusted, stderr=sp.PIPE, check=True)
    for name, source, leaf in (("good", trusted, "server.pem"),
                               ("badname", trusted, "wrong.pem"),
                               ("badca", untrusted, "server.pem")):
        for extension, file in (("pem", leaf), ("key", "server.key")):
            # Run as postgres, transfer keys over stdin, never in CLI arguments.
            docker("exec", "-i", "-u", "postgres", cid, "sh", "-ec",
                   f'umask 077; cat > "$PGDATA/{name}.{extension}"',
                   sql=(source / file).read_text())


def tls_profile(cid, profile):
    """Replace PG's leaf or turn off TLS, leaving established sessions intact."""
    name = "good" if profile == "off" else profile
    mode = "off" if profile == "off" else "on"
    reload_ok = admin(cid, f"""
        ALTER SYSTEM SET ssl_cert_file = '{name}.pem';
        ALTER SYSTEM SET ssl_key_file = '{name}.key';
        ALTER SYSTEM SET ssl = '{mode}';
        SELECT pg_reload_conf();
    """)
    check(reload_ok == "t", "PostgreSQL could not reload")
    eventually(lambda: admin(cid, "SHOW ssl; SHOW ssl_cert_file;") == f"{mode}\n{name}.pem",
               f"PG did not accept TLS profile {profile}")


def connections(cid, expected, seconds=3, *, candidate=0):
    # The only gateway sessions allowed here belong to the two disposable roles.
    sql = """
        SELECT count(*), count(*) FILTER (WHERE s.ssl),
               count(*) FILTER (WHERE a.usename='posql_candidate')
        FROM pg_stat_activity a JOIN pg_stat_ssl s USING (pid)
        WHERE a.usename IN ('posql_reader','posql_candidate')
    """
    eventually(lambda: admin(cid, sql) == f"{expected}|{expected}|{candidate}",
               f"expected {expected} PG sessions, all encrypted, {candidate} candidate", seconds)


def probe(client, mode):
    sp.run([*PROBE, mode], env=lab_env() | client, timeout=20, check=True)


def send(process, line):
    process.stdin.write(line + "\n")
    process.stdin.flush()


@contextmanager
def held(client, *, pages=False):
    with running([*PROBE, "hold-pages" if pages else "hold"], client) as process:
        check(process.stdout.readline().strip() == "HELD", "client did not open")

        def read():
            send(process, "READ")
            check(process.stdout.readline().strip() == "READ", "existing session failed")

        yield read
        send(process, "QUIT")
        check(process.wait(timeout=8) == 0, "client hold did not finish")


class Gateway:
    def __init__(self, process, log, credentials, ca):
        self.process = process
        self.log = log

        def port(prefix):
            line = process.stdout.readline().strip()
            check(line.startswith(prefix), "gateway did not report " + prefix)
            return line.rsplit(":", 1)[1]

        self.client = credentials | dict(POSQL_PORT=port(f"PoSQL listening on {HOST}:"),
                                         SSL_CERT_FILE=str(ca))
        self.health = int(port(f"PoSQL health on {HOST}:"))

    def get(self, route, status=200):
        http = HTTPConnection(HOST, self.health, timeout=6)
        try:
            http.request("GET", route)
            response = http.getresponse()
            check(response.status == status, f"{route} expected {status}, got {response.status}")
            return response.read().decode()
        finally:
            http.close()

    def metric(self, name):
        for line in self.get("/metrics").splitlines():
            if line.startswith("posql_" + name + " "):
                return float(line.split()[1])
        raise RuntimeError(f"missing metric {name}")


@contextmanager
def gateway(folder, pg, tds, login, *, binary=BINARY):
    settings = pg | tds | login | dict(
        POSQL_MODE="staging", POSQL_PORT="0", POSQL_BIND=HOST,
        POSQL_HEALTH_PORT="0", POSQL_MAX_SESSIONS="2", POSQL_DRAIN_SECONDS="10")
    # Simulate mounted secrets. The client has its own login environment.
    env = lab_env() | settings
    keys = ("PGPASSWORD", "POSQL_PASSWORD", "POSQL_PFX_PASSWORD")
    for key in keys:
        file = folder / key
        file.touch(mode=0o600)
        file.write_text(env.pop(key) + "\n")
        env[key + "_FILE"] = str(file)
    log = folder / "server.log"
    with log.open("w") as stderr:
        server = sp.Popen([binary], text=True, stdout=sp.PIPE, stderr=stderr,
                          env=env)
        try:
            yield Gateway(server, log, login, folder / "ca.pem")
        finally:
            if server.poll() is None:
                server.kill()
            server.wait()
            server.stdout.close()
    content = log.read_text()
    for key in keys:
        check(settings[key] not in content, "secret in gateway log")
    check_gateway_log(content)


def check_gateway_log(content):
    # Both G5 and G6 can emit this fixed compiler diagnostic. Match the
    # entire line so any request text before or after it still fails.
    content = re.sub(r"^session=\d+ request=\d+ rejected=Unsupported SELECT feature$",
                     "", content, flags=re.MULTILINE)
    for marker in ("SELECT ", "Huế", "Đà Nẵng"):
        check(marker not in content, "SQL or customer data in gateway log")


def check_cancel(cid, service, profile, *, resume_log=None):
    # Start both clients on valid TLS. Then rotate only the PG endpoint
    # BEFORE the query, so a separate CancelRequest must validate it again.
    ok = profile == "good"
    mode = "cancel" if ok else "cancel-fail"
    offset = service.log.stat().st_size
    with held(service.client) as independent:
        with lock_probe(cid) as synchronize, running([*PROBE, mode], service.client) as client:
            steps = ["LOCK", "BLOCKED", "CANCELLED"]
            for line in client.stdout:
                if not line.startswith("READY_FOR_"):
                    print(line.strip(), flush=True)
                    continue
                step = steps.pop(0)
                check(line.strip() == "READY_FOR_" + step, "cancel synchronization")
                if step == "LOCK":
                    connections(cid, 2)
                    if not ok:
                        tls_profile(cid, profile)
                elif step == "CANCELLED" and not ok:
                    # If PG rejects CancelRequest the existing lock wait can
                    # survive until the server's 5s statement timeout.
                    connections(cid, 1, seconds=7)
                synchronize(step)
                send(client, "CONTINUE")
            check(client.wait(timeout=10) == 0 and not steps, "cancel client failed")
        if resume_log is not None:
            resume_log()
        expected = "pg_cancel_sent=" + str(ok).lower()
        eventually(lambda: expected + " cause=attention" in service.log.read_text()[offset:],
                   "unexpected PG cancellation outcome")
        independent()
    connections(cid, 0)
    if not ok:
        service.get("/ready", 503)
        service.get("/live")
        probe(service.client, "login-fail")
        connections(cid, 0)
        tls_profile(cid, "good")
        service.get("/ready")
    print(f"PASS PG-TLS-04 profile={profile} {expected}, no PG sessions left", flush=True)


def capacity(cid, services):
    # Repeat on a second instance while the first still owns its full budget.
    def fill(index):
        service = services[index]
        baseline = index * 2
        check(service.metric("max_sessions") == 2, "wrong session limit")
        rejected = service.metric("sessions_rejected_total")
        with held(service.client) as first:
            connections(cid, baseline + 1, candidate=index)
            with held(service.client) as second:
                service.get("/ready", 503)
                check(service.metric("sessions_active") == 2, "unexpected active sessions")
                probe(service.client, "capacity")
                check(service.metric("sessions_rejected_total") > rejected, "missing capacity metric")
                connections(cid, baseline + 2, candidate=index * 2)
                if index + 1 < len(services):
                    fill(index + 1)
                first()
                second()
            connections(cid, baseline + 1, candidate=index)
            service.get("/ready")
            probe(service.client, "read")
            first()
        connections(cid, baseline)

    fill(0)
    print("PASS CAP-04 two instances, held PG sessions 0/1/2/3/4/3/2/1/0, capacity reusable")


def drain(cid, service):
    with held(service.client) as read:
        service.process.terminate()
        eventually(lambda: service.metric("draining") == 1, "SIGTERM did not start draining")
        service.get("/live")
        service.get("/ready", 503)
        probe(service.client, "capacity")
        read()
        connections(cid, 1, candidate=1)
    check(service.process.wait(timeout=12) == 0, "unclean drain")
    connections(cid, 0)
    print("PASS OPS-04 draining, existing client served, new client refused")


def exercise(cid, old, new):
    old.get("/live")
    old.get("/ready")
    probe(old.client, "replay")
    started = old.metric("queries_started_total")
    check(started > 0 and old.metric("rows_total") >= 3, "missing replay counters")
    check(old.metric("queries_rejected_total") == old.metric("queries_failed_total") == 0,
          "unexpected replay errors")
    for key in ("query_duration_seconds", "time_to_first_row_seconds"):
        count = old.metric(key + "_count")
        check(0 < count <= started and old.metric(key + "_sum") > 0, "bad histogram " + key)
        check(old.metric(key + '_bucket{le="+Inf"}') == count, "bad total for " + key)
    print("PASS OPS-04 query and first-row duration histograms, query counters")
    probe(new.client | {"SSL_CERT_FILE": old.client["SSL_CERT_FILE"]}, "cert-fail")
    probe(new.client, "read")
    print("PASS TDS-04 new TDS CA required after rotation")
    capacity(cid, [old, new])
    for profile in ("good", "badca", "badname", "off"):
        check_cancel(cid, old, profile)
    check(old.metric("cancellations_total") == 4, "missing cancellation metrics")
    check(old.metric("cancel_send_failures_total") == 3, "missing cancellation alarms")

    admin(cid, "GRANT UPDATE(customer_name) ON public.customers TO posql_reader")
    old.get("/ready", 503)
    old.get("/live")
    probe(old.client, "denied")
    check(old.metric("queries_failed_total") == 1, "missing query failure metric")
    admin(cid, "REVOKE UPDATE(customer_name) ON public.customers FROM posql_reader")
    old.get("/ready")
    probe(old.client, "read")
    print("PASS MAP-04 unexpected column write grant blocks readiness and customer queries")

    # Classic inheritance permits duplicate parent IDs in the child. The
    # customers-v1 mapping must stay confined to the parent regardless.
    admin(cid, """
        CREATE TABLE public.unmapped_child () INHERITS (public.customers);
        INSERT INTO public.unmapped_child VALUES (1, 'child', NULL);
    """)
    old.get("/ready")
    probe(old.client, "replay")
    admin(cid, "DROP TABLE public.unmapped_child")
    print("PASS MAP-04 unmapped inheritance rows excluded")

    # Stop accepting PG logins just for the candidate. The original gateway
    # remains available throughout rollback. Both run the same test binary.
    new.get("/ready")
    probe(new.client, "read")
    admin(cid, "ALTER ROLE posql_candidate NOLOGIN")
    new.get("/ready", 503)
    start = time.monotonic()
    new.get("/live")
    probe(new.client, "login-fail")
    old.get("/ready")
    probe(old.client, "read")
    connections(cid, 0)
    print(f"PASS BACK-04 original restored, PG sessions 0, elapsed={time.monotonic()-start:.3f}s")
    admin(cid, "ALTER ROLE posql_candidate LOGIN")
    new.get("/ready")
    probe(new.client, "read")
    print("PASS OPS-04 PostgreSQL login failure and recovery")
    drain(cid, new)
    old.get("/ready")
    probe(old.client, "read")
    connections(cid, 0)


def stalled_tls(cid, pg, service):
    # Last fixture in this disposable database. The read policy pauses the
    # scan only after enough real rows have reached the bounded TLS writer.
    admin(cid, """
        INSERT INTO public.customers
        SELECT i, repeat('x', 50), i FROM generate_series(4, 900) i;
        ALTER TABLE public.customers ENABLE ROW LEVEL SECURITY;
        CREATE POLICY pause_scan ON public.customers FOR SELECT TO posql_reader
            USING (CASE WHEN customer_id = 850 THEN
                pg_advisory_xact_lock_shared(7404) IS NOT NULL ELSE true END);
    """)
    check_stall(cid, pg, service, pages=False)

    # The page variant needs an ordered scan that can send a prefix before
    # reaching the lock at 850. A Sort would wait for all the rows first.
    # Use the ordinary primary key on the larger cancellation fixture.
    admin(cid, """
        INSERT INTO public.customers
        SELECT i, repeat('x', 50), i FROM generate_series(901, 25000) i;
        ANALYZE public.customers;
    """)
    check_stall(cid, pg, service, pages=True)


def check_stall(cid, pg, service, *, pages, sales=False):
    timings = {}
    actions = ("attention", "disconnect")
    if sales:
        case, test = "CAN-07", "postgres_stalled_join"
        actions = tuple(f"{action} NOCOUNT={flag}" for flag in ("OFF", "ON") for action in actions)
    else:
        case = "CAN-06" if pages else "CAN-04"
        test = "postgres_stalled_page" if pages else "postgres_stalled_tls"
    command = ["cargo", "test", "--locked", "--manifest-path", ROOT / "Cargo.toml",
               "-p", "posql-server", "--bin", "posql-server",
               "--", "--ignored", "--exact", "--nocapture", "--test-threads=1",
               f"stream::tests::{test}"]

    def expect(process, step):
        deadline = time.monotonic() + 45
        data = b""
        while select.select([process.stdout], [], [], max(0, deadline - time.monotonic()))[0]:
            chunk = os.read(process.stdout.fileno(), 4096)
            if not chunk:
                break
            data += chunk
            if (case + " " + step + "\n").encode() in data:
                return
        raise RuntimeError(f"{case} missing synchronization step {step}")

    with monitor(cid) as observer, held(service.client, pages=pages) as read:
        check(observer("SELECT 1 FROM pg_advisory_lock(7404);") == "1", "cannot hold lock")
        with running(command, pg) as process:
            for action in actions:
                expect(process, "BLOCKED")
                eventually(lambda: observer("""
                    SELECT count(*) FROM pg_stat_activity a JOIN pg_stat_ssl s USING (pid)
                    WHERE a.application_name='posql-stall' AND s.ssl AND a.state='active'
                      AND a.wait_event_type='Lock' AND pg_backend_pid()=ANY(pg_blocking_pids(a.pid));
                """) == "1", "expected a real PostgreSQL lock wait", seconds=2)
                if sales:
                    check(observer("""
                        SELECT count(DISTINCT l.relation) FROM pg_locks l
                        JOIN pg_stat_activity a USING (pid)
                        WHERE a.application_name='posql-stall' AND l.granted
                          AND l.mode='AccessShareLock'
                          AND l.relation IN ('public.customers'::regclass, 'public.orders'::regclass);
                    """) == "2", "missing Customers or Orders lock during blocked write")
                read()
                start = time.monotonic()
                send(process, "INTERRUPT")
                expect(process, "CLOSED")
                connections(cid, 1, seconds=2)
                elapsed = time.monotonic() - start
                timings[action] = 1000 * elapsed
                check(elapsed < 3, f"{case} cancellation slower than allowed in lab")
                read()
                print(f"PASS {case} {action} pending TLS write, PG lock wait, "
                      f"independent reader, cleanup={elapsed:.3f}s", flush=True)
                send(process, "NEXT")
            check(process.wait(timeout=10) == 0, f"{case} Rust test failed")
    connections(cid, 0)
    return timings


def main():
    sp.run(["cargo", "build", "--locked", "--bin", "posql-server"], cwd=ROOT, check=True)
    sp.run(["dotnet", "restore", "--locked-mode", CLIENT], check=True)
    sp.run(["dotnet", "build", "--no-restore", CLIENT], check=True)
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        root = Path(tmp)
        source, first, second = root / "pg", root / "original", root / "candidate"
        identity(source)
        original_cert, candidate_cert = identity(first), identity(second)
        install_pg_certs(cid, source, second)
        tls_profile(cid, "good")
        pg.update(PGHOST=HOST, POSQL_PG_CA=str(source / "ca.pem"))
        password = secrets.token_hex(24)
        admin(cid, f"""
            CREATE ROLE posql_candidate LOGIN PASSWORD '{password}';
            GRANT USAGE ON SCHEMA public TO posql_candidate;
            GRANT SELECT ON public.customers TO posql_candidate;
        """)
        candidate = pg | dict(PGUSER="posql_candidate", PGPASSWORD=password)
        login = dict(POSQL_USER="lab", POSQL_PASSWORD=secrets.token_hex(24))
        with gateway(first, pg, original_cert, login) as old, gateway(
                second, candidate, candidate_cert, login) as new:
            exercise(cid, old, new)
            stalled_tls(cid, pg, old)
    print("PASS G4 isolated TLS, file secrets, log hygiene and operations checks")


if __name__ == "__main__":
    main()
