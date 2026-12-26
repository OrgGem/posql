# TDS, driver và giao dịch từ G9 đến G15

**Hợp đồng kiểm thử [G9](../g9.md).** Đích đầu tiên là đọc bằng LINQ qua EF Core trên schema có sẵn. Tách kết quả theo phiên bản driver, phương thức gọi và hồ sơ SQL. Giữ staging mở 0/11.

**[G9.5 · Đề xuất v0.12](../contracts.md#v012--chg-012).** Kiểm một bộ kết quả cho cả cây. Phân biệt tham số của RPC và slot hằng do compiler thêm. Giữ cờ NULL của COUNT, không trả DONE thành công khi scalar có nhiều hàng. [Metadata và tham số](../g9.5/acceptance.md#metadata-và-tham-số).

**[G9.4 · v0.11 trong lab](../contracts.md#v011--chg-011).** Một bộ kết quả cho cả hai nhánh tập hợp. [Đầu ra dự kiến](../g9.4/acceptance.md#metadata-và-tham-số) tách metadata logic, số slot PG, số tham số RPC và token kết thúc. Phải kiểm lại dữ liệu có NULL do phép nối, kể cả đối với PK bắt buộc.

**[G9.3 · Hợp đồng v0.10](../contracts.md#v010--chg-010).** Hai driver dùng [TYPE_INFO thực tế](../evidence/g9/b439cd3/g9.3/types.json) khác nhau cho decimal(12,2). SqlClient 6.1.8 gửi NUMERICN `0x6C` dài 17 byte. Tedious 18.6.1 gửi DECIMALN `0x6A` dài 9 byte. Gateway giữ precision và scale, xuất 9 byte gồm dấu. [Hướng dẫn](../g9.3/runbook.md) ghi rõ cấu hình giờ dân sự, giới hạn decimal của JavaScript và cách xử lý lỗi muộn.

**[G9.2 · Hợp đồng v0.9](../contracts.md#v09--chg-009).** RPC cho format 2 có `BindValue::NVarChar` ngoài int. Kết quả `COUNT(*)` là INTN 4 byte, nullable. Cột `bit` bắt buộc trên format 1 và 2 phát BIT cố định, không gửi thêm byte độ dài ở ROW. BITN giữ cho cột có thể NULL, gồm bên phải LEFT JOIN. [Kết quả qua hai driver](../g9.2/results.md) ghi lỗi SqlClient ban đầu và các giới hạn còn lại.

**G9.1 · [Bằng chứng](results.md).** Chấp nhận chính xác mẫu SET khởi tạo của Tedious 18.6.1 ở SQLBatch đầu tiên, bổ sung dạng `@statement` cho RPC khi chọn `catalog-v1`. Khởi tạo, RPC, metadata cả tập rỗng, Unicode, SQLBatch Regions và kết thúc yêu cầu đã kiểm bằng ứng dụng thật trên dữ liệu lab. Bộ thử .NET lấy metadata qua `GetSchemaTable()`. Giữ nguyên hai cấu hình cũ.

## G9 · Đo trên ứng dụng

| Tác nhân | Ca cần chạy | Bằng chứng |
|---|---|---|
| Microsoft.Data.SqlClient 6.1.8 | Mở kết nối mới, SQLBatch và RPC `sp_executesql` | Tách lỗi bắt tay, lệnh khởi tạo và câu đọc. Kiểm `GetSchemaTable()`, NULL và kiểu CLR |
| EF Core với provider SQL Server | Ánh xạ sẵn Customers và Regions rồi mở rộng sang Orders. Chạy LINQ `AsNoTracking()` với lọc tham số, sắp xếp theo khóa, phân trang và projection có cột nullable | Đọc đến cuối bằng `ToListAsync()`. So đối tượng, thứ tự và dữ liệu trang rỗng. `ToQueryString()` chỉ giúp chẩn đoán |
| Dapper trên cùng SqlClient | Chạy `QueryAsync<T>` với mẫu tương ứng, khai báo rõ kiểu và cỡ tham số | So ánh xạ theo tên, Unicode, giá trị rỗng và NULL. Kiểm cả kiểu trên reader vì DTO có thể che sai lệch |
| Tedious trên Node.js, driver độc lập | Chạy `execSqlBatch` và `execSql` có tham số | So sự kiện `columnMetadata`, `row`, lỗi và kết quả khi hoàn tất yêu cầu |

EF Core và Dapper dùng chung một triển khai TDS. Ưu tiên Tedious vì lab đã có Node.js. Ghi phiên bản provider và driver thực nạp. Kiểm 0, 1 và nhiều hàng. Báo số ca đạt trên tổng ca từng đường. SQL do ORM sinh ra phải sửa tay được tính riêng.

**Khởi tạo.** Giữ TDS 7.4, TLS xác minh CA và tên, SQL authentication. Tắt MARS và pooling. Kiểm PRELOGIN, LOGIN7, LOGINACK và ENVCHANGE về database, ngôn ngữ, cỡ gói và collation. [Sales hiện có](../g7/workload.md) chỉ nhận một số mẫu `@@VERSION`, `DB_NAME()` và `SET NOCOUNT`. [Thử nghiệm Tedious 18.6.1](baseline.md) ghi nhận lỗi trước callback kết nối. Driver gửi một loạt SET. Cần chốt riêng mẫu khởi tạo và hiệu lực từng lệnh. Đòi hỏi `startupErrors=[]` và `queryMatched=true` ở cả hai cách gọi, đồng thời kiểm metadata khi nghiệm thu. Từ chối thiết lập chưa hỗ trợ. Chỉ nhận `SERVERPROPERTY` khi đã xác định kiểu và giá trị.

## Hợp đồng kiểu trước khi mở rộng LINQ

[RPC](../../crates/posql-tds/src/rpc.rs) phân biệt văn bản điều khiển với tham số dữ liệu. Format 1 chỉ mở giá trị int hoặc NULL int. Format 2 thêm `nvarchar(n)` kể cả NULL có kiểu. [Metadata chuỗi](../../crates/posql-tds/src/response.rs) vẫn là NVARCHAR(50). Giữ cùng snapshot khi lấy schema cả cho kết quả rỗng. Khi mở rộng, so tên, thứ tự, kiểu, độ dài, precision và scale giữa khai báo, TYPE_INFO, bind PG và COLMETADATA.

- Kiểm INT tại hai biên, BIT với 0, 1 và NULL. Với NVARCHAR thử NULL, chuỗi rỗng, chữ Việt và ký tự cần hai đơn vị UTF-16. Khai báo theo đơn vị UTF-16, độ dài trên dây theo byte. Không cắt ngầm hoặc suy ra quy tắc so sánh từ chữ hoa thường của tên cột.
- Nếu cần DECIMAL(9,2), phân tích dấu phẩy trong kiểu trước khi tách khai báo. Kiểm số âm, tràn và làm tròn. Với DATETIME2(7), chốt xử lý phần nhỏ hơn micro giây của PG. Từ chối phần chưa định nghĩa. Chưa mở DDL, migration hoặc tự tạo bảng.
- Giữ 50001 cho bind ngoài hợp đồng. Schema PG lệch phải báo 50002 trước hàng đầu. Nếu lỗi khi đang đọc thì bỏ trang dở, không dịch mốc.

## G10 · Giao dịch quyết định thời điểm trả kết quả

[Bộ giải mã](../../crates/posql-tds/src/lib.rs) đang yêu cầu descriptor bằng 0 trong ALL_HEADERS. [PG](../../crates/posql-postgres/src/lib.rs) mở giao dịch đọc riêng cho từng lệnh. Cần hồ sơ ghi với quyền riêng và hai đường kiểm thử độc lập.

1. **Autocommit.** Kiểm INSERT, UPDATE và DELETE tác động 0, 1 và nhiều hàng. Xác nhận DONE_COUNT khi NOCOUNT tắt, cờ được xóa khi bật. Với OUTPUT, giữ kết quả có giới hạn tới khi COMMIT thành công. Nếu mất kết nối trước xác nhận COMMIT, đánh dấu chưa xác định và không tự phát lại.
2. **Giao dịch client.** Kiểm cả `BeginTransaction()` qua Transaction Manager Request và lệnh T-SQL đã duyệt. Gắn một phiên với một kết nối PG. Phát descriptor 8 byte qua ENVCHANGE khi bắt đầu, đối chiếu trên từng yêu cầu, giữ DONE_INXACT và kết thúc descriptor khi commit hoặc rollback toàn bộ. Không bọc thêm giao dịch cho từng SELECT. Kiểm SAVE TRANSACTION rồi rollback về điểm lưu, giao dịch ngoài vẫn hoạt động.

Đối chiếu bằng phiên thứ hai trước và sau commit. Thử trùng khóa và sai khóa ngoại. PG có thể đưa cả giao dịch vào trạng thái lỗi. Chốt ca nào phục hồi bằng savepoint, ca nào phải rollback. Chỉ ánh xạ SQLSTATE sang số lỗi, state và class đã kiểm chứng. Lọc thông báo. Khi ATTENTION hoặc ngắt kết nối, kiểm hủy, rollback, khóa và phiên PG. Không nối ACK vào gói dở.

## Các phụ thuộc sau G10

- **G11.** RPC thủ tục đăng ký cần RETURNVALUE, RETURNSTATUS và thứ tự COLMETADATA, ROW, DONEINPROC, DONEPROC với cờ MORE. Kiểm `NextResult()` và tham số đầu ra sau khi đóng reader. Tách nhiều câu lệnh khỏi dịch thân thủ tục tùy ý.
- **G12–G13.** Catalog ảo phải khớp metadata và quyền nhìn thấy. Trước khi bật pool, kiểm RESETCONNECTION, dọn giao dịch, NOCOUNT, danh tính và trạng thái phiên giữa hai lượt mượn. Loại kết nối khi không xác nhận được trạng thái sạch. TVP, MARS và cơ chế xác thực bổ sung cần quyết định riêng.
- **G14–G15.** Đo tài nguyên và thời hạn theo từng driver. Bắt đầu đối chiếu từ G9 bằng ứng dụng mẫu tự quản và dữ liệu tổng hợp hoặc được phép. Chỉ lưu mã ca, kiểu, đếm, thời gian và băm kết quả chuẩn hóa. Khi chưa có đối chứng SQL Server được phép, ghi rõ mức kiểm bằng fixture. Không thu lưu lượng bên ngoài.
