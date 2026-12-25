#!/usr/bin/env python3
"""End-to-end PoSQL test. Only a disposable, loopback-only PG container is used."""

from contextlib import contextmanager
from pathlib import Path
from http.client import HTTPConnection
import os
import secrets
import subprocess as sp
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
CLIENT = ROOT / "tests/clients/dotnet"
IMAGE = "postgres:17-bookworm"


DOCKER = ["docker", "--host=unix:///var/run/docker.sock"]


def lab_env():
    # Test children must not inherit a staging endpoint, CA or secret-file policy.
    return {k: v for k, v in os.environ.items()
            if not k.startswith("POSQL_") and k not in {
                "PGUSER", "PGDATABASE", "PGHOST", "PGPORT", "PGPASSWORD", "PGPASSWORD_FILE"
            }}


def docker_env():
    settings = os.environ.copy()
    for key in ("HOST", "CONTEXT", "TLS", "TLS_VERIFY", "CERT_PATH"):
        settings.pop("DOCKER_" + key, None)
    return settings


def docker(*args, sql=None, **env):
    return sp.check_output(
        [*DOCKER, *args], input=sql, text=True, env=docker_env() | env,
    ).strip()


def admin(cid, sql):
    return docker("exec", "-i", cid, "psql", "-XAtq", "-U", "postgres",
                  "-v", "ON_ERROR_STOP=1", sql=sql)


@contextmanager
def postgres(*, publish_tds=False, parallel_lab=False):
    ports = ["-p", "127.0.0.1::1433"] if publish_tds else []
    # Ten parallel joins on M need more than Docker's default 64 MiB /dev/shm.
    shared_memory = ["--shm-size=512m"] if parallel_lab else []
    # Optional isolated load runner. Apply the same CPU set to the PG
    # processes as the launcher, gateway and client. No host-wide changes.
    pg_command = []
    if os.environ.get("POSQL_LAB_PIN_PG") == "1":
        cpus = ",".join(map(str, sorted(os.sched_getaffinity(0))))
        pg_command = ["taskset", "-c", cpus, "docker-entrypoint.sh", "postgres"]
    cid = docker("run", "-d", "--pull=never", *shared_memory, "-p", "127.0.0.1::5432", *ports,
                 "-e", "POSTGRES_PASSWORD", IMAGE, *pg_command, POSTGRES_PASSWORD=secrets.token_hex(24))
    try:
        port = docker("port", cid, "5432/tcp").rsplit(":", 1)[1]
        for _ in range(60):
            if "accepting connections" in docker(
                "exec", cid, "sh", "-c", "pg_isready -h 127.0.0.1 -U postgres || true"
            ):
                break
            time.sleep(1)
        else:
            raise RuntimeError("PostgreSQL failed to start")
        password = secrets.token_hex(24)
        admin(cid, f"""
            CREATE ROLE posql_reader LOGIN PASSWORD '{password}';
            CREATE TABLE public.customers (
                customer_id integer PRIMARY KEY,
                customer_name varchar(50),
                sort_key integer
            );
            INSERT INTO public.customers VALUES
              (1, NULL, NULL), (2, 'Huế', 2), (3, 'Đà Nẵng', 1);
            GRANT USAGE ON SCHEMA public TO posql_reader;
            GRANT SELECT ON public.customers TO posql_reader;
        """)
        access = admin(cid, """
            SELECT has_table_privilege('posql_reader', 'public.customers', 'SELECT')
               AND NOT has_table_privilege('posql_reader','public.customers','INSERT,UPDATE,DELETE')
        """)
        if access != "t":
            raise RuntimeError("Expected SELECT without write grants")
        print("PG", admin(cid, "SHOW server_version"))
        yield cid, dict(PGPORT=port, PGDATABASE="postgres", PGUSER="posql_reader", PGPASSWORD=password)
    finally:
        docker("rm", "-fv", cid)


