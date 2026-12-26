# G9.5 · Điều kiện nghiệm thu từng bước

[Giới hạn kế hoạch](../g9.5.md#giới-hạn-kế-hoạch-và-review) · [ADR 0011](../decisions/0011-g95.md) · [Giá trị chuẩn](cases.json) · [Hai CTE](cte.sql) · [BENCH-95](performance.md)

**Mốc chức năng S4.** Đã chạy [ma trận TDS](../../tests/clients/orm/g95.py) cùng [các ca ngoài ma trận](../../tests/clients/orm/guards95.py). Các phép thử trong mục tiền kiểm dưới đây mô tả nền trước triển khai. Đánh giá riêng kết quả chức năng, độ tin cậy của phép đo và tính tương thích với SQL Server.

## Kiểm tra trước khi viết gateway

- [EF Core SQL Server 10.0.6](linq.md) sinh 32 lệnh ngoại tuyến thuộc 8 hình dạng, một `@n int` mỗi lệnh. Dùng `CommandText` thực, không gửi phần khai báo từ `ToQueryString()`. [PostgreSQL 17.12](fixture.md) đã khớp 32/32 khi viết cách khác bằng JOIN và nhóm, thêm 8/8 trên T1 và T2. Kiểm lại từ gốc repo bằng `python3 -B docs/g9.5/recheck.py`.
- [Kiểm tra Rust](preflight.rs) ở nền `d35a2e1`. Nối [bảng mới](shipment.toml) vào TOML v4 ngay trong bộ nhớ. Cả bảy bảng hợp lệ và truy vấn phẳng tới Shipments biên dịch thành công. `MsSqlDialect` của sqlparser 0.64 đọc đủ 10/10 câu với giới hạn 16, từ 40 đến 74 token có nghĩa. `compile_catalog` của G9.4 từ chối cả 10 với `Unsupported SELECT feature`. Như vậy có thể kiểm riêng giới hạn ngữ pháp ngay cả khi tên bảng đã được biết.
- Chạy khối dưới từ thư mục gốc repo trên nhánh kế hoạch với Rust 1.95.0, jq, cache Cargo đã có và target mặc định hoặc target riêng. Câu lệnh chỉ tạo chương trình thử bên ngoài workspace Cargo. Giữ phép kiểm này khi triển khai để phát hiện mở cú pháp nhầm trên format 4.

```bash
set -eu
lab=$(mktemp -d)
cargo build --locked --offline -p posql-compiler --message-format=json > "$lab/build.jsonl"
posql_plan_rlib() {
  jq -r --arg n "$1" 'select(.reason=="compiler-artifact" and .target.name==$n) | .filenames[] | select(endswith(".rlib"))' "$lab/build.jsonl"
}
rustc --edition=2024 docs/g9.5/preflight.rs -o "$lab/preflight" \
  -L "dependency=$(dirname "$(posql_plan_rlib sqlparser)")" \
  --extern "posql_catalog=$(posql_plan_rlib posql_catalog)" \
  --extern "posql_compiler=$(posql_plan_rlib posql_compiler)" \
  --extern "sqlparser=$(posql_plan_rlib sqlparser)"
"$lab/preflight"
```

## Sổ ca bắt buộc

| Nhóm | Nghiệp vụ | Mỗi client | Tổng ca | Mở ở |
|---|---:|---:|---:|---|
| [R01–R03](../../tests/clients/orm/cases.json) | 3 | 10 | 30 | S0 |
| [R04–R06](../g9.2/cases.json) | 3 | 18 | 54 | S0 |
| [R07–R14](../g9.3/cases.json) | 8 | 32 | 96 | S0 |
| [R15–R26](../g9.4/cases.json) | 12 | 48 | 144 | S0 |
| R27–R30 | 4 | 16 | 48 | S1 |
| R31–R32 | 2 | 8 | 24 | S2 |
| R33–R34 | 2 | 8 | 24 | S4 |
| **R01–R34** | **34** | **140** | **420** | **S6** |

Mỗi tổ hợp cần đủ mọi biến thể, kể cả ca trả 0 hàng. Mỗi client phải có 288 hàng và 35 kết quả rỗng. Chốt khóa `(client, id)`, các mã băm cũ, đầu vào, tên, kiểu, cờ NULL, giá trị, số lần lặp và thứ tự. So đa tập ở các mã cũ đã khai báo `bag`. Không thay thế so từng ca bằng tổng hàng. EF Core chạy LINQ thật qua `ToListAsync` cho tám mã mới, Dapper và Tedious dùng tham số thật. Ghi đúng một lệnh nghiệp vụ tại mỗi lần gọi. Giữ hai database và hai tập khách của [fixture](fixture.md).

## Metadata và tham số

| Mã | Cột kết quả theo thứ tự | Slot PG int4 theo thứ tự |
|---|---|---|
| R27 | CustomerId int | `n, 1` |
| R28 | OrderId int | `n, 1` |
| R29 | ProductId int | `n` |
| R30 | CustomerId int | `1, 1, n` |
| R31 | OrderId int, LineCount int? | `n` |
| R32 | OrderId int | `n` |
| R33 | OrderId int | `1, n` |
| R34 | OrderId int, LastDay int? | `n` |
| T1 | OrderId int, LastDay int? | `n` |
| T2 | OrderId int, DeliveredCount int? | `n` |

`?` là khả năng NULL được công bố trên TDS. COUNT giữ metadata nullable hiện có kể cả khi giá trị chắc chắn là 0. Các số 1 trong bảng là hằng `SELECT 1` do compiler bind. Mỗi RPC ở đây chỉ truyền một đối số nghiệp vụ int, không truyền thêm hằng. Kiểm 96 RPC mới của ma trận và 16 lần CTE riêng, tên, ordinal, INTN `0x26`, độ rộng bốn byte, giá trị, bind PG và cột trả lại. Ghi rõ thông tin nào do API, codec hoặc bộ quan sát lab xác nhận. Đối chiếu cờ RPC_NOMETADATA và NOCOUNT theo đường thực tế, không suy cờ từ DTO.

## Nhóm kiểm ngoài 420 ca

| Nhóm và chủ trì | Phép thử bắt buộc | Phải quan sát được |
|---|---|---|
| BASE-95 · D | Xác minh [G9.4](../g9.4/verify.py) tại checkout bàn giao, chạy 324 ca với G9.4 và G9.5 trên format 4, chạy 324 ca trên v5. Thử 96 ca mới và 16 CTE trên v4 đã bổ sung bảng 70 riêng | Không có thay đổi hành vi v4. Câu mới bị chặn trước PG với 50001. Đo với v4 gốc riêng để phân biệt lỗi thiếu bảng |
| MAP-95 · B/C | Thử ID trùng, FK chưa xác thực, sai kiểu, sai đích, bảng thiếu quyền, format lạ, nạp đồ thị mới qua SIGHUP | Khởi động lỗi không nhận TDS. Tệp nạp lại sai không thay snapshot. Format cũ giữ digest, v5 có digest riêng |
| SCOPE-95 · B | Thử alias trùng giữa hai SELECT anh em, cùng bảng qua hai alias, alias con che cha, cột chưa khai báo, tham chiếu sang anh em hoặc vượt cha, cột ẩn ở WHERE, sai hướng FK, đẳng thức đảo vế, cạnh đặt dưới OR | Alias tách biệt hợp lệ và đảo vế đúng cho cùng giá trị. Cấm bắt nhầm alias hoặc suy ra cột cha khi cột cục bộ thiếu. Ca sai trả 50001 và số lệnh nghiệp vụ tới PG không tăng |
| PRED-95 · B/D | R27–R30, thêm Orders.Id IN và NOT IN với Payments.OrderId có NULL. Kiểm lại với tập con rỗng, lặp, chỉ có NULL và bỏ NULL. Lặp cùng bind ngoài và trong, đổi giá trị và NULL cùng kiểu | Trên dữ liệu gốc, IN chọn 101, 102, 104. NOT IN không chọn đơn nào. Khi bỏ NULL khỏi tập con, NOT IN chọn 103, 105, 106. Khi tập con rỗng, NOT IN chọn đủ sáu. Giữ thứ tự nếu yêu cầu |
| SCALAR-95 · B/C | R31–R32, R34. Thêm phép chiếu một cột `OrderLines.Quantity` tương quan theo OrderId, không tổng hợp. Lần lượt giới hạn đơn ngoài bằng bind 104, 102, 101 | Lần lượt trả một hàng chứa NULL, một hàng chứa 1, rồi lỗi cardinality `21000` → 50002. Không chọn dòng tùy ý. Kiểm COUNT tràn bằng mô phỏng có nhãn và MAX nguồn toàn NULL |
| CTE-95 · A/B/D | Mỗi khối T1/T2 trong [cte.sql](cte.sql) là một lệnh riêng. Bỏ dòng mã. Dapper và Tedious truyền `@n` lần lượt 100, 101, 104, 106. Ngoài 16 ca RPC, kiểm thêm SQLBatch bằng cách dùng số nguyên cố định của từng mẫu tại vị trí `@n`. Không gửi biến chưa khai báo. Thử CTE tham chiếu trước, tự tham chiếu, tên hoặc cột trùng, cột không được xuất, CTE thừa, nhiều tham chiếu, lệnh ghi trong WITH | 16/16. [Hai tập chuẩn](fixture.md#hai-cte-ngoài-ma-trận-420-ca) có lần lượt 0/1/3/4 và 0/1/2/3 hàng mỗi client. Mỗi lần đúng một kết quả. Các dạng bị cấm dừng trước PG |
| META-95 · A | Thử RPC thiếu, thừa, trùng, sai kiểu, giá trị NULL hợp lệ và SQLBatch. Đo COLMETADATA khi rỗng, ROW, DONE, DONEINPROC, DONEPROC, NOCOUNT hai trạng thái | Đầu ra theo bảng, đúng token kết thúc và số hàng, không lọt schema trung gian. Với câu sai đủ khung 50001, phiên còn dùng được. Khung mất đồng bộ thì đóng |
| EXT-95 · D/B/C | Khởi động v5 với sáu bảng, kiểm R01–R32 và từ chối bảng chưa đăng ký. Tạo bảng 70 ở PG riêng, thêm [đoạn TOML](shipment.toml), khởi động lại. Kiểm thêm JOIN phẳng Orders và Shipments bằng cạnh mới ở cả hai chiều, chặn khi bỏ cạnh trong TOML. Lặp khi đổi tên vật lý có dấu chấm, khoảng trắng và trích dẫn hợp lệ. Lặp R33–R34 với tên logic và ID mới cùng FK tương ứng | Cùng SHA-256 của binary, 396 ca cũ trước mở rộng, sau mở rộng đủ 420 + 16 và giữ kết quả khi đổi ánh xạ. Khi đổi tên logic dùng câu tương ứng riêng ngoài điểm. Không thêm bảng bằng Rust hoặc nhánh đặc biệt cho mẫu |
| PG-95 · C | Đổi OID, quyền SELECT, cấp quyền ghi, sai PK/FK trên bảng chỉ xuất hiện trong truy vấn con. Thử bảng con kế thừa, cột sai attnum, kế hoạch sai nguồn hoặc chu kỳ. Cho truy vấn ngoài rỗng, đảo thứ tự hai nguồn ở hai phiên | Kiểm phụ thuộc trước metadata ngay cả khi không có hàng. Khóa một lần theo thứ tự catalog. Không đọc bảng con. Không chấp nhận nguồn trống tùy ý. `/ready` phản ánh schema sai rồi phục hồi |
| CACHE-95 · C | Lặp cùng lệnh trong phiên, thay bind giá trị và NULL. Thử từng biến đổi độc lập trên khóa Rust gồm cha, occurrence, loại cạnh, CTE ordinal, phụ thuộc, nguồn, OID, epoch, chữ ký bind, metadata, digest và SQL | Chỉ tái sử dụng khi khóa khớp đầy đủ và kiểm quyền lại thành công. Giữ ngân sách một SELECT mỗi phiên, không giữ hàng, giá trị hoặc quyết định quyền |
| LIMIT-95 · A/B | Thử tại cận và vượt một theo [ngân sách](../decisions/0011-g95.md#ngân-sách-và-phát-sql). Đặt nhiều bind và nút rải giữa các SELECT, CTE và gốc. Thử hơn 1.000 dòng đầu vào nhưng ít nhóm đầu ra | Nếu giới hạn khác chặn trước, dùng unit test ở tầng tương ứng. Vượt ngân sách truy vấn → 50001, không có truy vấn con nào bị cắt ngầm |
| LIVE-95 · A/C | Giữ reader lâu, nạp cùng file, nạp thay đổi tên cột hợp lệ, thử đổi role, FK và format. Hủy lúc đợi khóa, tính tổng và truyền hàng. Thử client rớt và SIGTERM | Cùng file giữ epoch. Đổi hợp lệ tăng một sau COMMIT, chỉ phiên mới thấy. Thất bại giữ epoch. Đối chiếu ATTENTION, không phiên khác nào bị hủy. Kiểm hết giao dịch và khóa sau dọn |
| STREAM-95 · A/C | 1.000 và 1.001 hàng ngoài, 1 MiB ROW trừ/đúng/cộng một byte, client chậm, lỗi PG sớm và muộn. Kiểm cận byte qua phép chiếu rộng của đường phẳng kế thừa. Dùng nguồn mô phỏng có nhãn ở tầng adapter khi không ép được thời điểm trên PG thật | 50002 khi vượt trần hoặc lỗi thực thi. Không có DONE thành công sau lỗi. Bỏ kết quả dở, rollback hoặc loại kết nối PG, đóng TDS theo hợp đồng cũ, phiên độc lập đọc tiếp |
| BACK-95 · D | Ngừng tiếp nhận, rút phiên, thử G9.4 với v5 rồi restart G9.4 v4 trên cùng hai database | Readiness 503 khi rút, G9.4 từ chối v5, v4 sẵn sàng và đọc đủ 324. Giữ băm dữ liệu, OID, thời điểm khởi động PG và bảng mới |

## Quyết định về ma trận G9

D đối chiếu từng dòng [phạm vi đọc](../g9/coverage.md) với ca và bằng chứng, giữ danh sách dưới đây khi xét chuyển mốc. Mỗi mục hoãn cần chấp thuận thay đổi phạm vi trước khi đóng G9 hoặc phải bổ sung ca và triển khai. Không tự chuyển một phần đã kiểm thành cả nhóm đạt.

| Hạng mục | Quyết định đề xuất và lý do | Người nhận |
|---|---|---|
| Số, bit, nhị phân và định danh | Giữ miền [G9.3](../decisions/0009-g93.md#giới-hạn-còn-lại) và phép tổng hợp G9.4. Chưa mở số học decimal tổng quát, ép kiểu chéo, thứ tự GUID hay truyền giá trị mất chính xác qua driver | A/B/C khóa miền, D ghi sai khác |
| Văn bản, collation và thời gian | Giữ nvarchar theo chính sách đã kiểm, date và datetime2 theo scale đã duyệt. Hoãn char/varchar/text, datetime, datetimeoffset và collation mới cho tới khi có hợp đồng mã trang, độ chính xác và offset gốc | A/B/C |
| Biểu thức và điều kiện | Chỉ thêm các phép int nêu trong ADR. Hoãn OPENJSON, CASE nhiều nhánh và ISNULL/COALESCE tổng quát vì chưa khóa kiểu và giá trị biên | B/D |
| JOIN, nhóm, tập hợp, sắp xếp và trang | Giữ phạm vi phẳng G9.4. Hoãn kết hợp tự do với tầng lồng, phân trang trên JOIN, FK ghép và so trùng chuỗi vì cần hợp đồng thứ tự, NULL và collation | B/C |
| Tên, subquery và CTE | Mở đúng quy tắc đã khóa. Hoãn đệ quy, bảng dẫn xuất và tham chiếu xuyên nhiều tầng vì chưa có kiểm chứng ngân sách và quyền | B/D |
| Tương thích thực tế | Fixture PG chỉ kiểm kết quả theo yêu cầu đã công bố. Không dùng làm bằng chứng khớp SQL Server. Đối chứng thật thuộc G15. Q-01/Q-03/Q-04 và staging 0/11 còn mở | D |

## LAB-95 và hồ sơ ghép

1. Chốt checkout sạch và một SHA ứng viên. Theo [runbook G9.4](../g9.4/runbook.md), chạy fmt, Clippy toàn workspace với `-D warnings`, Rust mặc định và mọi tính năng, doctest, Python, và từng test cần fixture kể cả các ca ignored. Giữ đủ [53 bước](../../tests/g81_checks.py), hai profile tĩnh, năm câu LINQ cũ và raw. Chạy đến `seal`, bỏ `screen`. Ghi các lần thử lại và nguyên nhân.
2. Kiểm riêng format 1/2/3/4/5 với 30/84/180/324/420 ca. Chạy thêm 16 CTE trên v5, toàn bộ nhóm độc lập, rồi hai image source và offline × năm format theo đúng ID trong manifest. Ghi riêng SHA công cụ quan sát `catalog-lab`, kiểm lại giá trị trên Release. Chạy lịch BENCH-95 tuần tự trên máy đo rảnh.
3. Lưu `docs/evidence/g9/<sha>/g9.5/` gồm `manifest.json`, `matrix.json`, `cte.json`, `scope.json`, `guards.json`, `pg.json`, `cache.json`, `stream.json`, `reload.json`, `extension.json`, `back.json`, `images.json` và `bench/`. Nối sang `regression/`. Ghi phiên bản driver, toolchain, SHA nguồn, hash binary, lockfile, cấu hình, digest, kỳ vọng và quan sát từng ca. Chỉ dùng dữ liệu lab. Không lưu thông tin đăng nhập, chứng thư riêng hay SQL ứng dụng thật.
4. Viết trình kiểm ngoại tuyến khi triển khai. Thử bản sao thiếu ca, trùng khóa, sai thứ tự, tráo ID image, đổi giá trị NULL, bỏ một nguồn, sửa mẫu đo rồi tính lại checksum. Xác minh từ clone sạch. Đổi mã ảnh hưởng đường thực thi phải khóa lại SHA và kiểm lại. D phân biệt rõ trạng thái chức năng, review đúng SHA, BENCH-95 và phần chưa được kiểm. Thiếu bằng chứng, lỗi chặn hoặc trượt ca bắt buộc thì chưa nghiệm thu chức năng.
