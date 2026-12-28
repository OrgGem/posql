#!/usr/bin/env bash
# Run from the root of the planning checkout. No gateway or database is started.
set -euo pipefail
here=docs/g9.7
(cd "$here" && sha256sum --check inputs.sha256)
dir=$(mktemp -d)
trap 'rm -rf -- "$dir"' EXIT
cp tests/clients/orm/efcore/{PoSQL.Orm.csproj,packages.lock.json} "$dir/"
cp "$here/cases.json" "$dir/"
cp "$here/linq.cs" "$dir/Program.cs"
(
    cd "$dir"
    mkdir offline
    dotnet restore --locked-mode --source "$dir/offline" -p:NuGetAudit=false
    dotnet build -c Release --no-restore
    dotnet bin/Release/net10.0/PoSQL.Orm.dll > actual.jsonl
)
cmp "$here/commands.jsonl" "$dir/actual.jsonl"
cargo build --offline --locked -p posql-compiler -p posql-bench --message-format=json > "$dir/build.jsonl"
posql97_library() {
    jq -er -s --arg n "$1" '
        [.[] | select(.reason=="compiler-artifact" and .target.name==$n)
        | .filenames[] | select(endswith(".rlib"))] | unique |
        if length == 1 then .[0] else error("missing or ambiguous rlib " + $n) end
    ' "$dir/build.jsonl"
}
args=()
for crate in posql_core posql_catalog posql_compiler sqlparser serde_json; do
    args+=(--extern "$crate=$(posql97_library "$crate")")
done
rustc -Dwarnings --edition=2024 "$here/preflight.rs" -o "$dir/preflight" \
    -L "dependency=$(dirname "$(posql97_library sqlparser)")" "${args[@]}"
"$dir/preflight" "$dir/actual.jsonl" > "$dir/compiler.jsonl"
diff -u "$here/compiler-v6.jsonl" "$dir/compiler.jsonl"
echo 'PASS EF commands and v6 compiler baseline (no TDS)'
