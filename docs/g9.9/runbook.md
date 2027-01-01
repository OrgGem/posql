# G9.9 · Tái lập kiểm thử ORM và T-SQL

[Giới hạn](../g9.9.md#giới-hạn-kế-hoạch-và-review) · [Cách chấm](acceptance.md) · [Kết quả](results.md) · [Bàn giao](../status.md#bàn-giao-g99)

Dùng dữ liệu tổng hợp trên PostgreSQL 17.12 tạm và TLS hai chặng. Chạy các lệnh từ Bash trên Linux. Không cần SQL Server, staging hoặc mật khẩu thật. Không chạy PERF-08, `screen` hay 207 đường.

## Kiểm hồ sơ đã lưu

Ở gốc nhánh tích hợp có [manifest](../evidence/g9/4d7da84/g9.9/manifest.json), dùng Python 3.12 với assertion. Không cần Docker hoặc cài các driver. Dùng đúng phiên bản mã nguồn đã ghi trong manifest. Các lệnh dưới đây đọc lại hồ sơ, không tạo lần đo mới.

```bash
python3 -B docs/g9.9/verify.py --evidence-only
python3 -B docs/g9.9/verify.py
```

Lệnh đầu xác minh đúng các kết quả đã ghi, kể cả hai lần dừng của `quick`. Lệnh sau yêu cầu đủ 53/53 và trả mã khác 0 khi REG-99 còn mở. Cả hai kiểm SHA và đầu vào, các cặp lệnh trên ba client, kiểu, thứ tự, dữ liệu, liên kết, ACK hủy trên dây, vòng đời của PG và hai image. [Các test âm](../../tests/test_g99.py) còn thay ID, tham số, thứ tự, NULL, scale và kết quả ở bước trước để thử bộ kiểm.

## Dựng bản ghép sạch

Chuẩn bị [toolchain, cache và binary đối chứng](../g9.8/runbook.md#chuẩn-bị-checkout-sạch). Dùng Rust 1.95.0, .NET SDK 10.0.405, Node 24.22.3, Python 3.12, jq, OpenSSL, Docker và các tệp khóa của repo. Bản phát hành dùng feature mặc định. Chỉ dùng `catalog-lab` cho quan sát trong lab. Giữ hai binary riêng. Tạo `G98_BINARY` theo [cách dựng đối chứng](acceptance.md#tái-lập) và giữ `G97_BINARY` theo [runbook G9.8](../g9.8/runbook.md#dựng-và-chạy-trên-một-sha).

```bash
set -euo pipefail
repo=$PWD
revision=4d7da84d11bdc92ad60c90d0b28e104861a05a62
w=$(mktemp -d)
out=$w/apps
orm=tests/clients/orm
mkdir "$out"
git worktree add --detach "$w/S6" "$revision"
cd "$w/S6"
test -z "$(git status --porcelain)"
export POSQL_LAB_PIN_PG=1 PYTHONDONTWRITEBYTECODE=1 DOTNET_CLI_TELEMETRY_OPTOUT=1
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_JOBS=3 CARGO_INCREMENTAL=0
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
unset POSQL_PROFILE POSQL_LAB_PAGING POSQL_LAB_ORM
(cd docs/g9.9 && sha256sum -c inputs.sha256)
for path in "$orm/efcore" tests/clients/dotnet; do
  dotnet restore --locked-mode "$path"
  dotnet build -c Release --no-restore "$path"
done
(cd "$orm/tedious" && npm ci --ignore-scripts --no-audit --no-fund)
cargo fmt --all --check
cargo clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
cargo test --locked --offline --workspace --all-targets --all-features
cargo test --locked --offline --workspace --doc --all-features
cargo build --locked --offline --bin posql-server --features posql-server/catalog-lab
cp target/debug/posql-server "$w/labgw"
cargo build --locked --offline --release --bin posql-server --example pg_load \
  --example sales_load --example compiler_sql --example response_bench
gw=$w/s6gw
cp target/release/posql-server "$gw"
cargo build --locked --offline --release -p posql-bench
bash docs/g9.7/dispatch.sh
bash docs/g9.8/preflight.sh --lab --binary "$G97_BINARY"
bash docs/g9.9/preflight.sh --lab --binary "$G98_BINARY"
sha256sum "$gw" "$w/labgw" "$orm/efcore/bin/Release/net10.0/PoSQL.Orm.dll"
test -z "$(git status --porcelain)"
```

Với cache NuGet ngoại tuyến, truyền `--source` trỏ tới thư mục chứa các gói đã khóa. Không thay tệp khóa để vượt qua lỗi restore. Không dùng lại JSON của ứng viên khác. Khi đổi mã hoặc fixture, dùng thư mục đích mới và chạy lại từ đầu.

## Ma trận và vòng đời

```bash
python3 "$orm/g99.py" --binary "$gw" --out "$out/matrix99.json"
python3 "$orm/compose99.py" --binary "$gw" --out "$out/compose99.json"
python3 "$orm/observe99.py" --binary "$w/labgw" --out "$out/rpc99.json"
python3 "$orm/observe99.py" --binary "$w/labgw" --format8 --out "$out/rpc99v8.json"
python3 "$orm/life99.py" --binary "$gw" --lab "$w/labgw" --out "$out/life99.json"
python3 "$orm/pg99.py" --out "$out/pg99.json"
python3 "$orm/verify_c99.py" "$out/pg99.json" --sha "$revision" --mutations
python3 "$orm/g99.py" --format8 --binary "$gw" --out "$out/format8.json"
python3 "$orm/g99.py" --format8 --binary "$G98_BINARY" --out "$out/rollback99.json"
PYTHONPATH="$orm" python3 - "$out" "$revision" "$gw" <<'PY'
import sys, verify_d99
from hashlib import sha256
from pathlib import Path
delta = verify_d99.compare(Path(sys.argv[1]), sys.argv[2], sha256(Path(sys.argv[3]).read_bytes()).hexdigest())
print({mode: len(group["opened"]) for mode, group in delta.items()})
PY
cmp "$gw" target/release/posql-server
test -z "$(git status --porcelain)"
```

Dùng `--focus` khi phát triển để chỉ chạy ca mới. S6 phải bỏ tùy chọn này. Để tái lập S0–S5, dùng [SHA từng bước](../streams/d-integration.md#bàn-giao-g99) trong checkout sạch riêng, dựng lại gateway và client tại bước đó, truyền `--stage N` và thêm `--focus` tại S1–S5. S0 cần thêm hai lần đo format 8 có `--focus` bằng Release G9.8 gốc và binary S0.

## Hồi quy REG-99

1. Chạy [các lệnh G9.8](../g9.8/runbook.md#dựng-và-chạy-trên-một-sha) với `v7=$G97_BINARY` và cùng `gw`, `w`, `out`, `revision` như trên. Tiếp tục [các nhóm G9.1–7](../g9.8/runbook.md#hồi-quy-reg-98). Không cộng các lần chạy này vào APP-99.
2. Dùng [53 bước](../g9.7/regression.py) với [các đối số gốc](../g9.2/runbook.md#nối-với-53-bước-chức-năng), thư mục `--out "$w/run" --logs "$w/logs" --ci-first`. Lịch chạy hai cấu hình LOAD-01 cuối cùng. Để máy rỗi trước khi đo. Khi các runner chạy song song, dừng điều phối trước hai bước này và chỉ tiếp tục sau khi kết thúc mọi build và test khác. [Quy tắc chấm](acceptance.md#load-01) áp dụng cho từng lượt ở cả hai cấu hình.
3. Dùng image theo ID thật đã kiểm TLS. Nếu dựng sớm để chạy song song, so lại ID với hai profile tĩnh của đúng SHA. Mỗi image chạy cả chín format.

```bash
for kind in source offline; do
  image=$(jq -er .image "$w/run/functional/$kind-sales.json")
  test "$image" = "$(jq -er .image "$w/run/functional/$kind-customers.json")"
  test "$image" = "$(docker inspect "$image" --format '{{.Id}}')"
  python3 "$orm/images.py" "$image" --out "$out/image91-$kind.json"
  for version in 92 93 94 95 96 97 98 99; do
    python3 "$orm/g$version.py" --image "$image" --out "$out/image$version-$kind.json"
  done
done
```

Khi lỗi, giữ SHA, mã bước, mã thoát và hash log. Nếu cần tiếp tục sau lỗi hạ tầng, lưu cả hiện vật lần trước và dùng `--resume` trên cùng SHA với cùng đối chứng. Không chạy lại để chọn kết quả tốt. Chỉ niêm phong hồi quy khi cả 53 bước qua. Tách kết quả từng nhóm, giới hạn driver và trạng thái GitHub khỏi số lượt nghiệp vụ.


### Chẩn đoán nếu LOAD-01 vượt ngưỡng

Từ checkout S6 sạch với các biến đã đặt bên trên, dùng [bộ đo riêng](diagnose.py) từ nhánh bàn giao. Chỉ chạy một lượt với 10 client sau khi chấm. Tệp tạm chứa log nội bộ tự hủy. Chỉ ghi tổng hợp thời gian và hash, tách khỏi kết quả chấm điểm.

```bash
python3 "$repo/docs/g9.9/diagnose.py" --baseline "$G98_BINARY" --candidate "$gw" --out "$w/diagnosis99.json"
```

### Tiếp tục sau khi đối chứng G7 dừng

Đợt này, lần chạy riêng của `quick` dừng tại cùng ca như lần đầu. Giữ thư mục ban đầu ở `retries/quick-1`, thư mục lần sau ở `run/quick`. Không tiếp tục bằng `--resume` toàn lịch khi muốn giữ nguyên cả hai lần. D dùng `tests/g81_checks.py` cho các bước độc lập chưa có trong `checks.json` với cùng tham số đối chứng và `resume=True`.

1. Lấy tên và lệnh nguyên văn từ `dict(g81_checks.checks())`. Chạy theo thứ tự source-build, source-image, source-customers, source-sales, offline-build, offline-image, offline-customers và offline-sales.
2. Khi tất cả đã xong, chạy riêng `ci` rồi `default`. Không chạy thêm build hoặc lab bên ngoài trong lúc chấm. Ghi điều kiện máy trước, giữa và sau hai lượt.
3. Giữ nguyên cơ chế kiểm SHA và hash binary của `g81_checks.run`. Bộ điều phối chỉ cấp từng nhóm lệnh trên cho hàm này, kiểm tên chưa có trong lịch sử và dừng iterator bằng ngoại lệ riêng sau lệnh cuối, trước nhánh ghi `functional/coverage.json`. Lỗi từ chính lệnh thử vẫn được ghi và báo thất bại. Không dùng `seal` trên hồ sơ thiếu bước.
