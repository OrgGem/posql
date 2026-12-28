#!/usr/bin/env bash
# Run from the clean Rust checkout. The test may live on the docs branch.
set -euo pipefail
src=$(cd "$(dirname "$0")" && pwd)
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
cargo build --offline --locked -p posql-compiler --message-format=json > "$out/build.jsonl"
args=()
for crate in posql_core posql_catalog posql_compiler; do
    path=$(jq -er -s --arg name "$crate" '
      [.[] | select(.reason=="compiler-artifact" and .target.name==$name)
       | .filenames[] | select(endswith(".rlib"))] | unique |
      if length == 1 then .[0] else error("ambiguous dependency") end' "$out/build.jsonl")
    args+=(--extern "$crate=$path")
done
cmp "$src/../../crates/posql-catalog/src/lab-v7.toml" crates/posql-catalog/src/lab-v7.toml
rustc --edition=2024 -Dwarnings -L "dependency=$(dirname "$path")/deps" "${args[@]}" \
    "$src/dispatch.rs" -o "$out/dispatch"
"$out/dispatch"
