# G9.5 · Chạy lại và kiểm tra hồ sơ

[Giới hạn](../g9.5.md#giới-hạn-kế-hoạch-và-review) · [Nghiệm thu](acceptance.md) · [Lịch BENCH-95](performance.md) · [Hồ sơ](../evidence/g9/7aa2d04/g9.5/manifest.json)

## Kiểm ngoại tuyến

Từ gốc bản bàn giao có hồ sơ, dùng Rust 1.95, cache Cargo theo lockfile và Python 3.11+ có bật assertion. Giữ cả `docs/g9.4/verify.py` để kiểm 324 ca cũ. Bước này đọc dữ liệu đã lưu, không cần Docker, PostgreSQL hoặc các binary đối chứng.

```bash
export PYTHONDONTWRITEBYTECODE=1
cargo build --locked --offline --release -p posql-bench
python3 docs/g9.5/verify.py --bench "$PWD/target/release/posql-bench"
```

Xem [quyết định theo từng profile](../evidence/g9/7aa2d04/g9.5/benchmarks.json) sau khi kiểm. `verify` thành công xác nhận hồ sơ có thể tính lại. Các ô nhiễu hoặc thiếu mẫu vẫn để mở.

## Chuẩn bị lab

Dùng Bash trên Linux, Docker cục bộ, `postgres:17-bookworm` 17.12 tạm, TLS cả hai chặng với chứng thư và mật khẩu tạm, role đọc `posql_reader`, MARS tắt. Máy đo dùng .NET SDK 10.0.405, Node.js 24.22.3 và Python 3.12.14. Giới hạn cổng thử trên loopback. Kiểm dung lượng cho Cargo, lớp Docker và PG trước khi chạy. Chạy tuần tự với CPU 0–4 khả dụng. Giữ PERF-08, `screen` và 207 đường ở trạng thái hoãn. Staging mở 0/11. Không cần cài SQL Server.

Đặt các đường dẫn tuyệt đối tới binary Release `g91_binary`, `g92_binary`, `g93_binary` theo [G9.4](../g9.4/runbook.md#chuẩn-bị-chạy-lại) và `g94_binary` từ `4183949`. Dùng cùng shell cho các bước sau. Kiểm mã triển khai tại SHA đã khóa. Giữ riêng thư mục hồ sơ của bản bàn giao.

```bash
set -euo pipefail
out=$(mktemp -d)
evidence="$PWD/docs/evidence/g9/7aa2d04/g9.5"
git worktree add --detach "$out/candidate" 7aa2d043d799a3e57eb1d04296e0291c6c6b6cc7
cd "$out/candidate"
test -z "$(git status --porcelain)"
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export POSQL_LAB_PIN_PG=1 PYTHONDONTWRITEBYTECODE=1 DOTNET_CLI_TELEMETRY_OPTOUT=1
unset POSQL_PROFILE
orm=tests/clients/orm
dotnet restore --locked-mode "$orm/efcore"
dotnet build -c Release --no-restore "$orm/efcore"
(cd "$orm/tedious" && npm ci --no-audit --no-fund --ignore-scripts)
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-targets --all-features
cargo test --locked --workspace --doc --all-features
cargo build --locked --bin posql-server --features posql-server/catalog-lab
cp target/debug/posql-server "$out/labgw"
cargo build --locked --release --bin posql-server \
  --example pg_load --example sales_load --example compiler_sql --example response_bench
cp target/release/posql-server "$out/candidate-release"
cargo build --locked --release -p posql-bench
cp target/release/posql-bench "$out/bench"
sha256sum "$out/candidate-release" "$g94_binary" "$out/labgw" "$out/bench"
```

## Hồi quy và hai image

Chuẩn bị `g4` đến `g8`, `old`, `g7src` và `tools` theo [hướng dẫn 53 bước](../g9.2/runbook.md#nối-với-53-bước-chức-năng). Mỗi đối chứng có checkout và target riêng. Theo dõi `run/checks.json`. Nếu có lỗi môi trường, giữ nhật ký rồi thêm `--resume` vào lệnh đầu sau khi xác nhận cùng SHA và đối chứng. `--screen-source` chỉ ghi nhận công cụ khi khóa manifest. Dừng ở `seal`. Đối chiếu 12 ca Rust cần fixture riêng theo [features.json](../evidence/g9/7aa2d04/g9.5/features.json).

```bash
controls=(--g5 "$g5" --g6 "$g6" --g7 "$g7")
python3 -u tests/g81_checks.py --out "$out/run" --logs "$out/logs" \
  --g4 "$g4" "${controls[@]}" --g8 "$g8" --old "$old" \
  --g7src "$g7src" --g7target "$out/target-g7" --g8target "$out/target-g8"
python3 tests/g81_verify.py seal "$out/run" "${controls[@]}" --screen-source "${tools:-$PWD}"
cmp "$out/candidate-release" target/release/posql-server
for kind in source offline; do
  image=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["images"][sys.argv[2]])' "$out/run/manifest.json" "$kind")
  test "$(docker inspect "$image" --format '{{.Id}}')" = "$image"
  python3 "$orm/images.py" "$image" --out "$out/image91-$kind.json"
  for v in 92 93 94 95; do
    python3 "$orm/g$v.py" --image "$image" --out "$out/image$v-$kind.json"
  done
done
```

## Client ứng dụng trong lab

Chạy nguyên [hai khối client G9.1–G9.4](../g9.4/runbook.md#client-ứng-dụng-trong-lab) trong checkout ứng viên, rồi chạy phần G9.5 dưới đây. Gateway Rust dùng Release cho ma trận và phép đo. Binary `catalog-lab` chỉ dùng quan sát RPC.

```bash
gw="$out/candidate-release"
python3 "$orm/g94.py" --binary "$g94_binary" --out "$out/original94.json"
python3 "$orm/g95.py" --format4 --binary "$g94_binary" --out "$out/base95.json"
python3 "$orm/g95.py" --format4 --out "$out/legacy95.json"
for stage in 0 1 2 3 4 5; do
  python3 "$orm/g95.py" --stage "$stage" --out "$out/stage$stage.json"
done
python3 "$orm/g95.py" --out "$out/matrix95.json"
python3 "$orm/g95.py" --remap --out "$out/renamed95.json"
python3 "$orm/guards95.py" --out "$out/guards95.json"
python3 "$orm/pg95.py" --describe --out "$out/describe95.json"
python3 "$orm/pg95.py" --out "$out/pg95.json"
python3 "$orm/pg95.py" --plans --orders 10000 --out "$out/plans95.json"
python3 "$orm/observe95.py" --binary "$out/labgw" --out "$out/rpc95.json"
python3 "$orm/stream95.py" --binary "$gw" --out "$out/stream95.json"
python3 "$orm/reload.py" --format5 --out "$out/reload95.json"
python3 "$orm/overlap92.py" --format5 --out "$out/overlap95.json"
python3 "$orm/extend95.py" --binary "$gw" --out "$out/extend95.json"
python3 "$orm/back95.py" --binary "$gw" --old "$g94_binary" --out "$out/back95.json"
cmp "$gw" target/release/posql-server
test -z "$(git status --porcelain)"
```

- R01–R34 trên EF Core LINQ, Dapper và Tedious cho 102 tổ hợp, 420 lần đọc. Mỗi client có 140 ca, 288 hàng, 35 tập rỗng. Tách riêng 16 lần T1/T2 trên Dapper và Tedious. Kiểm lại sau đổi tên vật lý. Tedious là driver độc lập.
- Trên format 4, cả hai binary phải giữ 324 ca cũ và từ chối 112 yêu cầu mới bằng 50001. Kiểm dọn phiên, quyền, khóa và cache trước khi đo.
- Khi thêm bảng thứ bảy, khởi động lại cùng binary với TOML mới sau khi quản trị viên tạo bảng và cấp quyền. Khi quay lui, rút hết phiên, xác nhận hết khóa, dùng G9.4 cùng TOML format 4 trên cùng PG. Giữ bảng mới, kiểm `/ready` và 324 ca trên hai database.

## BENCH-95 từ S0 đến S6

Mỗi mốc dùng checkout sạch theo [steps.json](../evidence/g9/7aa2d04/g9.5/steps.json), build Release cùng bốn example như trên. Tại S0–S5 chạy `g95.py` với `--binary`, `--stage` và `--out` riêng. S0 đối chiếu thêm format 4 bằng `g94.py` và `g95.py --format4` trên cả hai bản. Từ S1 chạy thêm `guards95.py` cùng bước trước khi khóa binary. Các lượt `--stage` trên ứng viên cuối chỉ kiểm lại phần chức năng tương ứng. Lịch S0–S5 gồm `quick` và `regression` từng bước, thêm `control` tại S0. Trước S6 dùng `"$out/bench" verify DIR` cho từng hồ sơ cũ. So hash client và gateway với ma trận. Không build hoặc chạy tải khác trong lúc đo.

Đặt `baselines` trỏ đến thư mục chứa các binary gốc `s0gw`…`s4gw`. Khi thiếu hoặc sai hash, ghi `blocked` cho phép so liên quan. Dùng [lịch đã khóa](bench.toml) và giữ riêng nhãn S0–S4 ngay cả khi trùng hash.

```bash
cmp docs/g9.5/bench.toml tests/performance/workloads/g95.toml
python3 - "$out" "$evidence" "$baselines" "$g94_binary" <<'PY'
from pathlib import Path
import hashlib, json, sys, tomllib
out, evidence, base, old = map(Path, sys.argv[1:])
steps = json.loads((evidence/"steps.json").read_text())
spec = tomllib.loads(Path("tests/performance/workloads/g95.toml").read_text())
matrix = json.loads((out/"matrix95.json").read_text())["sha256"]
client = Path("tests/clients/orm/efcore/bin/Release/net10.0/PoSQL.Orm.dll")
if hashlib.sha256(client.read_bytes()).hexdigest() != matrix["client"] or matrix["gateway"] != steps["S6"]["binary"]:
    raise SystemExit("blocked matrix95")
files = {}
def add(name, path, rev, digest):
    if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
        raise SystemExit(f"blocked {name}")
    files[name] = dict(path=str(path.resolve()), revision=rev)
add("v4", old, spec["reference_gateway"], spec["reference_sha256"])
for i in (0, 1, 2, 3, 4, 6):
    key = f"S{i}"
    info = steps[key]
    path = out/"candidate-release" if i == 6 else base/f"s{i}gw"
    add("B" if i == 6 else key, path, info["revision"], info["binary"])
(out/"files6.json").write_text(json.dumps(files))
PY
for profile in quick control regression full; do
  dir="$out/$profile-6"
  "$out/bench" plan "g95:$profile" 6 > "$out/$profile-plan.json"
  taskset -c 0-4 "$out/bench" run "g95:$profile" 6 "$out/files6.json" "$dir"
  "$out/bench" verify "$dir"
done
```

S6 có 20 + 27 + 158 + 476 = **681 lượt**, tối thiểu 3 giờ 21 phút 45 giây trước chi phí dựng lab, khởi tạo và dọn. Theo dõi `progress.json`. Để tạm dừng, tạo tệp `pause` trong thư mục chạy, đợi tiến trình thoát, đổi tên tệp rồi dùng `resume` thay `run` với cùng đối số. Chỉ tiếp tục khi boot ID, CPU, hạn mức cgroup, SHA, công cụ, binary và fixture trùng khớp. Nhóm dở chạy lại từ đầu. Với thư mục đã có `checksums.json`, chỉ chạy `verify`.

**Sau khi máy khởi động lại**, giữ nguyên lượt `full` cũ ở thư mục riêng. Lượt bị ngắt ghi 360/476 trên `progress.json`, mới khóa 19 nhóm. Dùng lại đầu vào đã kiểm và chạy mới cả 476 lượt vào đường dẫn mới chưa tồn tại. Không ghép mẫu cũ vào kết quả mới.

```bash
taskset -c 0-4 "$out/bench" run g95:full 6 "$out/files6.json" "$out/full-6-new"
"$out/bench" verify "$out/full-6-new"
```

## Tách chẩn đoán ngoài lịch

Chạy từ thư mục gốc bản bàn giao chứa [trình quan sát](diagnose.py) và hồ sơ S6. Dùng cùng phiên bản Node, cài phụ thuộc Tedious từ lockfile như phần chuẩn bị. Dùng các đường dẫn tuyệt đối đã thiết lập ở trên. Lệnh kiểm hash S0, S4 và S6 trước khi bật `POSQL_PROFILE` riêng cho từng gateway thử. Tách kết quả khỏi các mẫu của `posql-bench`.

```bash
python3 -B docs/g9.5/diagnose.py --s0 "$baselines/s0gw" --s4 "$baselines/s4gw" \
  --s6 "$out/candidate-release" --out "$out/diagnose5.json"
```

[Đối chiếu kế hoạch](../evidence/g9/7aa2d04/g9.5/plans95.json) lấy từ `pg95.py --plans` với bind và SQL do compiler phát. Dùng cùng mã thao tác, quy mô và kiểu bind khi phân tích lại một ô. Ghi riêng client thăm dò và client trong ô cần điều tra.
