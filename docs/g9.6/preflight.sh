#!/usr/bin/env bash
# Invoke from the repository root on the G9.6 planning branch.
set -euo pipefail
dir=$(mktemp -d)
trap 'rm -rf -- "$dir"' EXIT
cp tests/clients/orm/efcore/{PoSQL.Orm.csproj,packages.lock.json} "$dir/"
cp docs/g9.6/{linq.md,cases.json} "$dir/"
cp docs/g9.6/linq.cs "$dir/Program.cs"
(
    cd "$dir"
    mkdir empty-cache
    dotnet restore --locked-mode --source "$dir/empty-cache" -p:NuGetAudit=false
    dotnet build -c Release --no-restore
    dotnet run -c Release --no-build --no-restore > commands.jsonl
    echo '7d72c50027948e91e22ce3df0780ea2f13584798c5d18de274c6012596d6a110  commands.jsonl' | sha256sum -c -
)
echo '4f6171a27aab2fb27f0c376e289f7649434b4d410996f078c04bd5f76f28cf17  docs/g9.6/bench.toml' | sha256sum -c -
cargo build --locked --offline -p posql-compiler -p posql-bench --message-format=json > "$dir/build.jsonl"
posql_plan_rlib() {
  jq -r --arg n "$1" 'select(.reason=="compiler-artifact" and .target.name==$n) | .filenames[] | select(endswith(".rlib"))' "$dir/build.jsonl"
}
args=()
for crate in posql_catalog posql_compiler sqlparser serde_json toml; do
    args+=(--extern "$crate=$(posql_plan_rlib "$crate")")
done
rustc --edition=2024 -Dwarnings docs/g9.6/preflight.rs -o "$dir/preflight" \
    -L "dependency=$(dirname "$(posql_plan_rlib sqlparser)")" "${args[@]}"
"$dir/preflight" "$dir/commands.jsonl"
