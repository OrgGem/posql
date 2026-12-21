#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
docker_local() {
  env -u DOCKER_HOST -u DOCKER_CONTEXT -u DOCKER_TLS -u DOCKER_TLS_VERIFY -u DOCKER_CERT_PATH docker --host=unix:///var/run/docker.sock "$@"
}
pg=postgres:17-bookworm
ms=mcr.microsoft.com/mssql/server:2022-latest
docker_local info --format '{{.ServerVersion}}' >/dev/null
if [[ ${1:-} == pull ]]; then
  docker_local pull "$pg"
  docker_local pull "$ms"
  exit
fi
check_db() (
  set -euo pipefail
  engine=$1
  random=$(openssl rand -hex 24)
  if [[ $engine == pg ]]; then
    image=$pg
    export POSTGRES_PASSWORD="$random"
    opts=(-e POSTGRES_PASSWORD)
    # The entrypoint runs a socket-only server during initdb. Wait for the final TCP listener.
    client=(psql -h 127.0.0.1 -X -v ON_ERROR_STOP=1 -U postgres -d postgres)
  else
    if [[ ${ACCEPT_EULA:-} != Y ]]; then
      echo 'SQL Server requires acceptance of the Microsoft EULA (ACCEPT_EULA=Y).' >&2
      exit 2
    fi
    image=$ms
    export MSSQL_SA_PASSWORD="Aa9!$random"
    opts=(-e ACCEPT_EULA=Y -e MSSQL_PID=Developer -e MSSQL_SA_PASSWORD)
    client=(bash -ec 'export SQLCMDPASSWORD="$MSSQL_SA_PASSWORD"; exec /opt/mssql-tools18/bin/sqlcmd -S localhost -U sa -C -b -l 3 -t 20 -f 65001')
  fi
  cid=$(docker_local run --detach --network none "${opts[@]}" "$image")
  trap 'docker_local rm -fv "$cid" >/dev/null' EXIT
  trap 'exit 130' INT TERM
  query() { docker_local exec -i "$cid" "${client[@]}"; }
  for attempt in {1..90}; do
    if query <<< 'SELECT 1;' >/dev/null 2>&1; then
      query < "$engine.sql"
      echo "PASS $engine"
      exit 0
    fi
    [[ $(docker_local inspect -f '{{.State.Running}}' "$cid") == true ]] || break
    sleep 1
  done
  echo "Database startup failed ($engine)" >&2
  query <<< 'SELECT 1;' || true
  exit 1
)
case ${1:-all} in
  pg|ms) check_db "$1" ;;
  all)
    set +e
    check_db pg
    pg_status=$?
    check_db ms
    ms_status=$?
    exit $((pg_status || ms_status)) ;;
  *) echo 'Usage: check.sh [pg|ms|all|pull]' >&2; exit 2 ;;
esac
