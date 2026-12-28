# G9.6 · Kiểm hồ sơ và chạy lại lab

[Phạm vi](../g9.6.md) · [Nghiệm thu](acceptance.md) · [Lịch](performance.md) · [Manifest](../evidence/g9/b33ee2c/g9.6/manifest.json) · [Kết quả đo](../evidence/g9/b33ee2c/g9.6/benchmarks.json)

## Kiểm ngoại tuyến

Từ gốc bản bàn giao chứa hồ sơ, dùng Python 3.11+ có bật assertion. Lệnh đầu tự kiểm chứng cứ bằng Python. Hai lệnh sau kiểm thêm lịch và mẫu bằng CLI Rust 1.95.0 khi đã có cache Cargo. Không cần Docker, SQL Server, gateway hay cơ sở dữ liệu đang chạy.

```bash
python3 -B docs/g9.6/verify.py
cargo build --locked --offline --release -p posql-bench
python3 -B docs/g9.6/verify.py --bench target/release/posql-bench
```

Đọc riêng dòng kết luận S6. Kiểm lại được 937 lượt trên 12 hồ sơ chỉ chứng minh tính nhất quán của dữ liệu. BENCH-96 cần đủ 55 ô S6 ổn định. **Hoãn PERF-08 và 207 đường. Không chạy `screen`. Staging mở 0/11.**

## Chuẩn bị lab mới

Dùng Bash, Git đủ lịch sử, jq, Linux có CPU 0–4, Docker cục bộ với BuildKit, PostgreSQL 17.12 tạm (`postgres:17-bookworm`), `rhysd/actionlint:1.7.9`, Python 3.12.14, .NET SDK 10.0.405, Node.js 24.22.3. Hai chặng TLS dùng chứng thư và mật khẩu tạm, cổng lab chỉ trên loopback. Kiểm dung lượng ổ Docker và Cargo. Giữ log thô ngoài repo. Chạy từng bước, dừng mọi build và tải khác khi đo.

Giữ bản bàn giao để đọc hồ sơ và script. Dựng ứng viên ở worktree sạch khác. Dùng **target trống riêng cho từng bản**. Cố định DLL client từ đầu tới cuối. Bản đã đo có metadata `596c0c8`, cùng nguồn ứng dụng với `b33ee2c`. Đường dẫn PDB và SHA Git của build mới có thể đổi hash DLL. Ghi nhận hash đó cho đợt mới, không tiếp tục đợt cũ. Nạp phụ thuộc theo lockfile trước khi dùng `--offline`.

```bash
set -euo pipefail
repo=$PWD
python3 -B docs/g9.6/restore_stages.py
guide=$repo/docs/g9.6
proof=$repo/docs/evidence/g9/b33ee2c/g9.6
w=$(mktemp -d)
orm=tests/clients/orm
mkdir "$w/apps" "$w/development" "$w/s5"
export POSQL_LAB_PIN_PG=1 PYTHONDONTWRITEBYTECODE=1 DOTNET_CLI_TELEMETRY_OPTOUT=1
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
unset POSQL_PROFILE POSQL_LAB_PAGING CARGO_TARGET_DIR
examples=(--example pg_load --example sales_load --example compiler_sql --example response_bench)
git worktree add --detach "$w/S6" b33ee2cbcd3522b16ab60392056aafdc135633d8
cd "$w/S6"
dotnet restore --locked-mode "$orm/efcore"
dotnet build -c Release --no-restore "$orm/efcore"
(cd "$orm/tedious" && npm ci --ignore-scripts --no-audit --no-fund)
cargo build --locked --offline --release -p posql-bench
cp target/release/posql-bench "$w/bench"
cmp docs/g9.6/bench.toml tests/performance/workloads/g96.toml
test -z "$(git status --porcelain)"
```

