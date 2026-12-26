# G9.1 · Chạy và kiểm tra catalog-v1

**Phạm vi.** Đây là hồ sơ đọc một bảng qua TDS 7.4. Dịch vụ là binary Rust `posql-server`. [Ba client](../../tests/clients/orm) và Python chỉ chạy ở máy kiểm thử. Cấu hình mặc định của gateway là `customers-v1`. Muốn dùng compiler mới, chọn hồ sơ và cấu hình rõ ràng.

## Khởi động với PostgreSQL có sẵn

Tiếp tục dùng [cách cấp TLS, PG và thông tin đăng nhập](../../deploy/README.md). Không đưa mật khẩu vào TOML. Trong môi trường đã cấu hình các biến của PoSQL, bổ sung hai biến này trước khi chạy binary.

```bash
export POSQL_SQL_PROFILE=catalog-v1
export POSQL_CATALOG_FILE="$PWD/crates/posql-catalog/src/lab.toml"
cargo build --locked --release --bin posql-server
./target/release/posql-server
```

[Mẫu TOML](../../crates/posql-catalog/src/lab.toml) giả định database logic `Sales` và role PG `posql_reader`. `PGDATABASE` vẫn là database vật lý. Đổi TOML cho khớp schema thực đã duyệt. Cấu hình không tạo bảng, không cấp quyền và không tự dò để công bố các bảng mới. Kiểm trước trên bản sao lab.

| Đầu vào | Điều kiện G9.1 |
|---|---|
| Tệp | Tệp thường, UTF-8, tối đa 256 KiB. `format = 1`, `profile = "catalog-v1"`. Chỉ dùng `POSQL_CATALOG_FILE` với đúng hồ sơ. Sai biến, tệp hoặc schema thì không mở cổng |
| Quan hệ | 1–64 bảng thường, mỗi bảng 1–128 cột ánh xạ, khóa chính 1–32 cột int không NULL. ID dương. ID bảng duy nhất và ID cột duy nhất trong toàn cấu hình. Cấm trùng tên logic sau chuẩn hóa và trùng đích vật lý |
| Tên | Bảng và cột logic dùng ASCII, chữ, số hoặc gạch dưới, không bắt đầu bằng số, tối đa 63 byte. So khớp không phân biệt chữ hoa thường ASCII. Tên PG giữ nguyên, tối đa 63 byte mỗi thành phần. Tên schema và bảng được trích dẫn riêng |
| Kiểu | `int4 → int`, `bool → bit`, `varchar(50) → nvarchar(50)`. Khớp chính xác kiểu, độ dài, cờ NULL. Cột chữ khai báo `collation = "pg_catalog.default"` và `text_ops = "project"`. Không tự giả định collation của SQL Server |
| Quyền | Một role đăng nhập chỉ đọc. Từng bảng cần SELECT cấp bảng để thực hiện LOCK TABLE ONLY. Role có CONNECT và USAGE, không sở hữu bảng, không có quyền ghi kể cả qua cột ẩn hay quyền kế thừa. [Kiểm tra chi tiết](../../crates/posql-postgres/src/catalog.rs). RLS và bảng phân vùng chưa được hỗ trợ |

Để giảm quyền ngoài gateway, giữ thông tin đăng nhập PG riêng và cô lập truy cập trực tiếp đến PG. SELECT cấp bảng vẫn cho role đọc trực tiếp những cột không công bố. Compiler đối chiếu mọi cột được client nhắc tới với TOML, kể cả WHERE và ORDER BY. Khi cần cô lập bằng quyền PG ở mức cột, hồ sơ này chưa đáp ứng.

**Vòng đời.** Mỗi tiến trình nạp một snapshot bất biến. Server kiểm toàn bộ catalog trong giao dịch đọc, xác nhận COMMIT rồi mới lắng nghe. `/ready` kiểm lại toàn bộ. Mỗi lần đọc đều khóa bảng và kiểm lại OID, cấu trúc và quyền. Khi sửa cấu hình, dừng nhận kết nối, rút phiên, đổi tệp và khởi động lại. Không có nạp nóng hoặc kiểm lại lịch sử ID qua nhiều lần khởi động. Khi cần quay lui, khôi phục tệp và schema tương ứng, khởi động lại và kiểm readiness. Không đổi sang hồ sơ khác khi kiểm lỗi.

## Phạm vi câu lệnh

```sql
SELECT TOP (@n) [c].[Id], [c].[Name]
FROM [dbo].[Customers] AS [c]
ORDER BY [c].[Id]
```

