# G9.2 · Chạy và kiểm tra catalog format 2 trong lab

[Giới hạn G9.2](../g9.2.md#giới-hạn-kế-hoạch-và-review) · [ADR 0008](../decisions/0008-g92.md) · [Điều kiện nghiệm thu](acceptance.md) · [Quay về G9.1](../g9/runbook.md)

Dịch vụ Rust `posql-server` nhận TDS 7.4 và đọc PostgreSQL qua hồ sơ `catalog-v1`. Chọn `format = 2` trong TOML để thử lọc tên, đếm và nối hai bảng. Mặc định dịch vụ vẫn dùng `customers-v1`. Các bước dưới đây dùng dữ liệu tổng hợp trên loopback. Hoãn PERF-08 và 207 đường, giữ staging mở 0/11. Không cần tải SQL Server.

## Khởi động trong lab có sẵn

Dùng PostgreSQL UTF-8 đã có schema và thông tin đăng nhập dành riêng cho lab. Thực hiện [cấu hình TLS và tệp bí mật](../../deploy/README.md) trước khi chạy. TOML chỉ chứa ánh xạ. Để tự động dựng PG, TLS và dữ liệu trên máy kiểm thử, chuyển thẳng đến [phần kiểm thử](#chuẩn-bị-kiểm-thử).

1. Đối chiếu [lab-v2.toml](../../crates/posql-catalog/src/lab-v2.toml) với schema. Tên logic của database là `Sales`, còn `PGDATABASE` chỉ database vật lý. Tệp thường UTF-8 tối đa 256 KiB, ID bảng và ID cột ổn định. Giữ [giới hạn tên, bảng, cột và kiểu của G9.1](../g9/runbook.md#khởi-động-với-postgresql-có-sẵn).
2. Dùng `PGUSER=posql_reader` theo mẫu. Role đăng nhập có CONNECT, USAGE và SELECT cấp bảng để khóa `ONLY`. Role không được sở hữu bảng, cấp lại SELECT, tạo đối tượng trong database/schema hoặc ghi lên bất kỳ cột nào, kể cả quyền kế thừa trên cột ẩn. Xem [kiểm tra quyền](../../crates/posql-postgres/src/catalog.rs). Chỉ dùng bảng thường lưu bền, không phân vùng và không áp dụng RLS. Cô lập quyền truy cập trực tiếp PG vì SELECT cấp bảng cho phép đọc cả cột ngoài TOML.
3. Kiểm FK đơn `public.customers(region_id) → public.regions(region_id)` đã được PostgreSQL xác thực. Cả hai cột là int4, khóa đích là PK đơn. Quan hệ `[[joins]]` dùng `from = [10, 103]`, `to = [20, 201]`, mỗi cặp gồm ID bảng và ID cột. FK thiếu hoặc còn `NOT VALID` sẽ làm kiểm tra thất bại. Gateway không tự tạo bảng hoặc FK.

Ví dụ dưới đây chạy binary tại gốc repo trong shell Bash đã cấp biến đăng nhập TDS và PG. Chế độ `lab` yêu cầu PG cục bộ tại 127.0.0.1, không đặt `POSQL_PG_CA`. Bộ thử tự động bên dưới dùng TLS cả hai chặng trên mạng lab riêng.

```bash
cargo build --release --locked --bin posql-server
catalog_dir=$(mktemp -d)
cp crates/posql-catalog/src/lab-v2.toml "$catalog_dir/catalog.toml"
export POSQL_MODE=lab POSQL_BIND=127.0.0.1 POSQL_PORT=1433 POSQL_HEALTH_PORT=8080
export PGHOST=127.0.0.1 PGUSER=posql_reader
export POSQL_SQL_PROFILE=catalog-v1 POSQL_CATALOG_FILE="$catalog_dir/catalog.toml"
export POSQL_CATALOG_RELOAD=1 POSQL_DRAIN_SECONDS=10
./target/release/posql-server &
gateway_pid=$!
```

Đợi thông báo mở cổng rồi kiểm `curl -fsS http://127.0.0.1:8080/ready`. Gateway chỉ mở cổng sau khi kiểm toàn bộ snapshot và COMMIT thành công. HTTP chỉ nghe loopback. Để dừng tiến trình mẫu, gửi `kill -TERM "$gateway_pid"` rồi `wait "$gateway_pid"`.

## Rủi ro tương thích khi duyệt cấu hình

**Cần xác nhận cách ứng dụng so sánh tên trước khi bật R04.** Tên logic của bảng và cột được phân giải không phân biệt hoa thường ASCII. Giá trị văn bản dùng quy tắc riêng. Giữ `text_ops = "project"` để chỉ cho phép chiếu cột, như `Regions.Code`. Muốn lọc, chọn rõ `text_ops = "eq_cs_as_space"` trên từng cột đã duyệt, như `Customers.Name`. Cả hai dùng `varchar(50)`, `nvarchar(50)` và `collation = "pg_catalog.default"`.

Khi bật so bằng, chính sách lab phân biệt **hoa thường và dấu (CS + AS)**. Hai vế đều bỏ U+0020 ở cuối rồi so theo `pg_catalog."C"`. Không chuẩn hóa Unicode, không bỏ tab, không sửa giá trị khi chiếu. Với [dữ liệu R04](cases.json), `Huế` và `Huế ` khớp Id 2, 4. `huế`, `Hue` và dạng tổ hợp `Hue\u0302\u0301` lần lượt khớp Id 5, 6 và 9. Ứng dụng dùng collation SQL Server không phân biệt hoa thường hoặc dấu có thể nhận tập hàng khác dù lệnh thành công.

Tắt MARS ở client. Gửi từng câu sau riêng qua `sp_executesql`. Client khai báo `@name` kiểu `nvarchar(50)`, `@region` và `@max` kiểu int cho đúng câu sử dụng.

```sql
SELECT c.Id FROM dbo.Customers AS c WHERE c.Name = @name ORDER BY c.Id
```

```sql
SELECT COUNT(*) FROM dbo.Customers AS c WHERE c.RegionId = @region
```

```sql
SELECT c.Id, r.Id AS RegionId, r.Code, r.Active
FROM dbo.Customers AS c
LEFT JOIN dbo.Regions AS r ON c.RegionId = r.Id
WHERE c.Id <= @max ORDER BY c.Id
```

- **R04.** Nhận `nvarchar(n)` từ 1 đến 4.000 đơn vị UTF-16. Bind có thể dài hơn 50, không bị cắt về độ dài cột. Dữ liệu chiếu vẫn phải vừa 50 đơn vị UTF-16. `Name = @name` với NULL không khớp hàng nào. Dùng `IS NULL` hoặc `IS NOT NULL` khi cần. Không hỗ trợ LIKE hoặc sắp xếp chuỗi.
- **R05.** Một `COUNT(*)` trên một bảng, có thể lọc. Metadata int nullable, tên rỗng khi thiếu bí danh. Thành công trả một hàng, kể cả giá trị 0. Không áp trần 1.000 lên số hàng đầu vào. Không hỗ trợ nhóm hay `COUNT(cột)`.
- **R06.** Một INNER hoặc LEFT JOIN với bí danh riêng, so bằng đúng cặp FK → PK đã duyệt. Lọc và sắp xếp theo cột int bên trái. Khi LEFT JOIN, mọi cột đầu ra bên phải có cờ nullable. Không phân trang trên JOIN.
- **Giới hạn.** Giữ R01–R03, 8.192 byte T-SQL, 256 token có nghĩa, độ sâu parser 16, tối đa 32 bind kể cả hằng, 32 cột, 1.000 hàng trả về. Lệnh ngoài phạm vi báo 50001. Sai quyền, schema hoặc lỗi thực thi báo 50002. Nếu đã nhận một phần kết quả rồi gặp lỗi, kể cả phát hiện hàng 1.001, bỏ toàn bộ kết quả dở và mở kết nối mới.

## Nạp lại và rút phiên

[Thiết lập](../../crates/posql-server/src/config.rs) mặc định tắt reload. Chỉ dùng `POSQL_CATALOG_RELOAD=1` trên Unix với `catalog-v1` format 2. Bỏ biến hoặc đặt `0` trước khi khởi động để vô hiệu hóa. Khi tắt, SIGHUP không đọc tệp hay kết thúc tiến trình. Không có lệnh quản trị qua TDS.

- Cho phép thêm bảng hoặc cột trong cùng role, hoặc đổi tên logic cùng ID và cùng đích vật lý. Ví dụ, đổi cột đã có `SortKey` sang `RankKey` bằng `name = "RankKey", rename_from = "SortKey"` trong bản ghi cột. Khi đổi tên bảng, dùng `rename_from = ["dbo", "Customers"]` nếu đây là tên cũ chính xác. Sau khi áp dụng có thể bỏ chỉ dẫn đổi tên.
- Không xóa, tái cấp tên hoặc ID, đổi database, role, quyền, kiểu, NULL, khóa, chính sách chuỗi hoặc quan hệ JOIN bằng reload. [Lịch sử](../../crates/posql-catalog/src/reload.rs) giữ tối đa 16.384 tên đã rút trong tiến trình. Hết chỗ thì từ chối đổi thêm tên. Khi khởi động lại, epoch về 1 và chỉ dấu đổi tên còn trong tệp được nạp. Đối chiếu các bản TOML đã duyệt trong Git để ngăn tái dùng tên và ID qua lần khởi động khác.
- Với container, gắn **cả thư mục** cấu hình chỉ đọc, ví dụ `--mount type=bind,src="$catalog_dir",dst=/run/catalog,readonly`, đặt `POSQL_CATALOG_FILE=/run/catalog/catalog.toml`. Cấp quyền đi qua thư mục và đọc tệp cho UID 65532. Gắn riêng một tệp có thể giữ inode cũ khi thay tệp. Giữ bí mật trong thư mục riêng.

Đối chiếu lần lượt các bản đã duyệt của cùng catalog trước mỗi lần khởi động lại. Tra cả tên từng bị xóa trong lịch sử. Ghi vào hồ sơ bàn giao các SHA, ID và thay đổi ánh xạ. Với hai mẫu trong repo, dùng các lệnh sau.

```bash
git log --reverse -p -- crates/posql-catalog/src/lab.toml crates/posql-catalog/src/lab-v2.toml
git diff 4271fb7:crates/posql-catalog/src/lab.toml HEAD:crates/posql-catalog/src/lab-v2.toml
```

Trên máy chủ, đặt `approved_toml` trỏ tới tệp đã duyệt. Ghi tệp tạm **trong cùng thư mục** rồi đổi tên nguyên tử. Ví dụ cho tiến trình mẫu ở trên, với thư mục chỉ chứa cấu hình công khai.

```bash
set -euo pipefail
tmp_catalog=$(mktemp "$catalog_dir/.catalog.XXXXXX")
cp "$approved_toml" "$tmp_catalog"
chmod 0644 "$tmp_catalog"
mv -f "$tmp_catalog" "$catalog_dir/catalog.toml"
kill -HUP "$gateway_pid"
```

Với container gửi `docker kill --signal=HUP "$container"` thay cho lệnh `kill`. [Bộ nạp](../../crates/posql-server/src/reload.rs) kiểm lần lượt, có thể gộp tín hiệu. Theo dõi `curl -fsS http://127.0.0.1:8080/metrics | grep '^posql_catalog_'` từ cùng không gian mạng. So với giá trị trước tín hiệu, đợi một trong các bộ đếm sau tăng rồi kiểm lại `/ready` và đọc bằng một phiên mới.

| Bộ đếm | Hành vi cần xác minh |
|---|---|
| `posql_catalog_reload_unchanged_total` | Digest chuẩn không đổi, kể cả khi hoán vị khai báo. Vẫn kiểm PG, giữ epoch và phiên |
| `posql_catalog_reload_published_total` | Sau COMMIT của kết nối kiểm PG, `posql_catalog_epoch` tăng một. Phiên mới dùng bản mới. Đóng phiên cũ nhàn rỗi, không nhận thêm yêu cầu trên phiên cũ |
| `posql_catalog_reload_rejected_total` | Không công bố. Kiểm tệp, quyền và schema. Khôi phục tệp hợp lệ trên đĩa để lần khởi động sau dùng đúng cấu hình |

`/live` chỉ báo tiến trình đang chạy. `/ready` có thể tạm trả 503 khi reload đang dùng lượt kiểm PG duy nhất. Nếu 503 kéo dài, kiểm quyền, FK, cấu trúc và giới hạn phiên trên **bản đang phục vụ**. Nạp lỗi vẫn giữ snapshot cũ, mỗi truy vấn tiếp tục được xác minh trên PG. Yêu cầu đã nhận có thể hoàn tất trên bản cũ đến hạn sớm hơn giữa hạn lệnh và `POSQL_DRAIN_SECONDS` (mặc định 10, cho phép 1–300 giây). Quá hạn phải hủy, rollback hoặc bỏ kết nối PG và đóng TDS. SIGTERM ưu tiên hơn công bố. Trường hợp thu hồi quyền khẩn cấp cần ngừng nhận và hủy phiên cũ ngay.

## Chuẩn bị kiểm thử

Dùng Bash trên Linux, checkout sạch của bản ghép `addb279c92a8ea52bfcce207aa32f29f0d520230` có lịch sử Git, Rust 1.95.0, OpenSSL, Python 3.10+, .NET SDK 10.0.405, Node.js 24.22.3, Docker cục bộ và BuildKit theo [hướng dẫn đóng gói](../../deploy/README.md). Chuẩn bị `rhysd/actionlint:1.7.9` và `postgres:17-bookworm` đúng [digest PG 17.12](../../tests/g7_pg.py). Dùng shell mới từ gốc repo, không mang thông tin đăng nhập của dịch vụ thật. Các helper đặt `POSQL_MODE=staging` nội bộ để xác minh TLS hai chặng trên PG tạm và dữ liệu tổng hợp. C#, Node.js và Python chỉ chạy ngoài dịch vụ.

```bash
set -euo pipefail
test -z "$(git status --porcelain)"
revision=$(git rev-parse HEAD)
export CARGO_TARGET_DIR="$PWD/target" PYTHONDONTWRITEBYTECODE=1
export DOTNET_CLI_TELEMETRY_OPTOUT=1
out=$(mktemp -d)
orm=tests/clients/orm
printf '%s\n' "$revision" "$out"
dotnet restore --locked-mode "$orm/efcore"
dotnet build -c Release --no-restore "$orm/efcore"
(cd "$orm/tedious" && npm ci --ignore-scripts --no-audit --no-fund)
```

Giữ `out` ngoài repo. Chạy lần lượt trên cùng SHA. Nếu tự tạo worktree cho bản đối chứng, giữ lại khi cần tái hiện hoặc dùng `git worktree remove` sau khi hoàn tất kiểm tra. Nếu chỉ kiểm nhanh phần G9.2, chạy `cargo build --release --locked --bin posql-server` rồi chuyển đến [bộ ứng dụng](#bộ-ứng-dụng-và-postgresql). Khi nghiệm thu đầy đủ, bước `release` trong khối hồi quy sẽ dựng binary. Không đổi binary giữa các lượt.

### Nối với 53 bước chức năng

Chuẩn bị các đối chứng theo [G8.1](../g8.1/runbook.md#chuẩn-bị). Các biến Bash `g4`, `g5`, `g6`, `g7`, `g8`, `old` lần lượt trỏ tới binary Release tuyệt đối của `753cbb1`, `316658d`, `22b6e86`, `f31d5a7`, `b5d0933`, `519a6cc`. Dùng worktree và Cargo target riêng cho từng bản. `g7src` trỏ tới checkout sạch của `f31d5a7`. Khi ghim CPU bằng `taskset`, đặt `export POSQL_LAB_PIN_PG=1` trong cùng shell.

```bash
controls=(--g5 "$g5" --g6 "$g6" --g7 "$g7")
python3 -u tests/g81_checks.py --out "$out/run" --logs "$out/logs" \
  --g4 "$g4" "${controls[@]}" --g8 "$g8" --old "$old" \
  --g7src "$g7src" --g7target "$out/target-g7" --g8target "$out/target-g8"
python3 tests/g81_verify.py seal "$out/run" "${controls[@]}" --screen-source "${tools:-$PWD}"
```

[`g81_checks.py`](../../tests/g81_checks.py) giữ nguyên 53 bước, gồm fmt, Clippy, Rust, Python, các bài Rust đánh dấu chạy riêng, bộ cũ và hai image. Theo dõi `run/checks.json`. Nếu lỗi môi trường, lưu đầu ra dở riêng, giữ lịch sử rồi thêm `--resume` cho cùng SHA và cùng đối chứng. [`seal`](../../tests/g81_verify.py) khóa `run/manifest.json`. Trong manifest này, `sha256.g8` là băm của binary ứng viên hiện tại. `--screen-source` dùng để ghi nhận client Release và công cụ, có thể dùng chính checkout sạch hoặc `tools` trỏ tới checkout đã dựng cùng cây client. **Dừng ở seal**. Không chạy `screen` hay lịch đo tải dài.

### Bộ ứng dụng và PostgreSQL

Dùng đúng binary [G9.1 ở commit `4271fb7804ac0e50d32ea26d9671b8bc7289c0a1`](../g9/results.md#bản-kiểm-thử) làm đối chứng BACK-92. Đặt `g91_binary` trỏ tới bản Release đã lưu. Nếu chưa có, có thể thử dựng riêng từ SHA này. Kiểm SHA-256 của **tệp thực thi** theo [bằng chứng G9.1](../evidence/g9/4271fb7/catalog-v1.json) trước khi chạy. Nếu băm khác, tìm lại đúng bản đã kiểm. Không thay giá trị `BASELINE` trong runner.

```bash
if [[ -z "${g91_binary:-}" ]]
then
  git worktree add --detach "$out/g91-src" 4271fb7804ac0e50d32ea26d9671b8bc7289c0a1
  (cd "$out/g91-src" && CARGO_TARGET_DIR="$out/g91-target" cargo build --release --locked --bin posql-server)
  g91_binary="$out/g91-target/release/posql-server"
fi
g91_sha256=134de1bd880e07b1c4694bc617598a68e4af400dcd8cee38a1a324e515e5b02b
printf '%s  %s\n' "$g91_sha256" "$g91_binary" | sha256sum --check -
python3 -u "$orm/g92.py" --baseline "$g91_binary" --out "$out/baseline91.json"
python3 -u "$orm/g92.py" --out "$out/matrix.json"
python3 -u "$orm/pg92.py" --out "$out/pg92.json"
python3 -u "$orm/reload.py" --out "$out/reload.json"
python3 -u "$orm/g91.py" --out "$out/catalog-v1.json"
python3 -u "$orm/run.py" --out "$out/legacy.json"
python3 -u "$orm/run.py" --catalog --out "$out/format1.json"
python3 -u "$orm/run.py" --format2 --out "$out/comparison.json"
```

| Bộ thử | Điều cần đối chiếu |
|---|---|
| [g92.py](../../tests/clients/orm/g92.py) | G9.1 phải từ chối khởi động với format 2, chạy lại 30 biến thể R01–R03 với format 1 và trả 50001 cho 54 biến thể mới. Trên ứng viên format 2, kiểm 6 nghiệp vụ × 3 client và 28 biến thể mỗi client. R01–R03 dùng 3 khách, chỉ thêm 6 khách sau khi cả ba client hoàn tất bộ cũ. So hàng, thứ tự, metadata, tham số LINQ và các ca từ chối riêng |
| [pg92.py](../../tests/clients/orm/pg92.py) | Điều phối [test Rust](../../crates/posql-postgres/src/catalog_lab.rs) với feature `catalog-lab`, gồm đếm 0, 1 và 1.001, kiểm ép kiểu và tràn mô phỏng, đổi OID hai phía, quyền, FK, collation và tái sử dụng statement. Không chạy test này đơn lẻ vì cần tín hiệu từ fixture |
| [reload.py](../../tests/clients/orm/reload.py) | Kiểm khi tắt và bật reload qua TLS, cấu hình lỗi, đổi tên, phiên đang đọc và đăng nhập, SIGHUP liên tiếp, quyền, ATTENTION, ngắt kết nối, biên 1.000/1.001 và SIGTERM trong lúc kiểm PG |
| [g91.py](../../tests/clients/orm/g91.py) | Kiểm tương thích format 1 trên chính binary mới. Đây là phép kiểm riêng với lượt dùng binary G9.1 |
| [run.py](../../tests/clients/orm/run.py) | Phát lại [bộ G9.0](../g9/baseline.md) trên 10 khách. So hai hồ sơ cũ, format 1 và format 2. Đọc `matched` của từng ca, vì script thu cả kết quả từ chối. Chỉ tính 5 câu LINQ trong nhóm LINQ. SQL viết tay, Dapper và Tedious báo riêng |

### Hai image của cùng SHA

**Dùng runner `89870a5` cho hai image.** Lượt đầu dừng sau khi đọc vì gọi sai số đối số kiểm readiness. Bản sửa thay một dòng trong `g92.py`. Giữ nguyên binary và image `addb279`. Đoạn sau tạo checkout riêng chỉ cho các lệnh bổ sung. Trên checkout đã có commit này có thể dùng thư mục hiện hành nếu đã cài client.

```bash
runner=89870a57d24a1887bfbd9573bbc309902ee311d0
git diff --exit-code "$revision" "$runner" -- crates Cargo.toml Cargo.lock Dockerfile deploy
git worktree add --detach "$out/observer" "$runner"
cd "$out/observer"
dotnet restore --locked-mode "$orm/efcore"
dotnet build -c Release --no-restore "$orm/efcore"
(cd "$orm/tedious" && npm ci --ignore-scripts --no-audit --no-fund)
python3 -u "$orm/g92.py" --out "$out/repeat-matrix.json"
python3 -u "$orm/g92.py" --baseline "$g91_binary" --out "$out/repeat-baseline.json"
python3 -u "$orm/reload.py" --out "$out/repeat-reload.json"
```

Dùng lại hai tag do 53 bước tạo. Đối chiếu ID từ Docker và trường `images` trong `run/manifest.json` trước khi kiểm. [Bộ thử image format 1](../../tests/clients/orm/images.py) và `g92.py --image` gắn TOML cùng tệp TLS chỉ đọc. Dùng binary trực tiếp cho bài nạp nóng.

```bash
for kind in source offline
do
  tag=posql:g81
  if [[ "$kind" == offline ]]
  then
    tag=posql:g81-offline
  fi
  docker --host=unix:///var/run/docker.sock image inspect --format '{{.Id}}' "$tag"
  python3 -u "$orm/g92.py" --image "$tag" --out "$out/image92-$kind.json"
  python3 -u "$orm/images.py" "$tag" --out "$out/image91-$kind.json"
done
test "$(git rev-parse HEAD)" = "$runner"
test -z "$(git status --porcelain)"
```

Đối chiếu băm đầu vào, SHA, ID image, trạng thái dọn phiên và từng điều kiện trong [hồ sơ bàn giao](acceptance.md#hồ-sơ-bàn-giao). Tách kết quả image khỏi mẫu số 84. Giữ log thô ở ngoài thư mục bằng chứng, không công bố bí mật, SQL ứng dụng hoặc tham số thực.

### Quan sát bổ sung khi chuyển phiên

Sau lượt chính, chạy [overlap92.py](../../tests/clients/orm/overlap92.py) từ bản tài liệu chứa [client Tedious bổ sung](../../tests/clients/orm/tedious/overlap92.mjs). Đặt `docs_checkout="$out/observer"` nếu dùng checkout vừa tạo. Mã của hai tệp quan sát giống với lần chạy riêng tại `ef311aa`. Giữ `CARGO_TARGET_DIR` trỏ tới thư mục target tuyệt đối ở bản ghép Rust, không dựng lại gateway. So SHA-256 của binary với `sha256.gateway` trong `matrix.json` trước khi chạy và trong `overlap.json` sau khi chạy. Ghi riêng SHA của bộ quan sát.

```bash
(
  cd "$docs_checkout"
  git rev-parse HEAD
  (cd "$orm/tedious" && npm ci --ignore-scripts --no-audit --no-fund)
  sha256sum "$CARGO_TARGET_DIR/release/posql-server"
  python3 -u "$orm/overlap92.py" --out "$out/overlap.json"
)
```

Bộ này tạm dừng một phản hồi PG qua TLS và quan sát sau hàng TDS đầu tiên. Kiểm phiên cũ còn giữ khóa trong lúc thêm và đổi tên cột, phiên mới đọc đúng bản, tên đã rút bị chặn dù cột vật lý tồn tại. Kiểm tiếp ATTENTION và ngắt kết nối khi rút phiên do SIGHUP hoặc SIGTERM. Tách các quan sát này khỏi 53 bước và 84 biến thể.

## Quay lui

Ngừng nhận phiên mới, rút phiên cũ và dừng tiến trình bằng SIGTERM. Cho bộ quản lý tiến trình thời gian chờ dài hơn `POSQL_DRAIN_SECONDS`. Khôi phục binary G9.1 đã kiểm băm, [TOML format 1](../../crates/posql-catalog/src/lab.toml) và schema tương thích. Giữ `POSQL_SQL_PROFILE=catalog-v1`, đổi `POSQL_CATALOG_FILE` sang bản cũ và bỏ `POSQL_CATALOG_RELOAD`. Khởi động lại, kiểm `/ready`, R01–R03 và các lệnh bị từ chối theo BACK-92 trước khi cho phép phiên lab mới. Với thay đổi cấu hình không tương thích ngay trong G9.2, cũng cần dừng và khởi động lại bằng bộ cấu hình đã duyệt.
