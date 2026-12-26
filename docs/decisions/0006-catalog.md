# ADR 0006 · Catalog ánh xạ theo vai trò

**Đề xuất ngày 25-12-2026 cho [G9](../g9.md) và các mốc sau.** [ADR 0007](0007-resolved-plan.md) dùng catalog để phân giải tên và kiểu. [Hợp đồng hiện hành](../contracts.md) tiếp tục áp dụng đến khi nghiệm thu từng thay đổi.

## Phần đã áp dụng trong G9.1

Ngày 26-12-2026, G9.1 áp dụng một snapshot khởi động bất biến cho `catalog-v1`. Xem [cấu hình và điều kiện thực thi](../g9/runbook.md). Một tiến trình chỉ có một phiên bản đã duyệt. Dùng SHA-256 của mô hình chuẩn làm định danh trong kế hoạch và khóa statement. Báo cáo lab ghi riêng SHA-256 theo byte tệp để đối chiếu hiện vật.

Giữ `customers-v1` và `sales-v2` trên đường compiler cũ để duy trì hành vi và SQL đã kiểm. Không chuyển hai hồ sơ này thành TOML nhúng trong G9.1. Nạp nóng, kiểm tương thích với phiên bản trước, lưu lịch sử ID và epoch tăng dần thuộc G9.2. Quyền SELECT cấp bảng là cần thiết cho LOCK TABLE ONLY trong PG 17.12. Các cột không ánh xạ vẫn bị chặn khi phân giải tên. Quyền UPDATE trên cột ẩn cũng làm kiểm chứng thất bại.

## Nguồn sự thật và phạm vi

B quản lý crate `posql-catalog` thuần Rust, đọc mô hình từ cấu hình có phiên bản do người vận hành duyệt. C quản lý truy vấn kiểm chứng trong `posql-postgres`. A nạp tệp và gắn danh tính đã xác thực với đúng database, hồ sơ, vai trò PG và tập quyền logic. D giữ mẫu đối chiếu độc lập.

Cấu hình quyết định đối tượng nào được phép dùng. C chỉ tra `pg_catalog` cho các đối tượng đã khai báo trên đúng backend, bằng quyền thực thi thực tế. Tạo thêm bảng hoặc cấp thêm quyền trong PG không tự mở rộng API. Công cụ dò schema sau này chỉ được xuất bản nháp để duyệt. Phản hồi metadata cho client cũng phải lọc theo quyền như khi phân giải truy vấn.

Ví dụ TOML đề xuất cho một vai trò chỉ đọc, không chứa thông tin kết nối.

```toml
format = 1
profile = "catalog-v1"
database = { id = 1, name = "Sales" }
role = { id = 2, postgres = "posql_reader" }

[[tables]]
id = 10
logical = ["dbo", "Customers"]
physical = ["public", "customers"]
primary_key = [101]
permissions = ["select"]
columns = [
  { id = 101, name = "Id", column = "customer_id", pg = "int4", tds = "int", nullable = false },
  { id = 102, name = "Name", column = "customer_name", pg = "varchar(50)", tds = "nvarchar(50)", nullable = true, collation = "pg_catalog.default", text_ops = "project" },
  { id = 103, name = "SortKey", column = "sort_key", pg = "int4", tds = "int", nullable = true }
]
```

`DatabaseId`, `RoleId`, `TableId` và `ColumnId` ổn định qua đổi tên có duyệt. Không tái cấp ID đã xóa. OID PG chỉ nhận diện đối tượng tại lần kiểm. Tên logic so khớp không phân biệt hoa thường ASCII theo phạm vi cha, từ chối tên mơ hồ, trùng sau chuẩn hóa hoặc ngoài bộ ký tự hỗ trợ. Tên vật lý giữ nguyên chữ hoa thường, kiểm độ dài và trích dẫn từng thành phần khi phát SQL. Cấm đoạn SQL tự do và phân giải theo `search_path`.

Chỉ cho phép thao tác nằm trong cả quyền logic lẫn quyền PG. Kiểm mọi tham chiếu kể cả cột trong JOIN, WHERE và ORDER BY. Client không được chọn vai trò PG. Với Name, xác minh collation PG và giới hạn 50 đơn vị UTF-16 khi trả dữ liệu. Chỉ mở so sánh, sắp xếp hay LIKE sau khi có quy tắc đối chiếu riêng về hoa thường, dấu và khoảng trắng cuối.

## Phương án và đánh đổi

Giữ enum hiện tại giúp kiểm soát hai ánh xạ nhỏ nhưng cần sửa mã cho từng bảng. Tự xuất mọi bảng nhìn thấy từ PostgreSQL đơn giản hóa cấu hình nhưng làm thay đổi phạm vi phục vụ khi schema hoặc quyền đổi. Chọn cấu hình duyệt trước kết hợp xác minh bằng PG. Lợi ích là bổ sung bảng không cần build lại và giữ ranh giới công bố rõ ràng. Chi phí gồm kiểm cấu hình, đọc metadata và điều phối phiên khi phát hành. B và C đo riêng chi phí này sau khi các ca quyền và dữ liệu đã đạt.