Các giá trị `@n`, `@id`, `@k` do client truyền vào qua `sp_executesql` với kiểu int. Không ghép giá trị ứng dụng vào văn bản SQL. Hỗ trợ một SELECT có schema, một bảng, danh sách cột tường minh, bí danh, so sánh số nguyên, AND, kiểm NULL cho int/bit, ORDER BY cột int. TOP 0–1.000. OFFSET 0–2.147.483.647 đi kèm FETCH 1–1.000. Phân trang yêu cầu thứ tự chứa toàn bộ khóa chính. Mặc định trả tối đa 1.000 hàng, dùng hàng thứ 1.001 để phát hiện tràn. Khi có lỗi muộn phải bỏ toàn bộ kết quả dở và dùng kết nối mới.

- Giới hạn 8.192 byte SQL, 256 token có nghĩa, độ sâu parser 16, 32 vị trí bind kể cả hằng, 32 cột đầu ra. Hằng số nguyên có dấu âm được đọc từ độ lớn biểu diễn được bằng int32. Với giá trị nhỏ nhất `-2147483648`, dùng bind int. Không tự đổi decimal sang int.
- Chỉ ACK chuỗi 15 SET mặc định của Tedious 18.6.1 nếu đó là SQLBatch đầu tiên của phiên. Áp dụng các mặc định của tập đọc đã công bố, giao dịch PG READ COMMITTED READ ONLY. Không mở batch tổng quát, thủ tục người dùng hay SET tùy ý. Không chuyển lệnh khởi tạo xuống PG.
- Lệnh ngoài phạm vi trả 50001. Sai schema, quyền hoặc lỗi backend trả 50002. Lỗi đăng nhập trả 18456. Không thử lại câu lệnh bị từ chối bằng một trong hai compiler cũ. Các mẫu không bảng, COUNT, JOIN, bind chuỗi, DML và giao dịch do client điều khiển chưa thuộc `catalog-v1`. Xem [kế hoạch mở rộng](../g9.md).

## Chạy độc lập bộ ứng dụng

Dùng môi trường có Docker với ảnh PG 17.12 của [lab](../../tests/smoke.py), OpenSSL, Rust 1.95.0, Python 3, .NET SDK 10.0.405 và Node.js 24.22.3. Lệnh chạy từ gốc checkout sạch, không chạy đồng thời với build khác. Bộ thử tự tạo PostgreSQL tạm, chứng chỉ và tài khoản tổng hợp trên loopback. Tên `POSQL_MODE=staging` bên trong helper chỉ bật xác minh TLS hai chặng trong lab. Bộ thử không dùng địa chỉ staging.

```bash
set -eu
cargo build --release --locked --bin posql-server
dotnet restore --locked-mode tests/clients/orm/efcore
dotnet build -c Release --no-restore tests/clients/orm/efcore
(cd tests/clients/orm/tedious && npm ci --ignore-scripts --no-audit --no-fund)
out=$(mktemp -d)
python3 tests/clients/orm/g91.py --out "$out/catalog-v1.json"
python3 tests/clients/orm/run.py --out "$out/legacy.json"
python3 tests/clients/orm/run.py --catalog --out "$out/comparison.json"
```

[`g91.py`](../../tests/clients/orm/g91.py) dừng khi sai dữ liệu, metadata, trạng thái khởi tạo, tham số, dùng lại statement, mã lỗi hoặc số phiên. [`run.py`](../../tests/clients/orm/run.py) thu số liệu lịch sử của hai hồ sơ cũ, bao gồm các câu bị từ chối. Tùy chọn `--catalog` phát lại đúng bộ lệnh G9.0 qua hồ sơ mới. Đối chiếu trường `profiles` của hai hồ sơ gốc với [G9.0](../evidence/g9/44854f0/clients.json). Không cộng các câu viết tay vào điểm LINQ.

## Kiểm tra image và hồi quy

Sau khi [dựng và kiểm tra cả hai image](../../deploy/README.md) trên đúng mã Rust, chạy thêm các lệnh dưới đây. Thay hai tag nếu đã dùng tên khác. Bộ thử gắn TOML và vật liệu TLS chỉ đọc, chạy image không đặc quyền và chỉ xuất cổng tạm ra loopback.

```bash
python3 tests/clients/orm/images.py posql:g81 --out "$out/source.json"
python3 tests/clients/orm/images.py posql:g81-offline --out "$out/offline.json"
```

Tên tag do [bộ hồi quy cũ](../../tests/g81_checks.py) đặt. Xác minh ID image thực tế với manifest của lượt dựng. Bộ thử image thực hiện lại các ca ứng dụng, kiểm giá trị biên int, giới hạn 1.000 hàng, thay đổi quyền và thay OID trên cùng kết nối. Không tính lặp các ca image vào mẫu số 9. Bộ 53 bước vẫn dùng [quy trình G8.1](../g8.1/runbook.md) tới `seal`, độc lập với lệnh G9.1. Dừng trước `screen` và đợt 207 đường. Không chạy staging hoặc tải SQL Server.
