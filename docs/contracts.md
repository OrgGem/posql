# Hợp đồng tích hợp Rust v0.3

**Mục tiêu của bốn luồng.** A, B và C dùng các ví dụ này để chạy độc lập. D giữ mẫu chuẩn và kiểm tra khi ghép. Bảng mô tả trách nhiệm logic. Các kiểu Rust thực tế và quy tắc phối hợp nằm ngay bên dưới. Hợp đồng v0.3 thay giao diện trả toàn bộ kết quả của v0.2 bằng kênh hàng và trạng thái hoàn thành riêng. Ánh xạ dữ liệu vẫn là `customers-v1`.

## Hồ sơ kết nối tham chiếu

- Microsoft.Data.SqlClient 6.1.8 cho PoC. TDS 7.4, SQL Authentication, TCP 1433. Client thử nghiệm bật `Encrypt=True` và `TrustServerCertificate=False`, tắt `MultipleActiveResultSets` và `Pooling`. Dùng một kết nối tokio-postgres cho mỗi phiên, không dùng pool. Không dùng `Encrypt=Strict` vì chế độ đó cần TDS 8.0.
- Một account thử nghiệm được cấp quyền đọc trên database logic `Sales`. Mapping mẫu `dbo.Customers` → `public.customers`. Chỉ cho phép tên đã ánh xạ duy nhất. Khóa phiên bản mapping suốt phiên, kiểm tra lại khi schema thay đổi.
- Bộ thử ban đầu dùng SQLBatch hoặc RPC `sp_executesql` với khai báo kiểu tường minh. Chỉ một statement và một result set. Không cho phép lệnh ghi. Nếu driver tự gửi lệnh khởi tạo, A0 phải ghi lại loại lệnh đã lọc và cùng B/D quyết định hỗ trợ hay trả lỗi.

## Dữ liệu giữa bốn luồng

| Hợp đồng | Bên tạo → bên nhận | Trường bắt buộc và bất biến |
|---|---|---|
| SessionContext | A → B, C | sessionId, database logic, quyền hiệu lực, cờ phiên, mappingVersion. Ảnh chụp bất biến theo request |
| CatalogSnapshot | C → B | mappingVersion, tên logic, tên PG đầy đủ, kiểu vật lý, kiểu T-SQL, độ dài và nullability. Chỉ chứa đối tượng được cấp quyền |
| QueryRequest | A → B | requestId, session, loại SQLBatch/RPC, statement, tham số có tên/kiểu/giá trị tách riêng, deadline. A giữ tín hiệu hủy xuyên suốt |
| QueryPlan | B → A → C | SQL PG, vị trí bind và tên nguồn, kiểu đích, cột theo thứ tự gồm nhãn/kiểu logic/kiểu vật lý, mappingVersion. Giá trị lấy từ request gốc |
| ResultEvent | C → A | Schema đúng một lần trước hàng đầu, 0..n Row, kết thúc bằng Complete hoặc Fault. Lỗi sớm có thể chỉ trả Fault |
| GatewayError | A, B, C → A | mã ổn định, giai đoạn, thông điệp an toàn, vị trí nếu có, cần đóng phiên hay không. A chuyển sang lỗi TDS theo ngữ cảnh |
| CaseResult | D thu từ mọi luồng | caseId, revision, phiên bản hợp đồng và môi trường, loại bằng chứng, kỳ vọng, kết quả, liên kết log đã lọc |

Không để sqlparser, token TDS hay đối tượng tokio-postgres xuất hiện trong kiểu chia sẻ. Chỉ truyền tham chiếu dữ liệu trong cùng tiến trình. JSON bên dưới là ví dụ cho fixture.

## Phạm vi hiện thực PoC trong Cargo workspace