- Chạy [tiền kiểm](acceptance.md#tiền-kiểm-trên-nền-g95) với mã nền `0d711ea` và tệp tiền kiểm từ bản kế hoạch G9.6. Tại hai worktree bàn giao `d35a2e1` và `0d711ea`, lần lượt gọi `python3 -B docs/g9.4/verify.py --bench "$w/bench"` và `python3 -B docs/g9.5/verify.py --bench "$w/bench"` cho 14 và 17 hồ sơ cũ.
- Dựng Release v1–v5 tại `4271fb7`, `addb279`, `b439cd3`, `4183949`, `7aa2d04` bằng `cargo build --locked --release --bin posql-server "${examples[@]}"`. Sao chép `target/release/posql-server` thành `$w/v1` … `$w/v5`. Đối chiếu SHA-256 v5 với `reference_sha256` trong [bench.toml](bench.toml).
- Dựng sáu đối chứng G4–G8.1 theo [hướng dẫn 53 bước](../g9.2/runbook.md#nối-với-53-bước-chức-năng) bằng `cargo build --locked --release --bin posql-server`. **Riêng g8 tại `b5d0933` thêm `--example pg_load --example sales_load`**. So cả sáu hash với `controls` trong [checks.json](../evidence/g9/b33ee2c/regression/checks.json).
- Khi build image nguồn ngoại tuyến, nạp trước builder ghim trong [Dockerfile](../../Dockerfile). Trên cùng BuildKit, dùng một bước `RUN --network=none --mount=type=cache,target=/usr/local/cargo/registry` với thư mục nguồn gắn chỉ đọc để sao chép `index/` và `cache/` từ registry cục bộ vào cache đó. Lab đã kiểm SHA-256 của **133** gói `.crate` theo `Cargo.lock`. Chỉ đưa sparse index, `config.json` của index và các gói đã khóa vào ngữ cảnh tạm, giữ tệp xác thực ngoài ngữ cảnh.

## Dựng và kiểm chức năng S0–S6

Với từng `n` từ 0 đến 6, lấy SHA, cây Git và hash gateway trong [steps.json](../evidence/g9/b33ee2c/g9.6/steps.json). Dùng lại worktree S6 đã tạo. Đặt biến n trước mỗi mốc và chạy [lịch đo](#bench-96-từng-bước) của mốc đó trước khi chuyển tiếp. S5 và S6 cùng SHA nhưng có thư mục kết quả riêng. Lệnh [restore_stages.py](restore_stages.py) ở trên cần clone đầy đủ. Nó tái tạo sáu commit ghép tạm của S0–S4 từ [merges.json](../evidence/g9/b33ee2c/g9.6/development/merges.json) mà không tạo nhánh. Thiếu đối chứng đúng hash thì để mở phép so đó.

```bash
# Đặt n cho bước đang chạy, ví dụ n=0
rev=$(jq -er ".[$n].revision" "$proof/steps.json")
if ((n < 6)); then
  git -C "$repo" worktree add --detach "$w/S$n" "$rev"
  cd "$w/S$n"
  mkdir -p "$orm/efcore/bin"
  cp -a "$w/S6/$orm/efcore/bin/Release" "$orm/efcore/bin/"
  cp -a "$w/S6/$orm/tedious/node_modules" "$orm/tedious/"
else
  cd "$w/S6"
fi
test "$(git rev-parse HEAD^{tree})" = "$(jq -r ".[$n].tree" "$proof/steps.json")"
test -z "$(git status --porcelain)"
cargo build --offline --locked --release --bin posql-server "${examples[@]}"
gw=$w/s${n}gw
cp target/release/posql-server "$gw"
echo "$(jq -r ".[$n].gateway" "$proof/steps.json")  $gw" | sha256sum -c -
matrix=$w/development/matrix$n.json
if ((n == 6)); then matrix=$w/apps/matrix96.json; fi
python3 "$orm/g96.py" --stage "$n" --binary "$gw" --out "$matrix"
```

- S0 chạy thêm `g96.py --format5` lần lượt với `--binary "$w/v5"` và `--binary "$gw"`, ghi `development/base-v5.json` và `development/base-s0gw.json`. Xác nhận 420 + 16 cũ và 96 lần từ chối. S1 chạy `walk96.py --seek-only`. S4 chạy `g96.py --stage 4 --remap`. Mỗi lệnh thêm `--binary "$gw" --out FILE` với tệp mới.
- S5 và S6 chạy khối sau trong worktree tương ứng. S6 chạy thêm `g96.py --remap` và `g96.py --format5` với cùng Release, ghi `renamed96.json` và `legacy96.json`.

```bash
out=$w/s5
if ((n == 6)); then out=$w/apps; fi
for tool in map96 walk96 stream96; do
  python3 "$orm/$tool.py" --binary "$gw" --out "$out/$tool.json"
done
python3 "$orm/guards96.py" --binary "$gw" --stage "$n" --out "$out/guards96.json"
python3 "$orm/reload.py" --format6 --binary "$gw" --out "$out/reload96.json"
python3 "$orm/overlap92.py" --format6 --binary "$gw" --out "$out/overlap96.json"
python3 "$orm/back96.py" --old "$w/v5" --binary "$gw" --out "$out/back96.json"
python3 "$orm/pg96.py" --out "$out/pg96.json"
for pair in S:1000 M:10000 L:100000; do
  python3 "$orm/pg96.py" --plans --orders "${pair#*:}" --out "$out/plan-96-${pair%:*}.json"
done
python3 "$orm/verify_c96.py" "$out"
```

## Hồi quy trước S6

Từ `$w/S6`, làm theo [khối build G9.5](../g9.5/runbook.md#chuẩn-bị-lab) từ `cargo fmt` đến build `catalog-lab`, với `out=$w`. Giữ `$w/labgw` riêng để chạy `python3 "$orm/observe96.py" --binary "$w/labgw" --out "$w/apps/rpc96.json"`. Kiểm [13 fixture](../evidence/g9/b33ee2c/g9.6/features.json). Đặt các biến đường dẫn tuyệt đối của sáu đối chứng như trên.

```bash
controls=(--g5 "$g5" --g6 "$g6" --g7 "$g7")
python3 -u tests/g81_checks.py --out "$w/run" --logs "$w/logs" \
  --g4 "$g4" "${controls[@]}" --g8 "$g8" --old "$old" \
  --g7src "$g7src" --g7target "$g7target" --g8target "$g8target"
python3 tests/g81_verify.py seal "$w/run" "${controls[@]}" --screen-source "$PWD"
cmp "$gw" target/release/posql-server
for kind in source offline; do
  image=$(jq -er ".images.$kind" "$w/run/manifest.json")
  test "$(docker inspect "$image" --format '{{.Id}}')" = "$image"
  python3 "$orm/images.py" "$image" --out "$w/apps/image91-$kind.json"
  for v in 92 93 94 95 96; do
    python3 "$orm/g$v.py" --image "$image" --out "$w/apps/image$v-$kind.json"
  done
done
```

Dừng ở `seal`. Chỉ thêm `--resume` vào `g81_checks.py` khi đã lưu lỗi, cùng SHA và đối chứng. Chạy lại các khối client [G9.1–4](../g9.4/runbook.md#client-ứng-dụng-trong-lab) và [G9.5](../g9.5/runbook.md#client-ứng-dụng-trong-lab), đặt `out=$w/apps`, `g91_binary` … `g94_binary` trỏ tới `$w/v1` … `$w/v4`. Dùng `$w/labgw` cho RPC và `$w/s6gw` cho Release.

## BENCH-96 từng bước

Sau kiểm chức năng của mỗi mốc, trong worktree tương ứng, tạo danh sách binary một lần. Giữ cả các nhãn trùng hash. Chạy tuần tự `quick` ở mọi mốc, thêm `control` tại S0 và S6, `regression` tại S5 và S6, cuối cùng `full` tại S6.

```bash
python3 - "$w" "$n" <<'PY'
from pathlib import Path
import json, sys, tomllib
w, n = Path(sys.argv[1]), int(sys.argv[2])
spec = tomllib.loads(Path("docs/g9.6/bench.toml").read_text())
files = {"v5": dict(path=str(w/"v5"), revision=spec["reference_gateway"])}
for i in range(n+1):
    path = w/f"development/matrix{i}.json" if i < 6 else w/"apps/matrix96.json"
    files[f"S{i}"] = dict(path=str(w/f"s{i}gw"), revision=json.loads(path.read_text())["revision"])
files["B"] = files[f"S{n}"]
(w/f"bins{n}.json").write_text(json.dumps(files))
PY
# Đặt profile theo lịch, ví dụ profile=quick
dir=$w/$profile$n
"$w/bench" plan "g96:$profile" "$n" > "$dir-plan.json"
taskset -c 0-4 "$w/bench" run "g96:$profile" "$n" "$w/bins$n.json" "$dir"
"$w/bench" verify "$dir"
```

Theo dõi `progress.json`. Để lặp ca ngắt S5, khi `done=20`, `step.side=A` và `step.code=R35`, tạo `$w/regression5/pause` từ terminal khác. Đợi dừng ở 21/200, chuyển tệp `pause` ra ngoài thư mục, chạy lệnh sau rồi dùng `resume` thay `run` với nguyên đối số. Giữ cùng máy, boot ID, CPU, binary và dữ liệu. Gọi cả `test_pause.py` dưới cùng CPU affinity 0–4. Lượt dở đo lại từ đầu nhóm. Nếu đã có `checksums.json`, chỉ dùng `verify`.

```bash
python3 -B "$guide/test_pause.py" --runner "$w/bench" --dir "$w/regression5" \
  --bins "$w/bins5.json" --out "$w/rejected.json"
```

Sau toàn bộ lịch, chẩn đoán riêng từ S6 bằng `python3 -B "$guide/diagnose96.py" --binary "$w/s2gw" --stage 2 --scale L --format 6 --out "$w/apps/diag2.json"`. Lặp với S6, dùng `s6gw`, `--stage 6` và `diag6.json`. Giữ các thời gian này ngoài mẫu BENCH-96.