## Phát hành và thay thế

1. G9.1 nạp lúc khởi động. B kiểm cấu trúc, ID, kiểu, khóa và quyền. Từ G9.2 kiểm thêm tính tương thích với bản trước. Tính `CatalogDigest` trên biểu diễn chuẩn gồm cả chính sách, không phụ thuộc thứ tự khai báo không mang nghĩa.
2. C dùng kết nối riêng cho mỗi vai trò, kiểm toàn bộ ánh xạ liên quan trong giao dịch chỉ đọc có thời hạn. Chỉ sau khi mọi lần kiểm và COMMIT thành công, A công bố một `Arc<CatalogSnapshot>` bất biến với `CatalogEpoch` tăng đơn điệu trong tiến trình. Chưa có bản hợp lệ thì không nhận phiên.
3. Từ G9.2, khi nạp nóng, tuần tự hóa các lần nạp, đổi con trỏ một lần cho toàn bộ cấu hình. Không giữ khóa công bố trong lúc chờ PG. Mỗi phiên ghim một bản từ đăng nhập. Plan giữ đúng bản đó. Ngừng nhận yêu cầu mới trên phiên cũ sau khi đổi, cho yêu cầu đang chạy kết thúc có thời hạn rồi đóng phiên. Khi có giao dịch nhiều lệnh, giữ cùng bản tới COMMIT hoặc ROLLBACK. Hết hạn hoặc thu hồi quyền khẩn cấp thì hủy, rollback và đóng kết nối.
4. Nạp lỗi hoặc giao dịch kiểm bị hủy thì rollback, bỏ bản ứng viên, ghi nguyên nhân đã lọc. Bản cũ chỉ tiếp tục phục vụ khi còn hợp lệ. Nếu mất quyền hoặc schema sai, chặn đường liên quan và báo chưa sẵn sàng. Quay lui cũng phải kiểm lại và cấp epoch mới.

Việc đổi bản chỉ nguyên tử trong một tiến trình. DDL chạy riêng ngoài gateway. Với thay đổi không tương thích, ngừng nhận phiên, chờ dọn giao dịch, áp migration, xác minh sau COMMIT rồi mở lại từng bản sao. Nếu migration bị hủy, kiểm lại bản cũ. Nếu DDL đã commit mà cấu hình mới lỗi, giữ đóng đến khi sửa hoặc hoàn tác schema và kiểm lại.

## Kiểm khi thực thi

Mỗi lần đọc, C mở giao dịch chỉ đọc, loại bảng lặp và khóa `ONLY` theo thứ tự byte tăng dần của cặp tên vật lý schema và bảng bằng `ACCESS SHARE`. Dùng cùng thứ tự khi kiểm bản ứng viên. Dưới khóa, tra lại OID theo tên, loại bảng, khóa chính, cột, kiểu, độ dài, NULL, collation, vai trò hiệu lực, quyền database, schema, bảng và cột. Từ chối quyền vượt chính sách kể cả qua vai trò kế thừa, quyền chủ sở hữu hoặc RLS chưa hỗ trợ. PG vẫn kiểm quyền khi chạy lệnh.

Khóa tái sử dụng statement gồm kết nối, epoch, vai trò, ID nguồn, OID theo thứ tự, SQL và kiểu bind. OID đổi thì bỏ statement cũ, chỉ chuẩn bị lại sau khi kiểm đạt. Không lưu quyết định cấp quyền qua các yêu cầu. Sai ánh xạ logic trả 50001 trước PG. Sai kiểm chứng khi chạy trả 50002, rollback, bỏ statement và đóng phiên. Khi hủy, nếu không xác nhận được rollback thì loại kết nối.

## Chuyển đổi và nghiệm thu

Giữ `customers-v1` mặc định, `sales-v2` bật riêng. Khi cân nhắc việc chuyển hai hồ sơ thành cấu hình nhúng, phải kiểm tương đương trước khi thay thế đường hiện hành. D đối chiếu truy vấn cũ về quyền, kết quả, metadata, bind, giới hạn hàng và lỗi. Giữ nguyên từng byte SQL của hồ sơ cũ khi chuyển đổi. Chỉ dùng tên vật lý không ngoặc cho các hằng đã duyệt của hai hồ sơ nhúng.

Chặn phát hành nếu có truy cập chéo vai trò, bảng mới tự hiện, dùng lại statement sai OID hoặc còn giao dịch treo. Thử hai thứ tự JOIN đảo nhau, đổi kiểu, đổi collation, thu hồi quyền, tạo lại bảng cùng tên và hủy migration. Trước khi bật nạp nóng, thử nạp lỗi và đổi bản đồng thời với truy vấn dài. Mỗi kết quả phải thuộc đúng một epoch.