def certs(folder):
    def openssl(*args, password=None):
        sp.run(["openssl", *args], cwd=folder, input=password, text=True,
               check=True, stderr=sp.PIPE)

    openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
            "-keyout", "ca.key", "-out", "ca.pem", "-subj", "/CN=PoSQL Test CA",
            "-addext", "basicConstraints=critical,CA:TRUE")
    openssl("req", "-newkey", "rsa:2048", "-nodes", "-keyout", "server.key",
            "-out", "server.csr", "-subj", "/CN=localhost")
    (folder / "extensions").write_text(
        "subjectAltName=DNS:localhost,IP:127.0.0.1\nextendedKeyUsage=serverAuth\n")
    openssl("x509", "-req", "-days", "1", "-in", "server.csr", "-CA", "ca.pem",
            "-CAkey", "ca.key", "-CAcreateserial", "-out", "server.pem",
            "-extfile", "extensions")
    password = secrets.token_hex(24)
    openssl("pkcs12", "-export", "-out", "server.pfx", "-inkey", "server.key",
            "-in", "server.pem", "-passout", "stdin", password=password + "\n")
    return dict(POSQL_PFX=str(folder / "server.pfx"), POSQL_PFX_PASSWORD=password)


@contextmanager
def running(cmd, env):
    process = sp.Popen(cmd, text=True, stdin=sp.PIPE, stdout=sp.PIPE,
                       env=lab_env() | env)
    try:
        yield process
    finally:
        if process.poll() is None:
            process.kill()
        process.wait()


@contextmanager
def monitor(cid):
    # Reuse one observer. Repeated docker exec can distort timing measurements.
    cmd = [*DOCKER, "exec", "-i", cid, "psql", "-XAtq", "-U", "postgres", "-v", "ON_ERROR_STOP=1"]
    with sp.Popen(cmd, text=True, stdin=sp.PIPE, stdout=sp.PIPE, env=docker_env()) as owner:
        def query(sql):
            owner.stdin.write(sql + "\n")
            owner.stdin.flush()
            line = owner.stdout.readline()
            if not line:
                raise RuntimeError("Lock monitor exited unexpectedly")
            return line.strip()

        try:
            yield query
        finally:
            owner.stdin.close()
            owner.wait(timeout=5)


@contextmanager
def lock_probe(cid):
    with monitor(cid) as query:
        def synchronize(step):
            if step == "LOCK":
                if query("BEGIN; LOCK public.customers IN ACCESS EXCLUSIVE MODE; SELECT 1;") != "1":
                    raise RuntimeError("Cannot acquire customers lock")
                return
            expected = "2|1" if step == "BLOCKED" else "1|0"
            until = time.monotonic() + 2
            while time.monotonic() < until:
                # PostgreSQL caches pg_stat_activity within a transaction.
                result = query("""
                    DO $$ BEGIN PERFORM pg_stat_clear_snapshot(); END $$;
                    SELECT count(*), count(*) FILTER
                      (WHERE wait_event_type='Lock' AND pg_backend_pid()=ANY(pg_blocking_pids(pid)))
                    FROM pg_stat_activity
                    WHERE usename='posql_reader' AND application_name='posql-poc';
                """)
                if result == expected:
                    break
                time.sleep(0.02)
            else:
                raise RuntimeError(f"{step}: expected sessions|blocked {expected}, got {result}")
            if step in ("CANCELLED", "TIMED_OUT") and query("ROLLBACK; SELECT 1;") != "1":
                raise RuntimeError("Cannot release customers lock")

        yield synchronize


