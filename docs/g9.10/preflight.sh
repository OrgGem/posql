#!/usr/bin/env bash
# Run from the root of the planning checkout. Offline unless --lab is given.
set -euo pipefail
here=docs/g9.10
if ! [[ $# == 0 || ($1 == --lab && ($# == 1 || ($# == 3 && $2 == --binary && -f $3))) ]]; then
    echo 'usage: preflight.sh [--lab [--binary G99_BINARY]]' >&2
    exit 2
fi
dir=$(mktemp -d)
trap 'rm -rf -- "$dir"' EXIT
python3 -B "$here/lab.py" --build-client "$dir"
cargo build --offline --locked -p posql-compiler -p posql-bench -p posql-postgres --message-format=json > "$dir/build.jsonl"
posql910_library() {
    jq -er -s --arg n "$1" '
        [.[] | select(.reason=="compiler-artifact" and .target.name==$n)
        | .filenames[] | select(endswith(".rlib"))] | unique |
        if length == 1 then .[0] else error("missing or ambiguous rlib " + $n) end
    ' "$dir/build.jsonl"
}
args=()
for crate in posql_core posql_catalog posql_compiler sqlparser serde_json; do
    args+=(--extern "$crate=$(posql910_library "$crate")")
done
rustc -Dwarnings --edition=2024 "$here/preflight.rs" -o "$dir/preflight" \
    -L "dependency=$(dirname "$(posql910_library sqlparser)")" "${args[@]}"
"$dir/preflight" "$dir/actual.jsonl" > "$dir/compiler.jsonl"
diff -u "$here/compiler-v9.jsonl" "$dir/compiler.jsonl"
echo 'PASS EF commands and v9 compiler baseline (no TDS)'

if [[ $# -gt 0 ]]; then
    shift
    rustc --edition=2024 -Dwarnings "$here/reference.rs" -o "$dir/reference" \
        -L "dependency=$(dirname "$(posql910_library tokio)")" \
        --extern "serde_json=$(posql910_library serde_json)" \
        --extern "tokio=$(posql910_library tokio)" \
        --extern "tokio_postgres=$(posql910_library tokio_postgres)"
    POSQL_LAB_PIN_PG=1 python3 -B "$here/lab.py" --client-dir "$dir" --reference "$dir/reference" "$@"
fi
