#!/usr/bin/env bash
# Run from the root of the planning checkout. Offline unless --lab is given.
set -euo pipefail
here=docs/g9.8
if [[ $# -gt 0 && $1 != --lab ]]; then
    echo 'usage: preflight.sh [--lab [--binary G97_BINARY]]' >&2
    exit 2
fi
dir=$(mktemp -d)
trap 'rm -rf -- "$dir"' EXIT
python3 -B "$here/lab.py" --build-client "$dir"
cargo build --offline --locked -p posql-compiler -p posql-bench -p posql-postgres --message-format=json > "$dir/build.jsonl"
posql98_library() {
    jq -er -s --arg n "$1" '
        [.[] | select(.reason=="compiler-artifact" and .target.name==$n)
        | .filenames[] | select(endswith(".rlib"))] | unique |
        if length == 1 then .[0] else error("missing or ambiguous rlib " + $n) end
    ' "$dir/build.jsonl"
}
args=()
for crate in posql_core posql_catalog posql_compiler sqlparser serde_json; do
    args+=(--extern "$crate=$(posql98_library "$crate")")
done
rustc -Dwarnings --edition=2024 "$here/preflight.rs" -o "$dir/preflight" \
    -L "dependency=$(dirname "$(posql98_library sqlparser)")" "${args[@]}"
"$dir/preflight" "$dir/actual.jsonl" > "$dir/compiler.jsonl"
diff -u "$here/compiler-v7.jsonl" "$dir/compiler.jsonl"
echo 'PASS EF commands and v7 compiler baseline (no TDS)'

if [[ $# -gt 0 ]]; then
    shift
    rustc --edition=2024 -Dwarnings "$here/origins.rs" -o "$dir/origins" \
        -L "dependency=$(dirname "$(posql98_library tokio)")" \
        --extern "tokio=$(posql98_library tokio)" \
        --extern "tokio_postgres=$(posql98_library tokio_postgres)"
    POSQL_LAB_PIN_PG=1 python3 -B "$here/lab.py" --client-dir "$dir" --origins "$dir/origins" "$@"
fi