def rollback(cid, binary, gateway_env, client_env, cmd):
    """Exercise a client configuration rollback using two isolated endpoints."""
    def probe(settings, expected):
        sp.run([*cmd, "probe", expected], env=lab_env() | settings,
               check=True, timeout=20)

    password = secrets.token_hex(24)
    admin(cid, f"""
        CREATE ROLE posql_candidate LOGIN PASSWORD '{password}';
        GRANT USAGE ON SCHEMA public TO posql_candidate;
        GRANT SELECT ON public.customers TO posql_candidate;
    """)
    probe(client_env, "read")
    candidate = gateway_env | dict(PGUSER="posql_candidate", PGPASSWORD=password)
    with running([binary], candidate) as server:
        ready = server.stdout.readline().strip()
        if not ready.startswith("PoSQL listening on 127.0.0.1:"):
            raise RuntimeError("Candidate gateway failed to start")
        switched = client_env | {"POSQL_PORT": ready.rsplit(":", 1)[1]}
        probe(switched, "read")
        # Simulate a failed rollout, affecting only the candidate's DB role.
        admin(cid, "REVOKE SELECT ON public.customers FROM posql_candidate")
        probe(switched, "denied")
    probe(client_env, "read")
    if admin(cid, "SELECT count(*) FROM pg_stat_activity WHERE usename='posql_candidate'") != "0":
        raise RuntimeError("Candidate connection left behind")
    print("PASS rollback: original -> candidate -> permission failure -> original")


def query_counters(port):
    connection = HTTPConnection("127.0.0.1", port, timeout=3)
    try:
        connection.request("GET", "/metrics")
        response = connection.getresponse()
        if response.status != 200:
            raise RuntimeError("Gateway metrics unavailable")
        samples = {}
        for line in response.read().decode().splitlines():
            key, _, value = line.partition(" ")
            if key in ("posql_queries_started_total", "posql_queries_rejected_total"):
                samples[key] = int(value)
        return samples["posql_queries_started_total"], samples["posql_queries_rejected_total"]
    finally:
        connection.close()


