# ADR 0001 · Thử nghiệm gateway TDS chỉ đọc

**Đã chọn Rust cho PoC** · 21-12-2026 · Chủ dự án đã chọn công nghệ. Việc thí điểm cần thêm bằng chứng tương thích. Đã đánh giá lại tại G1 và G3 theo [kế hoạch](../plan.md).

## Quyết định cho PoC

Ứng dụng hiện có phải tiếp tục dùng driver SQL Server trong khi dữ liệu nằm trên PostgreSQL tiêu chuẩn. Chọn một tiến trình Rust độc lập trên Tokio, biên dịch một tập T-SQL giới hạn bằng sqlparser và thực thi bằng tokio-postgres. Triển khai container là mục tiêu sau PoC. Ưu tiên chứng minh đường truyền qua driver thật trước khi mở rộng thư viện hàm.

**Đánh giá sau G3.** Tiếp tục dùng Rust cho gateway chỉ đọc trong lab. [Kết quả thực nghiệm](../acceptance.md) đủ để kiểm tra một tập tác vụ ứng dụng cụ thể khi có mẫu đã ẩn dữ liệu. Chưa duyệt thí điểm thực tế. Việc mở rộng phụ thuộc vào mức bao phủ truy vấn nghiệp vụ và chi phí vận hành.

## Ước lượng khả thi theo năng lực

| Năng lực | Nhận định | Điều kiện làm thay đổi quyết định |
|---|---|---|
| Đọc bảng PostgreSQL có mapping tường minh | Khả thi cao | Tên mơ hồ, schema thay đổi liên tục hoặc đòi quyền vượt vai trò đọc |
| TLS, LOGIN7, SQLBatch qua một SqlClient | Khả thi có điều kiện | PoC đạt handshake, SQLBatch phân mảnh và lỗi đăng nhập với SqlClient 6.1.8. Chưa chứng minh cho driver khác |
| Truy vấn có tham số qua RPC | Khả thi có điều kiện | Driver phát loại RPC chưa hỗ trợ hoặc suy ra kiểu khác với ứng dụng |
| Tương thích dữ liệu, metadata và trạng thái phiên | Rủi ro cao | Collation, ngày giờ, decimal, pooling hoặc SET ảnh hưởng hành vi thực |
| Thay SQL Server cho mọi ứng dụng, ORM và SSMS | Chưa đủ cơ sở | Phụ thuộc catalog, stored procedure, MARS, Windows Auth, giao dịch và tính năng riêng của engine |

Đã có số liệu tải tổng hợp. Chưa có danh sách SQL hay tải thực tế của ứng dụng. Trước khi thí điểm, D cần lấy các mẫu đã loại bỏ thông tin nhạy cảm, chia theo **tác vụ nghiệp vụ** và đánh dấu bắt buộc. Một câu lệnh chưa hỗ trợ trên đường chạy bắt buộc có thể làm hỏng cả tác vụ dù phần lớn câu khác đã qua.

## So sánh cùng tiêu chí

| Phương án | Driver SQL Server | Giữ cụm PG có sẵn | Chi phí chính và lý do chọn |
|---|---|---|---|
| Gateway PoSQL | Có, trong phạm vi đã thử | Có, cần cấp quyền và mapping | Chủ động kiểm soát schema và vận hành. Phải duy trì TDS, kiểu, lỗi và hành vi SQL |
| Babelfish + postgres_fdw | Có qua Babelfish | Có thêm một instance trung gian | Thử song song nếu vướng protocol. Cần kiểm chứng foreign table qua TDS, pushdown, catalog, giao dịch và phiên bản cụ thể |
| Đổi ứng dụng sang Npgsql hoặc API | Phải sửa phía gọi | Có | Ưu tiên nếu đổi được driver với chi phí thấp hơn duy trì gateway |
| PgBouncer trước PG | Driver phải nói giao thức PostgreSQL | Có | Chỉ giải quyết quản lý kết nối, không nhận TDS |

## Cơ sở chọn công nghệ

- [sqlparser](https://github.com/apache/datafusion-sqlparser-rs) dùng MsSqlDialect để tạo AST. Việc suy luận kiểu, kiểm tra quyền và sinh SQL PostgreSQL thuộc về PoSQL. Phải kiểm chứng từng cú pháp vì mức bao phủ T-SQL khác ScriptDom.
- [mssql-mock-tds](https://github.com/microsoft/mssql-rs/tree/main/mssql-mock-tds) của Microsoft dùng giấy phép MIT. Chỉ tham khảo để kiểm thử protocol. Mock trả dữ liệu cấu hình sẵn và không xác thực tài khoản thực. PoSQL cần tự kiểm tra đăng nhập và thực thi trên PG.
- [MS-TDS](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-tds/) là đặc tả giao thức. [SqlClient và chứng chỉ](https://learn.microsoft.com/en-us/sql/connect/ado-net/encryption-and-certificate-validation) cùng [pooling](https://learn.microsoft.com/en-us/sql/connect/ado-net/sql-server-connection-pooling) là hai điểm buộc phải thử với client thật.
- [tokio-postgres](https://docs.rs/tokio-postgres/) hỗ trợ tham số theo vị trí và đọc kết quả theo luồng. Một phiên trên một kết nối giúp giữ trạng thái dễ hiểu, đồng thời đặt trần số client bằng ngân sách kết nối PostgreSQL.

## Lịch sử thay đổi

Đề xuất đầu tiên dùng .NET, ScriptDom và Npgsql. Sau khi chủ dự án chọn Rust, chuyển gateway sang Cargo workspace để kiểm soát bộ đệm, vòng đời kết nối và cách đóng gói binary. Phần C# còn lại là ứng dụng kiểm thử Microsoft.Data.SqlClient. Chưa có số đo so sánh hiệu năng hai runtime. Chấp nhận chi phí phát triển bộ dịch và TDS server cho phạm vi giới hạn.

## Hệ quả và phương án dừng

Không cam kết chỉ thay địa chỉ máy chủ. Thí điểm có thể yêu cầu cài CA tin cậy, tắt pooling và MARS, chọn SQL Authentication và giới hạn câu truy vấn. Nếu ứng dụng bắt buộc đăng nhập Windows, ghi dữ liệu, dùng stored procedure hay không cho đổi thiết lập kết nối, phải định giá lại trước khi coi đây là ứng dụng thí điểm.

Nếu G1 không đạt sau thời hạn đã chốt, ngừng mở rộng compiler. So sánh lại hai phương án thay thế trên cùng bộ dữ liệu và cùng tác vụ. Nếu đạt G3, lập ADR riêng trước khi cho phép ghi hoặc thay đổi mô hình gắn kết nối. Không tự động chuyển tiếp truy vấn chưa hỗ trợ sang một hệ khác.