- `posql-core` chứa mô hình có kiểu nhỏ nhất. `Column` gồm tên, `Kind::Int` hoặc `Kind::NVarChar` và cờ nullable. `Value` chứa `Int(i32)`, `Text(String)` hoặc `Null`. Độ dài logic Name là 50 đơn vị mã UTF-16.
- `posql-tds` nhận một SQLBatch hoặc RPC đơn, chuyển đến `posql-server` phần SQL và các cặp tên, giá trị int có thể NULL. Lời gọi RPC chỉ nhận sp_executesql có khai báo int khớp tham số.
- `posql-compiler` nhận `compile(sql, params)`, dùng MsSqlDialect của sqlparser và ánh xạ cố định customers-v1. Kết quả `QueryPlan` gồm `mapping_version`, `reads_customers`, `sql`, `params` theo vị trí bind và `columns` theo thứ tự đầu ra. `MAX_COLUMNS` trong core giới hạn cả compiler và TDS ở 32 cột. Chỉ nhận một tập con SELECT. Câu lệnh ngoài tập phải bị từ chối.
- `posql-postgres` chạy plan qua tokio-postgres. Từ chối plan có phiên bản khác `MAPPING_VERSION`. Kiểm tra kiểu vật lý trước khi đọc dữ liệu. Khi `reads_customers` bật, executor kiểm tra cả ba cột và khóa chính dưới khóa ACCESS SHARE trong giao dịch chỉ đọc. Danh sách ánh xạ cố định ở compiler. Chưa có catalog động.
- `posql-server` điều phối và giữ phiên. C# chỉ dùng cho chương trình thử nghiệm độc lập trong `tests/clients/dotnet`. Hình dạng JSON dưới đây mô tả ngữ nghĩa, chưa yêu cầu tuần tự hóa dữ liệu giữa các crate.

### CHG-001 · Thứ tự phản hồi và dọn phiên

1. A/D tạo `tokio::sync::mpsc::channel(8)`. C gọi `Session::execute(&mut self, &QueryPlan, Sender<Vec<Value>>)`. Trong cùng tác vụ, A/D theo dõi dữ liệu đến từ client, đọc kênh và chạy future của C. C chờ chỗ trống trước khi yêu cầu hàng tiếp theo từ `RowStream`.
2. Schema nằm trong plan. A dùng `ResponseWriter::start` trước hàng đầu tiên đã kiểm tra, hoặc sau `Ok(0)` cho tập rỗng. Gửi hàng đầu ngay. Các hàng còn lại ghép trong gói tối đa 4.096 byte. Giới hạn cộng dồn là 1.000 hàng và 1 MiB ước tính cho dữ liệu hàng. Bộ đệm của driver và hệ điều hành nằm ngoài con số đó.
3. Chỉ `Ok(n)` từ executor xác nhận đọc xong và commit thành công nếu có giao dịch. Kênh đóng riêng lẻ chưa đủ. A gửi hết hàng trong kênh, kiểm tra số hàng bằng n rồi mới kết thúc thành công. SQLBatch dùng DONE. RPC dùng DONEINPROC, RETURNSTATUS và DONEPROC.
4. Nếu C trả lỗi muộn, A gửi ERROR 50002 cùng DONE hoặc DONEPROC có cờ lỗi khi đường truyền còn đồng bộ rồi đóng. Không gửi lại bất kỳ hàng nào. Client phải bỏ toàn bộ kết quả dở dang.
5. ATTENTION hợp lệ là gói 0x06 rỗng. Khi đang xử lý, A/D dừng future đọc, dùng `cancel_token()` của đúng kết nối với thời hạn gửi 1 giây và trả DONE_ATTN nếu còn ghi được. ACK và giá trị `pg_cancel_sent` không xác nhận riêng rằng PG đã hết truy vấn. D kiểm tra lại bằng `pg_stat_activity`. Đóng phiên sau hủy, mất kết nối hoặc lỗi 50002. Hủy tới sau DONE cũng được xác nhận rồi đóng phiên.
6. PostgreSQL giới hạn 5 giây mỗi statement. Vòng truyền hàng có thời hạn 10 giây, bước ghi kết thúc có thời hạn riêng 10 giây. Khi đang ghi gói TLS bị chặn, ATTENTION phải chờ ghi xong. Nếu hết hạn giữa gói, đóng kết nối và không hứa trả ACK. Chưa hỗ trợ tái dùng phiên sau hủy.