def smoke():
    sp.run(["cargo", "build", "--workspace", "--locked"], cwd=ROOT, check=True)
    sp.run(["dotnet", "restore", "--locked-mode", CLIENT], check=True)
    sp.run(["dotnet", "build", "--no-restore", CLIENT], check=True)
    binary = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug/posql-server"
    with tempfile.TemporaryDirectory() as tmp, postgres() as (cid, pg):
        folder = Path(tmp)
        login = dict(POSQL_USER="lab", POSQL_PASSWORD=secrets.token_hex(24))
        gateway_env = pg | login | certs(folder) | {
            "POSQL_PORT": "0", "POSQL_MODE": "lab", "PGHOST": "127.0.0.1",
            "POSQL_HEALTH_PORT": "0",
        }
        with running([binary], gateway_env) as server:
            ready = server.stdout.readline().strip()
            if not ready.startswith("PoSQL listening on 127.0.0.1:"):
                raise RuntimeError("Gateway failed to start")
            health = server.stdout.readline().strip()
            if not health.startswith("PoSQL health on 127.0.0.1:"):
                raise RuntimeError("Gateway metrics failed to start")
            health_port = int(health.rsplit(":", 1)[1])
            client_env = login | dict(POSQL_PORT=ready.rsplit(":", 1)[1],
                                      SSL_CERT_FILE=str(folder / "ca.pem"))
            cmd = ["dotnet", CLIENT / "bin/Debug/net10.0/PoSQL.Smoke.dll"]
            rollback(cid, binary, gateway_env, client_env, cmd)
            # Only exercise the explicitly selected synthetic replay on this private fixture.
            sp.run([*cmd, "replay", "customers-v1"], check=True, timeout=20,
                   env=lab_env() | client_env | {"POSQL_HOST": "127.0.0.1"})
            with lock_probe(cid) as probe, running(cmd, client_env) as client:
                steps = [
                    ("BEFORE_REJECT", None),
                    ("AFTER_REJECT", None),
                    ("UPDATE", "UPDATE public.customers SET customer_name='Hà Nội' WHERE customer_id=2"),
                    ("CHANGE_SCHEMA", "ALTER TABLE public.customers ALTER sort_key TYPE varchar(8)"),
                    ("RESTORE_SCHEMA", "ALTER TABLE public.customers ALTER sort_key TYPE int USING sort_key::int"),
                    ("DROP_KEY", "ALTER TABLE public.customers DROP CONSTRAINT customers_pkey"),
                    ("RESTORE_KEY", "ALTER TABLE public.customers ADD PRIMARY KEY (customer_id)"),
                    ("REVOKE", "REVOKE SELECT ON public.customers FROM posql_reader"),
                    ("GRANT", "GRANT SELECT ON public.customers TO posql_reader"),
                    ("REPLACE", """
                        BEGIN;
                        ALTER TABLE public.customers RENAME TO customers_saved;
                        CREATE TABLE public.customers (
                            customer_id integer PRIMARY KEY, customer_name varchar(50), sort_key text
                        );
                        GRANT SELECT ON public.customers TO posql_reader;
                        COMMIT;
                    """),
                    ("RESTORE_TABLE", """
                        BEGIN;
                        DROP TABLE public.customers;
                        ALTER TABLE public.customers_saved RENAME TO customers;
                        COMMIT;
                    """),
                    ("UTF16_LIMIT", "INSERT INTO public.customers VALUES (4, repeat('🌊', 25), 4)"),
                    ("UTF16_OVER", "UPDATE public.customers SET customer_name=repeat('🌊', 26) WHERE customer_id=4"),
                    ("UTF16_CLEAN", "DELETE FROM public.customers WHERE customer_id=4"),
                    ("LOCK", None),
                    ("BLOCKED", None),
                    ("CANCELLED", None),
                    ("LOCK", None),
                    ("BLOCKED", None),
                    ("TIMED_OUT", None),
                    ("LARGE", """
                        UPDATE public.customers SET customer_name='Huế' WHERE customer_id=2;
                        INSERT INTO public.customers (customer_id, customer_name, sort_key)
                        SELECT n, 'customer-' || n, n FROM generate_series(4, 1001) AS n;
                    """),
                    ("WIDE", """
                        UPDATE public.customers
                        SET customer_name=repeat('x', 44) || lpad(customer_id::text, 4, '0')
                        WHERE customer_id > 3;
                    """),
                    ("CLEAN", """
                        DELETE FROM public.customers WHERE customer_id > 3;
                        UPDATE public.customers SET customer_name='Hà Nội' WHERE customer_id=2;
                    """),
                    ("STOP", None),
                ]
                for line in client.stdout:
                    print(line.strip(), flush=True)
                    if not line.startswith("READY_FOR_"):
                        continue
                    step, command = steps.pop(0)
                    if line.strip() != "READY_FOR_" + step:
                        raise RuntimeError("unexpected fixture step")
                    if step == "UPDATE":
                        sessions = admin(cid, """
                            SELECT count(*) FROM pg_stat_activity
                            WHERE usename='posql_reader' AND application_name='posql-poc'
                        """)
                        if sessions != "1":
                            raise RuntimeError("Expected one live connection after rejected logins")
                    if step in ("WIDE", "CLEAN"):
                        probe(step)
                    if step == "BEFORE_REJECT":
                        started, rejected = query_counters(health_port)
                    elif step == "AFTER_REJECT":
                        if query_counters(health_port) != (started, rejected + 8):
                            raise RuntimeError("Unexpected executor or rejection count")
                        print("PASS SQL-04 eight rejected statements, zero additional PG executions")
                    elif step == "STOP":
                        docker("stop", "--time", "5", cid)
                    elif command:
                        admin(cid, command)
                    else:
                        probe(step)
                    client.stdin.write("CONTINUE\n")
                    client.stdin.flush()
                if client.wait(timeout=10) or steps:
                    raise RuntimeError("SqlClient failed")
    print("PASS PoSQL end-to-end")


if __name__ == "__main__":
    smoke()
