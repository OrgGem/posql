#!/bin/sh
# Offline alternative for a trusted local Linux release build.
set -eu
cd "$(dirname "$0")/.."
image=${1:-posql:local}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 130' INT TERM
sh deploy/runtime-tree.sh "${CARGO_TARGET_DIR:-target}/release/posql-server" "$tmp/runtime"
# A named BuildKit context overrides the compilation stage, reusing the exact
# same final stage, user, labels and entrypoint as a source build.
docker --host=unix:///var/run/docker.sock buildx build --load --network=none \
    --pull=false --build-context builder="$tmp" -t "$image" .