## Mẫu xuyên suốt RPC-01

Client gửi `@minId int` với giá trị `0`. A giải mã lời gọi bằng tên hoặc mã thủ tục tương ứng. B nhận phần statement và bind riêng.

```sql
SELECT TOP (2) [Id], [Name]
FROM [dbo].[Customers]
WHERE [Id] > @minId
ORDER BY [Id] ASC;
```

C cung cấp catalog mẫu `customers-v1` với `Id → customer_id int4 NOT NULL`, `Name → customer_name varchar(50) NULL`, `SortKey → sort_key int4 NULL`. Kiểu logic của Name là `nvarchar(50)`. Kiểm tra giới hạn theo đơn vị mã UTF-16 của SQL Server, không chỉ theo số ký tự PG.

```json
{
  "mappingVersion": "customers-v1",
  "readsCustomers": true,
  "sql": "SELECT customer_id AS \"Id\", customer_name AS \"Name\" FROM public.customers WHERE customer_id > $1::integer ORDER BY customer_id ASC NULLS FIRST LIMIT 2",
  "binds": [{"position": 1, "from": "@minId", "pgType": "int4"}],
  "columns": [
    {"label": "Id", "logical": "int", "physical": "int4", "nullable": false},
    {"label": "Name", "logical": "nvarchar(50)", "physical": "varchar", "nullable": true}
  ]
}
```

C kiểm tra quyền, mappingVersion và schema trả về, sau đó đưa vào kênh các hàng `[1, null]`, `[2, "Huế"]`. A mã hóa NULL đúng kiểu và dữ liệu Unicode. D kiểm tra `GetName`, `GetFieldType`, `IsDBNull`, giá trị và kết thúc result set. Nếu đổi tham số thành NULL vẫn phải có schema dù không có hàng.

## Quy tắc xử lý lỗi

| Mã nội bộ | Hành vi quan sát được |
|---|---|
| LoginDenied | Không tạo phiên sử dụng được, không tiết lộ lý do chi tiết về tài khoản |
| UnsupportedFeature / InvalidParameter | Trả lỗi trước khi chạy statement, không thực thi nửa batch. Có thể tiếp tục nếu phiên còn đồng bộ |
| CatalogChanged / TypeMismatch | Không trả metadata sai. Hủy kết quả, vô hiệu snapshot và đóng phiên nếu cần kết nối lại |
| Cancelled / DeadlineExceeded | Dừng đọc, yêu cầu hủy PG, hoàn tất thủ tục ATTENTION nếu có, đóng phiên bị hủy |
| BackendUnavailable / StreamInterrupted | Trả lỗi nếu kênh còn hợp lệ, nếu không thì đóng. Không phát lại truy vấn đã gửi một phần |

PoC trả lỗi đăng nhập 18456 (state 1, class 14), từ chối truy vấn 50001 và lỗi backend hoặc schema 50002 (state 1, class 16). Lỗi 50001 cho phép thử lệnh tiếp theo. Lỗi 50002 làm đóng phiên. ATTENTION đã thử khi chờ khóa trong SES-01. Không chuyển tiếp thông báo nội bộ có tên máy, SQL thô, giá trị bind hay bí mật.

**Quyền thay đổi.** Bên tạo và các bên tiêu thụ cùng duyệt theo [quy trình tích hợp](coordination.md). Khi thay đổi ngữ nghĩa, phải tăng phiên bản, cập nhật ví dụ và chạy lại ca liên quan. Mã lỗi nội bộ không thay cho mã lỗi SQL Server trên đường truyền.
