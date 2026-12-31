# G9.8 · Tái lập kiểm thử ứng dụng và PostgreSQL

[Giới hạn](../g9.8.md#giới-hạn-kế-hoạch-và-review) · [Hợp đồng kiểm](acceptance.md) · [Kết quả](results.md) · [Bàn giao](../status.md#bàn-giao-g98)

Chỉ dùng PostgreSQL 17.12 tạm trên loopback và dữ liệu tổng hợp. Bật TLS hai chặng. Không cần SQL Server, tài khoản thật hay staging. Giữ PERF-08, `screen` và 207 đường ở trạng thái hoãn.

## Kiểm hồ sơ ngoại tuyến

Từ gốc nhánh tích hợp có [hồ sơ S6](../evidence/g9/71f3c4b/g9.8/manifest.json), dùng Python 3.12, Bash và sha256sum. Lệnh đầu chấp nhận hồ sơ ghi đúng cả lần thất bại. Lệnh thứ hai yêu cầu cả 53 bước hồi quy đạt. Giữ Python ở chế độ có assertion. Trên hồ sơ này lệnh đầu trả 0, lệnh thứ hai trả 1 vì LOAD-01 mặc định vượt ngưỡng.

```bash
python3 -B docs/g9.8/verify.py --evidence-only
python3 -B docs/g9.8/verify.py
```

Bộ kiểm đối chiếu manifest, nguồn ứng viên, hash hiện vật, các bước phát triển và lần chạy độc lập S6. [Chín test kiểm đầu ra](../../tests/test_g98.py) kiểm sai kiểu, nhãn, số lần thực thi, liên kết, tracking và làm sai đồ thị dù hàng phẳng không đổi. Các trình kiểm của A và C kiểm gói, ca từ chối, nguồn ẩn, phiên và trạng thái cuối. Khi nguồn Rust thay đổi, dùng lại nhánh lưu kết quả để kiểm hồ sơ cũ.

## Chuẩn bị checkout sạch

Dùng Linux, Git, jq, OpenSSL, Docker, Rust 1.95.0 với rustfmt và Clippy, .NET SDK 10.0.405 và Node.js 24.22.3. Chuẩn bị [cache và đối chứng cũ](../g9.6/runbook.md#chuẩn-bị-lab-mới). Cần đủ dung lượng cho target Cargo và image. Đọc phần [giới hạn theo tầng](acceptance.md#giới-hạn-theo-tầng) trước khi thay đổi bất kỳ ngưỡng nào.

```bash
set -euo pipefail
repo=$PWD
revision=71f3c4b2e387d9e91f55560f520c0401fce39e33
w=$(mktemp -d)
out=$w/apps
orm=tests/clients/orm
examples=(--example pg_load --example sales_load --example compiler_sql --example response_bench)
mkdir "$out"
git worktree add --detach "$w/S6" "$revision"
cd "$w/S6"
test -z "$(git status --porcelain)"
export POSQL_LAB_PIN_PG=1 PYTHONDONTWRITEBYTECODE=1 DOTNET_CLI_TELEMETRY_OPTOUT=1
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
unset POSQL_PROFILE POSQL_LAB_PAGING POSQL_LAB_ORM
(cd docs/g9.8 && sha256sum -c inputs.sha256)
dotnet restore --locked-mode "$orm/efcore"
dotnet build -c Release --no-restore "$orm/efcore"
(cd "$orm/tedious" && npm ci --ignore-scripts --no-audit --no-fund)
```

Giữ các biến trên trong cùng shell. Có thể dùng lại cache NuGet khớp tệp khóa với `--source` trỏ tới kho ngoại tuyến. Dựng bản đối chứng G9.7 trên checkout riêng. Nếu đã có binary Release v7 đúng mã băm, đặt `G97_BINARY` bằng đường dẫn tuyệt đối đến bản được lưu riêng. Không dùng chung đích dựng hoặc tệp đích với v8.

## Dựng và chạy trên một SHA

```bash
if [[ -n "${G97_BINARY:-}" ]]; then
  v7=$G97_BINARY
else
  git -C "$repo" worktree add --detach "$w/G97" 226528c7160b77ceb41da6c3e57de531cf5cb4db
  (
    cd "$w/G97"
    export CARGO_TARGET_DIR="$PWD/target"
    cargo build --locked --offline --release --bin posql-server "${examples[@]}"
  )
  v7=$w/G97/target/release/posql-server
fi
test "$v7" != "$w/s6gw"
echo "f0eeddce5ad76d11e18d1ca7bd681eb51a72923f6c7a4f097e0c59a93d787665  $v7" | sha256sum -c -
bash docs/g9.8/preflight.sh --lab --binary "$v7"
cargo fmt --all --check
cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo test --locked --offline --workspace --all-targets --all-features
cargo test --locked --offline --workspace --doc --all-features
cargo build --locked --offline --bin posql-server --features posql-server/catalog-lab
cp target/debug/posql-server "$w/labgw"
cargo build --locked --offline --release --bin posql-server "${examples[@]}"
gw=$w/s6gw
cp target/release/posql-server "$gw"
cargo build --locked --offline --release -p posql-bench
bash docs/g9.7/dispatch.sh
python3 -B -m unittest discover -s tests -v
sha256sum "$gw" "$w/labgw" "$orm/efcore/bin/Release/net10.0/PoSQL.Orm.dll"
test "$(git rev-parse HEAD)" = "$revision"
test -z "$(git status --porcelain)"
```

Dùng Release mặc định cho tất cả ca ứng dụng. Bản có `catalog-lab` chỉ nhận dữ liệu quan sát tổng hợp trong các lệnh observe. Không dùng binary có tính năng này khi triển khai. Các test Rust đánh dấu `ignored` cần fixture riêng được gọi trong nhóm PG và 53 bước hồi quy.

```bash
python3 "$orm/g98.py" --binary "$gw" --out "$out/matrix98.json"
python3 "$orm/observe98.py" --binary "$w/labgw" --out "$out/rpc98.json"
python3 "$orm/observe98.py" --format7 --binary "$w/labgw" --out "$out/rpc98v7.json"
python3 "$orm/compose98.py" --binary "$gw" --out "$out/compose98.json"
python3 "$orm/pg98.py" --out "$out/pg98.json"
python3 "$orm/verify_c98.py" --sha "$revision" "$out/pg98.json"
python3 "$orm/life98.py" --binary "$gw" --out "$out/life98.json"
python3 "$orm/g98.py" --format7 --binary "$gw" --out "$out/format7.json"
python3 "$orm/g98.py" --format7 --binary "$v7" --out "$out/rollback98.json"
PYTHONPATH="$orm" python3 - "$out" "$revision" "$gw" "$v7" <<'PY'
import sys, verify_d98
from hashlib import sha256
from pathlib import Path
verify_d98.check(sys.argv[1], sys.argv[2], *(sha256(Path(p).read_bytes()).hexdigest() for p in sys.argv[3:]))
PY
cmp "$gw" target/release/posql-server
```

- `g98.py --focus --stage 4` kiểm riêng 96 ca mới và các câu T98. `--stage 5` thêm tracking và F05–F06. Bỏ `--focus` để kiểm đủ R01–R54, CTE và quy trình cũ. Dùng tên đầu ra mới cho mỗi lần. Nếu bước liên kết lỗi, giữ tệp `*.failed.json`. Cùng một quy trình dùng đúng một kết nối.
- Để quay lui, dừng nhận phiên v8, chờ hoặc hủy phiên có thời hạn, xác nhận hết phiên và khóa. Khởi động riêng với v7 và [catalog cũ](../../crates/posql-catalog/src/lab-v7.toml). Không reload chéo format. Kiểm hash và cả kết quả từ chối v7. Không có bước triển khai DDL.
- Khi điều tra sai khác, so SQL và bind từ `commands.jsonl` hoặc [SQL độc lập](../../tests/clients/orm/commands98.json), sau đó kiểm slot trong observer, nguồn cột trong PG và metadata TDS theo vị trí. Cuối cùng so đồ thị đã tạo. Tránh bỏ hàng hoặc sắp xếp lại kết quả phía client.

## Hồi quy REG-98

Chạy lại [đối chứng v6 và ứng dụng G9.7](../g9.7/runbook.md#đối-chứng-format-6) cùng các lệnh trong [nghiệm thu G9.7](../g9.7/runbook.md#nghiệm-thu-g97) trên ứng viên mới. Dùng `docs/g9.7/rejections.py --binary "$gw" --out "$out/rejections97.json"` với Python để kiểm REJ-97. Chạy [G9.1–G9.6 và các đối chứng](../g9.7/runbook.md#hồi-quy-reg-97) ở cùng checkout, giữ các output riêng. Kiểm 53 bước bằng [lịch có LOAD-01 ở cuối](../g9.7/regression.py) với đối số của [bộ hồi quy](../g9.2/runbook.md#nối-với-53-bước-chức-năng). Dùng thư mục riêng `$w/run` và lưu log ngoài đó. Giữ lịch sử và JSON từng lần trước `--resume`. Nếu default lỗi, dùng `--resume --ci-first` để vẫn đo ci. Chỉ niêm phong khi cả 53 bước qua. Không chạy lịch 207 đường.

Lấy hai ID từ kết quả TLS đã kiểm của từng image. Không gộp lượt image vào số ca chính.

```bash
for kind in source offline; do
  image=$(jq -er .image "$w/run/functional/$kind-sales.json")
  test "$(docker inspect "$image" --format '{{.Id}}')" = "$image"
  python3 "$orm/images.py" "$image" --out "$out/image91-$kind.json"
  for version in 92 93 94 95 96 97 98; do
    python3 "$orm/g$version.py" --image "$image" --out "$out/image$version-$kind.json"
  done
done
```
