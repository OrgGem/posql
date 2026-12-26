# G9.4 · Chạy lại và kiểm tra hồ sơ

[Giới hạn](../g9.4.md#giới-hạn-kế-hoạch-và-review) · [Kết quả](results.md) · [Catalog mẫu](../../crates/posql-catalog/src/lab-v4.toml) · [Cách đọc BENCH-94](../performance/README.md)

## Kiểm ngoại tuyến

Dùng bản bàn giao có thư mục [hồ sơ](../evidence/g9/4183949/g9.4/manifest.json). Chạy từ gốc repo bằng Python 3.11+ và Rust 1.95. Chỉ cần bộ phụ thuộc Cargo đã lưu để build offline. Không cần SQL Server, Docker hoặc binary G9.3 để đọc lại bằng chứng.

```bash
export PYTHONDONTWRITEBYTECODE=1
cargo build --locked --offline --release -p posql-bench
python3 docs/g9.4/verify.py --bench "$PWD/target/release/posql-bench"
```

Công cụ kiểm phiên bản, dữ liệu chuẩn, SHA-256 các tệp nguồn và báo cáo, ma trận, biên tham số, dọn phiên, 53 bước và hai ID image. Nó giải nén bản sao từng tập mẫu vào thư mục tạm, gọi Rust tính lại lịch, số mẫu, phân vị, chiều A/B và nhãn. Không cần rebuild một gateway có hash giống nhau để kiểm ngoại tuyến. Những đợt A/A nhiễu vẫn được công bố. Để kiểm hồ sơ cũ, dùng đúng checkout có mã và lockfile của mốc đó.

## Chuẩn bị chạy lại

Giữ 3 binary Release đối chứng ở `g91_binary`, `g92_binary` và `g93_binary` theo [G9.3](../g9.3/runbook.md). Kiểm lại G9.3 ở checkout `1ebeec6` bằng `python3 docs/g9.3/verify.py`. Đối chứng `b439cd3` phải băm ra `eb4b174dbfe62a6eb6209b1b30a80f6949da2ab940db13aac6cf282e2c9f3d34`. Dùng đường dẫn tuyệt đối, checkout sạch, Docker cục bộ, PostgreSQL 17.12, chứng thư và mật khẩu tạm do công cụ sinh. Mọi cổng thử đặt trên loopback. Chế độ TLS nghiêm ngặt trong lab không cấp quyền mở staging. Giữ trống ổ Docker cho các lớp VFS trước khi build. Tách CPU hoặc chạy tuần tự, đặc biệt với LOAD-01 và BENCH-94.

```bash
set -euo pipefail
out=$(mktemp -d)
git worktree add --detach "$out/candidate" 41839491882fa903442489f7edc61fd6038b3392
cd "$out/candidate"
export PYTHONDONTWRITEBYTECODE=1 POSQL_LAB_PIN_PG=1 CARGO_TARGET_DIR="$PWD/target"
orm=tests/clients/orm
dotnet restore --locked-mode "$orm/efcore"
dotnet build --no-restore -c Release "$orm/efcore"
(cd "$orm/tedious" && npm ci --no-audit --no-fund --ignore-scripts)
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-targets --all-features
cargo test --locked --workspace --doc --all-features
cargo build --locked --bin posql-server --features posql-server/catalog-lab
cp target/debug/posql-server "$out/labgw"
cargo build --locked --release --bin posql-server --bin posql-bench
cp target/release/posql-bench "$out/bench"
```

## Hồi quy và image

Chạy [53 bước chức năng và seal](../g9.2/runbook.md#nối-với-53-bước-chức-năng) với đối chứng và cây công cụ lịch sử, dùng `$out/run` cho kết quả và `$out/logs` cho nhật ký riêng. Bước `release` trong lịch build server cùng các example. Dùng chính binary này cho ứng dụng và lượt đo cuối. Kiểm hash trước và sau. Tránh build đè trong lúc chạy. Dừng ở `seal`. Không chạy `screen` hoặc 207 đường cũ. Chỉ tiếp tục bằng `--resume` sau khi kiểm lý do, xác nhận SHA, đối chứng và giữ hồ sơ lần trượt. Các ca Cargo bỏ qua cần đúng fixture đã ghi trong [features.json](../evidence/g9/4183949/g9.4/features.json).

```bash
cp target/release/posql-server "$out/candidate-release"
sha256sum "$out/candidate-release" "$out/labgw" "$out/bench"
for kind in source offline; do
  image=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["images"][sys.argv[2]])' "$out/run/manifest.json" "$kind")
  python3 "$orm/images.py" "$image" --out "$out/image91-$kind.json"
  for i in 92 93 94; do
    python3 "$orm/g$i.py" --image "$image" --out "$out/image$i-$kind.json"
  done
done
```

## Client ứng dụng trong lab

Các client là EF Core 10.0.6 qua LINQ, Dapper 2.1.66 cùng SqlClient 6.1.8 và Tedious 18.6.1. Đây là client thử với dữ liệu tổng hợp. Không dùng Dapper làm driver độc lập thứ hai. [.NET](../../tests/clients/orm/efcore/OrderReads.cs) và [Node.js](../../tests/clients/orm/tedious/g94.mjs) chỉ là mã client. Compiler, giao thức và adapter PostgreSQL đều bằng Rust.

```bash
python3 "$orm/g94.py" --format3 --base --binary "$g93_binary" --out "$out/base94.json"
python3 "$orm/g94.py" --format3 --out "$out/legacy94.json"
for stage in 0 1 2 3 4; do
  python3 "$orm/g94.py" --stage "$stage" --out "$out/prefix$stage.json"
done
python3 "$orm/g94.py" --out "$out/matrix.json"
python3 "$orm/g94.py" --remap --out "$out/renamed94.json"
python3 "$orm/guards94.py" --out "$out/guards.json"
python3 "$orm/pg94.py" --out "$out/pg94.json"
python3 "$orm/stream94.py" --out "$out/stream94.json"
python3 "$orm/reload.py" --format4 --out "$out/reload.json"
python3 "$orm/overlap92.py" --format4 --out "$out/overlap.json"
python3 "$orm/back94.py" --baseline "$g93_binary" --out "$out/back.json"
python3 "$orm/diagnose94.py" --out "$out/diagnostics.json"
python3 "$orm/observe94.py" --binary "$out/labgw" --out "$out/rpc94.json"
```

Kiểm lại các bộ G9.1–G9.3 bên dưới. Tránh trùng tên tệp. Giữ ma trận chính tách biệt với trường hợp cố ý trả lỗi và kiểm tham số. Khi có sự cố đối chiếu `queries_started_total`, `queries_rejected_total`, `queries_failed_total`, đối chứng SQL và metadata trước khi xem độ trễ.

```bash
python3 docs/g9.3/observe.py --binary "$out/labgw" --out "$out/rpc93.json"
python3 docs/g9.3/back.py --baseline "$g92_binary" --out "$out/back93.json"
python3 docs/g9.3/cross.py --baseline "$g92_binary" --out "$out/cross93.json"
python3 docs/g9.3/edges.py --out "$out/edges93.json"
python3 "$orm/g93.py" --baseline "$g92_binary" --out "$out/baseline92.json"
for step in 0 1 2 3 4 5; do
  python3 "$orm/g93.py" --step "$step" --out "$out/step$step.json"
done
python3 "$orm/g93.py" --out "$out/matrix93.json"
python3 "$orm/g93.py" --remap --out "$out/alternate.json"
python3 "$orm/stream93.py" --out "$out/stream93.json"
python3 "$orm/pg93.py" --out "$out/pg93.json"
python3 "$orm/reload.py" --format3 --out "$out/reload93.json"
python3 "$orm/overlap92.py" --format3 --out "$out/overlap93.json"
python3 "$orm/run.py" --format3 --out "$out/comparison3.json"
python3 "$orm/g92.py" --out "$out/matrix92.json"
python3 "$orm/pg92.py" --out "$out/pg92.json"
python3 "$orm/reload.py" --out "$out/reload92.json"
python3 "$orm/overlap92.py" --out "$out/overlap92.json"
python3 "$orm/run.py" --format2 --out "$out/comparison2.json"
python3 "$orm/g91.py" --out "$out/matrix91.json"
python3 "$orm/run.py" --catalog --out "$out/comparison1.json"
python3 "$orm/run.py" --out "$out/static.json"
python3 "$orm/g92.py" --baseline "$g91_binary" --out "$out/baseline91.json"
cmp "$out/candidate-release" target/release/posql-server
```

## Đo và quay lui

Dùng [hướng dẫn BENCH-94](../performance/README.md) với CLI giữ ở `$out/bench` và ứng viên `$out/candidate-release`. Lịch `full` có 394 lượt riêng, không thuộc PERF-08. Ghi cả các trường hợp chưa đủ mẫu và các lần ngắt. Khi quay lui, chặn phiên mới, đợi reader đang chạy hoàn tất, dừng tiến trình, cùng lúc trả về binary G9.3 và catalog format 3, kiểm `/ready` rồi phát lại 180 biến thể. Không hạ format bằng SIGHUP, không xóa ba bảng mới. [Bằng chứng BACK-94](../evidence/g9/4183949/g9.4/back.json).

## Phép đo bổ sung khi có cảnh báo

Hai script sau ở bản bàn giao được viết sau khi khóa ứng viên. Chúng chỉ gọi lại client và bộ đo của bản đã khóa. Đặt `guide` trỏ tới thư mục `docs/g9.4` của bản bàn giao, `series` trỏ tới thư mục chứa `full6` và `reg6` hoặc các thư mục hồ sơ tương ứng mới chạy. Chạy tại gốc checkout ứng viên với cùng CPU, binary, manifest, PostgreSQL và dữ liệu như lượt cần kiểm. Dùng `--bench` trỏ đúng file đã băm ở lần đo đó. Người chỉ kiểm bằng chứng không cần làm bước này.

```bash
for name in full6 reg6; do
  taskset -c 0-4 python3 "$guide/recheck.py" --source "$series/$name" \
    --bench "$out/bench" --files "$out/binaries.json" \
    --out "$out/recheck-$name.json.gz"
done
taskset -c 0-4 python3 "$guide/r17.py" --source "$series/full6" \
  --files "$out/binaries.json" --out "$out/r17.json"
```

[Chạy lại chọn lọc](recheck.py) giữ lịch gốc cho A/A và R17 ở nhóm 4 của full, ba nhóm hiệu chuẩn khác của full và hai nhóm hiệu chuẩn của regression. [Chẩn đoán R17](r17.py) bật profile riêng trên từng gateway, một phiên Dapper tuần tự, 20 lệnh mỗi bản, và EXPLAIN trên **SQL tham chiếu**. Không ghép sự kiện khác phiên khi thiếu mã tương quan. Phần đo riêng mang nhãn `partial`. Không thay kết quả ban đầu.
