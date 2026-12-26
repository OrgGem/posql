# G9.3 · Chạy truy vấn đọc có kiểu trong lab

[Giới hạn](../g9.3.md#giới-hạn-kế-hoạch-và-review) · [Kết quả và điểm cần lưu ý](results.md) · [ADR 0009](../decisions/0009-g93.md) · [Dữ liệu chuẩn](cases.json)

Gateway là binary Rust `posql-server`. EF Core, Dapper và Tedious chạy ngoài tiến trình để kiểm ứng dụng. Các bước dưới đây dùng PostgreSQL tạm, dữ liệu tổng hợp, cổng loopback và chứng thư lab. Không tải SQL Server, chạy PERF-08 hoặc cấp lưu lượng staging.

## Trước khi bật format 3

1. Bắt đầu từ [lab-v3.toml](../../crates/posql-catalog/src/lab-v3.toml). Giữ `POSQL_SQL_PROFILE=catalog-v1`, chọn tệp bằng `POSQL_CATALOG_FILE`. Nếu không chọn, mặc định vẫn là `customers-v1`. Format 1 và 2 giữ hành vi cũ, không được đổi số format qua SIGHUP. Xem [cấu hình kết nối và TLS](../../deploy/README.md).
2. DBA chuẩn bị bảng vật lý trên PG 17.12 UTF-8. [Schema Products](../../tests/clients/orm/products.sql) và [Customers, Regions](../../tests/clients/orm/g91.py) mô tả fixture. Chỉ chạy DDL bằng tài khoản quản trị tách biệt trên lab trống. Gateway không chạy DDL, không được sở hữu bảng hoặc được cấp quyền ghi, kể cả gián tiếp. Duyệt tên, kiểu, cờ NULL, PK, quan hệ, collation và quyền SELECT trước khi khởi động.
3. Kiểm [mẫu CHECK được nhận](../../crates/posql-postgres/src/domains.rs) trên đúng phiên bản PG. Cột tinyint lưu bằng int2 cần giới hạn 0–255. BYTEA cần giới hạn số byte. Ngày và timestamp phải ở miền năm 1–9999. Giá, real và float phải loại NaN và vô cực. Chỉ chấp nhận CHECK đã validate tham chiếu đúng cột, khớp đầy đủ dạng biểu thức được duyệt. CHECK khác cách viết dù tương đương có thể bị từ chối.
4. NVARCHAR đếm đơn vị UTF-16. `varchar(80)` có thể chứa 80 emoji trong PostgreSQL, vượt 80 đơn vị TDS. CHECK mẫu chấp nhận tối đa 40 emoji ngoài BMP. `legacy_nvarchar = true` chỉ dành cho hai cột cũ Name và Code khi chuyển fixture lên format 3. Trình nạp chỉ cho phép cờ này với NVARCHAR(50), không tự biết cột nào có lịch sử. DBA phải kiểm tra danh sách. Không dùng cờ để bỏ kiểm miền trên cột mới.
5. `text_ops = "eq_cs_as_space"` phân biệt hoa thường, dấu và dạng mã hóa. So bằng bỏ U+0020 cuối hai vế, giá trị trả về vẫn giữ ký tự gốc. Chính sách `project` chỉ dùng để chiếu. Phải xác minh collation ứng dụng trước khi áp dụng.
6. Đối chiếu lịch sử TOML trong Git trước mọi lần khởi động. Danh sách tên đã rút có giới hạn 16.384 và chỉ sống trong tiến trình. Không tái sử dụng tên hoặc ID cũ cho dữ liệu khác. `rename_from` là chỉ dẫn đổi tên một lần, không nằm trong digest ngữ nghĩa. Giữ cặp binary và cấu hình format 2 đã kiểm để quay lui.

## Mẫu ứng dụng

Một câu SELECT trong mỗi SQLBatch hoặc một RPC `sp_executesql`. Dùng SQL Auth, TLS xác minh chứng thư và `MultipleActiveResultSets=false`. Truyền `@unit` kiểu smallint và `@n` kiểu int cho lệnh sau.

```sql
SELECT Id, CAST(Id AS bigint) AS Wide,
       COALESCE(Stock, @unit) AS Quantity,
       CASE WHEN Active = CAST(1 AS bit) THEN 1 ELSE 0 END AS State
FROM dbo.Products WHERE Id <= @n ORDER BY Id
```

Với `@unit = -1` và `@n = 1`, R12.02 trả một hàng `[1, 1, -1, 0]`. Wide là bigint. Quantity vẫn có cờ nullable vì metadata không được phụ thuộc giá trị bind từng lần. Cả Active NULL và false đều đi vào ELSE. Xem [tám biểu thức LINQ](linq.md) và [client thử](../../tests/clients/orm/efcore/ProductReads.cs).

- **Độ chính xác.** Dùng BigInt hoặc chuỗi cho int64 trong JavaScript. Không đưa hệ số decimal qua f64 trong gateway. Ba client cùng kiểm decimal(12,2). Tedious trả decimal qua Number, không thể suy ra độ chính xác 38 chữ số. Biên này được kiểm riêng bằng Rust, byte TDS và PG.
- **Thời gian.** PostgreSQL lưu `timestamp(s) without time zone`, không tự gắn offset cho giờ dân sự. Với Tedious 18.6.1 chạy UTC, dùng `useUTC: true` và ISO có Z. Với lượt kiểm UTC+7, đặt `TZ=Asia/Ho_Chi_Minh`, `useUTC: false`, tạo ngày giờ từ chuỗi ISO không Z và đọc theo thành phần giờ địa phương. Cách ghép UTC+7 với `useUTC: true` gặp `EPARAM` ở mốc cuối năm 9999 do Tedious kiểm năm địa phương trước khi phát RPC. Hai cấu hình đã kiểm không bao quát các múi giờ đổi giờ theo mùa.
- **Lỗi và giới hạn.** 50001 cho câu hoặc tham số không hỗ trợ trước executor. Với khung đồng bộ được, có thể gửi lệnh hợp lệ tiếp. 50002 khi thực thi lỗi, mất điều kiện schema, vượt 1.000 hàng hoặc 1 MiB dữ liệu ROW. Đọc tới kết thúc, bỏ toàn bộ kết quả dở nếu có lỗi, mở kết nối mới. Không suy thành công từ hàng đầu. Không tự thử lại bằng cách bỏ bộ lọc.
- **Kế hoạch PG.** Với format 3 một bảng có bind, PoSQL đặt `SET LOCAL plan_cache_mode = force_generic_plan` trong giao dịch đọc. Nhờ đó PG không thay hằng vào nhánh CASE không được chọn lúc lập kế hoạch. Kiểm riêng kế hoạch thực thi nếu độ chọn lọc thay đổi mạnh theo tham số. Chưa chấm hiệu năng của thay đổi này.

## Kiểm tra từ checkout sạch

Dùng Bash tại gốc repo với đầy đủ lịch sử Git, ví dụ clone nhánh tích hợp từ bundle. ZIP chỉ dùng đọc mã và kiểm hồ sơ ngoại tuyến. Cần Git, Rust 1.95.0, OpenSSL, Docker chạy được PostgreSQL 17.12, Python 3.11 trở lên, .NET SDK 10.0.405 và Node.js 24. Kiểm dung lượng trống của ổ Docker bằng `df -h` trước khi build. Driver VFS có thể sao chép cả cây cho từng lớp. Mức trống 5 GiB không đủ khi build đồng thời với fixture PG trong lab này. Cài phụ thuộc ứng dụng theo hai lockfile. Giữ Cargo target ngay trong checkout ứng viên vì bộ kiểm SQLBatch đọc binary từ target/release. Biến `guide` trỏ đến thư mục tài liệu hiện có vì công cụ đối chiếu được đóng gói sau khi khóa mã chạy.

```bash
set -euo pipefail
guide="$PWD/docs/g9.3"
out=$(mktemp -d)
git worktree add --detach "$out/candidate" b439cd317a5bc35feec65fae0b802e215885a976
cd "$out/candidate"
export PYTHONDONTWRITEBYTECODE=1 CARGO_TARGET_DIR="$PWD/target" POSQL_LAB_PIN_PG=1
orm=tests/clients/orm
dotnet restore --locked-mode "$orm/efcore"
dotnet build -c Release --no-restore "$orm/efcore"
(cd "$orm/tedious" && npm ci --ignore-scripts --no-audit --no-fund)
cargo build --locked --release --bin posql-server
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-targets --all-features
cargo build --locked --bin posql-server --features posql-server/catalog-lab
python3 "$guide/observe.py" --binary "$CARGO_TARGET_DIR/debug/posql-server" --out "$out/types.json"
```

`observe.py` kiểm từng ordinal, loại token và kích thước 192 tham số của 96 RPC trên binary lab. Digest của binary này tách khỏi Release. Không gửi SQL ứng dụng thật, mật khẩu hoặc dữ liệu TDS thô vào hồ sơ. Trong bài kiểm, `POSQL_MODE=staging` chỉ bật yêu cầu TLS hai chặng trên lab cách ly, không kết nối môi trường staging thật.

### Kiểm nghiệp vụ, biên và phiên

```bash
for step in 0 1 2 3 4 5; do
  python3 -u "$orm/g93.py" --step "$step" --out "$out/step$step.json"
done
python3 -u "$orm/g93.py" --out "$out/matrix.json"
python3 -u "$orm/g93.py" --remap --out "$out/alternate.json"
python3 -u "$orm/stream93.py" --out "$out/stream93.json"
python3 -u "$orm/pg93.py" --out "$out/pg93.json"
python3 -u "$orm/reload.py" --format3 --out "$out/reload93.json"
python3 -u "$orm/overlap92.py" --format3 --out "$out/overlap93.json"
python3 -u "$orm/run.py" --format3 --out "$out/comparison3.json"
```

S0–S5 khởi động lại cùng binary với TOML tăng dần từ hai bảng cũ đến đủ 13 cột Products. Mỗi lượt dựng PG riêng. Lệnh `--remap` đổi bảng vật lý thành `"Product.Items"` và cột SKU thành `"Mixed SKU"`. Lượt chính và lượt đổi tên kiểm lại cả khi rỗng, 13 NULL có kiểu, phép toán ngoài danh sách, hai múi giờ và phiên sau lỗi.

### Hồi quy, image và quay lui

Đặt đường dẫn tuyệt đối tới các binary đối chứng theo [phần chuẩn bị](../g9.2/runbook.md#chuẩn-bị-kiểm-thử), giữ nguyên biến `out` và checkout G9.3 ở trên. Chạy [53 bước và seal](../g9.2/runbook.md#nối-với-53-bước-chức-năng) trên cùng SHA. Dùng cây client đối chứng có cùng Git tree. Giữ cả lần trượt nếu chạy lại bằng `--resume`. Dừng sau `seal`. Không chạy `screen` hoặc 207 đường PERF-08. Để kiểm hồi quy ứng dụng, dùng binary Release G9.1 gốc tại `g91_binary` theo [mốc G9.2](../g9.2/runbook.md#bộ-ứng-dụng-và-postgresql). Chạy các lệnh dưới đây trên checkout G9.3, tránh ghi trùng tên báo cáo của mốc mới.

```bash
python3 -u "$orm/g92.py" --out "$out/matrix92.json"
python3 -u "$orm/pg92.py" --out "$out/pg92.json"
python3 -u "$orm/reload.py" --out "$out/reload92.json"
python3 -u "$orm/overlap92.py" --out "$out/overlap92.json"
python3 -u "$orm/run.py" --format2 --out "$out/comparison2.json"
python3 -u "$orm/g91.py" --out "$out/matrix91.json"
python3 -u "$orm/run.py" --catalog --out "$out/comparison1.json"
python3 -u "$orm/run.py" --out "$out/static.json"
python3 -u "$orm/g92.py" --baseline "$g91_binary" --out "$out/baseline91.json"
```

Đặt `g92_binary` trỏ tới bản Release đã lưu của G9.2. [SHA-256 đối chứng](../evidence/g9/addb279/g9.2/matrix.json) được kiểm trước khi chuyển phiên bản. Dùng ID image vừa ghi trong `run/manifest.json`, mỗi lượt chạy lại đủ ba format.

```bash
python3 -u "$orm/g93.py" --baseline "$g92_binary" --out "$out/baseline92.json"
python3 "$guide/cross.py" --baseline "$g92_binary" --out "$out/cross.json"
python3 "$guide/edges.py" --out "$out/edges.json"
python3 "$guide/back.py" --baseline "$g92_binary" --out "$out/back.json"
for kind in source offline; do
  image=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["images"][sys.argv[2]])' "$out/run/manifest.json" "$kind")
  python3 -u "$orm/images.py" "$image" --out "$out/image91-$kind.json"
  python3 -u "$orm/g92.py" --image "$image" --out "$out/image92-$kind.json"
  python3 -u "$orm/g93.py" --image "$image" --out "$out/image93-$kind.json"
done
```

Ba công cụ bổ sung chạy từ cùng checkout ứng viên. [cross.py](cross.py) dùng Tedious SQLBatch để so cú pháp trên Customers ở hai phiên bản, kiểm khởi động, logic ba trị và bảy giới hạn. [edges.py](edges.py) thêm các hàng riêng để kiểm biên số, ngày và kích thước qua RPC, tách lỗi được driver chặn. [back.py](back.py) giữ hai bộ dữ liệu trong hai database trên cùng PG, mỗi bộ giữ nguyên suốt chuỗi dừng và quay lui. Bộ 3 khách dành cho R01–R03, bộ 9 khách dành cho R04–R06. Các ca này không cộng vào 180.

Để quay lui, dừng nhận mới, rút phiên và xác nhận không còn giao dịch hoặc khóa cũ. Khởi động bằng binary G9.2 với `lab-v2.toml` đã duyệt. Kiểm `/ready` trả 200 và 84/84 ca. Giữ nguyên bảng Products. Không chuyển nóng giữa format. Với reload cùng phiên bản, dùng [quy trình nạp nguyên tử](../g9.2/runbook.md#nạp-lại-và-rút-phiên), gắn cả thư mục khi chạy container. Mặc định reload tắt. Khi bật, kiểm epoch, số lần từ chối và thời hạn rút phiên.

### Xác minh hồ sơ không cần Docker

Từ gốc bản bàn giao chứa [báo cáo](results.md), chạy `python3 docs/g9.3/verify.py` để đối chiếu mã băm, kết quả, các mốc và hai ID image. Để kiểm hồ sơ G9.2 cũ, chạy `python3 docs/g9.2/verify.py` ở checkout riêng `e20e141` vì tập tin khóa và runner đã thay đổi ở G9.3.
