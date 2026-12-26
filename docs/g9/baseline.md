# G9.0 · Kiểm tra client trước khi đổi compiler

**Cả 5 câu LINQ đều bị từ chối trên hai cấu hình.** Ba câu EF Core gửi trực tiếp và hai câu Dapper viết tay chạy được. Cùng driver .NET và cùng database, đổi cách sinh câu lệnh đã làm thay đổi kết quả. Đường kết nối TDS hoạt động với SqlClient cho các mẫu cũ. Còn thiếu khả năng xử lý SQL và tham số do ứng dụng tạo.

[Báo cáo theo từng lệnh](../evidence/g9/44854f0/clients.json) · [Ứng dụng thử](../../tests/clients/orm) · [Kế hoạch G9](../g9.md) · [Kiểu và chức năng cần kiểm](coverage.md)

**Cập nhật G9.1.** [Bộ kiểm sau thay đổi](results.md) chạy R01–R03 trên hồ sơ riêng. Hai hồ sơ cũ đã được kiểm lại để so với kết quả dưới đây.

## Kết quả ngày 25-12-2026

Các phép thử chạy với Rust gateway `44854f07dbeec45c578963f447be90aae2b1e4a6`, PostgreSQL 17.12 tạm thời và [10 khách hàng tổng hợp](../../tests/g5_load.py) có sẵn. Dùng TLS xác minh chứng chỉ, tắt MARS và pooling. Mỗi hồ sơ chạy cùng bộ câu lệnh trên Customers. Chưa thử JOIN, DML, migration, ánh xạ cả thực thể, bảng ngoài catalog cũ, đối chứng SQL Server hoặc ứng dụng thật.

| Cách gọi | customers-v1 | sales-v2 | Kết quả quan sát |
|---|---:|---:|---|
| EF Core LINQ | 0/5 | 0/5 | Cả năm câu trả 50001 |
| EF Core `SqlQueryRaw<int>` | 3/3 | 3/3 | Hằng, trang ba hàng, khóa có bind int |
| Dapper `QueryAsync<int>` | 2/2 | 2/2 | Trang và khóa có bind int |
| Tedious từ lúc kết nối đến khi nhận xong kết quả | 0/2 | 0/2 | Cả hai phiên báo 50001 ở bước khởi tạo |
| Riêng câu đọc của hai phiên Tedious trên | 1/2 | 1/2 | Batch nhận đúng 1, 2, 3. RPC tham số int báo thêm 50001 |

Dòng cuối giúp định vị lỗi, không tính thành ca mới. Mỗi hồ sơ ghi nhận 5 truy vấn bắt đầu và 5 từ chối ở nhóm .NET. Tedious có 1 bắt đầu và 3 từ chối, gồm 2 ở khởi tạo và 1 ở RPC. Bốn lượt chạy đều về 0 kết nối ứng dụng trên PG. Không có lỗi TLS, login hoặc I/O phiên trong các lượt này. Không quy đổi số liệu thành tỷ lệ thay thế SQL Server hoặc chấm điểm bộ R01–R06 chưa triển khai.

**Đã tái hiện với bộ thử trong repo.** Dựng lại ứng dụng thử từ hai tệp khóa phụ thuộc tại `efb9296`, giữ nguyên binary Rust của `44854f0`. [Báo cáo lần hai](../evidence/g9/efb9296/clients.json) khớp toàn bộ kết quả, kiểu tham số, lệnh, trạng thái khởi tạo và bộ đếm trên cả hai cấu hình. Trường `revision` ghi checkout chạy bộ thử. Xác minh gateway thực bằng `sha256.gateway` và [manifest G8.1](../evidence/g8.1/44854f0/lab-20261225/manifest.json) ở trường `sha256.g8`.

## Tách lỗi theo giao diện Rust

1. **A · TDS.** Tedious 18.6.1 gửi các lệnh SET khi khởi tạo. Hai lần đều có sự kiện lỗi trước khi callback kết nối trả thành công. Giữ bước khởi tạo thật. Xác định ngữ nghĩa từng SET trước khi hỗ trợ. Với `execSql`, driver dùng `@statement` trong khi [bộ đọc RPC](../../crates/posql-tds/src/rpc.rs) nhận đối số vị trí hoặc `stmt` có thể kèm `@`. Viết test byte và thử lại đầu cuối để tách nguyên nhân. Một mã 50001 chưa xác định được mọi lỗi phía sau.
2. **B · Compiler.** Cả năm lệnh LINQ đều có `FROM [dbo].[Customers] AS [c]`. [Nhánh Customers](../../crates/posql-compiler/src/lib.rs) hiện yêu cầu bảng không có bí danh. Tách test cho cột có định danh, TOP có bind, OFFSET/FETCH và COUNT một bảng. Không thêm ngoại lệ cho riêng chữ `c`.
3. **A/B/C · Kiểu.** Một lệnh lọc theo Name gửi tham số String. RPC hiện chỉ nhận giá trị int hoặc NULL của int. Kiểm thống nhất khai báo, kiểu wire, bind PG và ngữ nghĩa so sánh, kể cả chuỗi Unicode. Lỗi có thể xảy ra trước khi compiler nhận SQL.
4. **D · Nghiệm thu.** Bắt lệnh do provider sinh tại `DbCommandInterceptor` trên dữ liệu tổng hợp. Dùng các ca này để định vị, sau đó bổ sung kiểm metadata, NULL, tên cột, thứ tự và dựng đối tượng theo R01–R06. Khóa dữ liệu kỳ vọng độc lập với SQL do gateway phát ra.

Ví dụ LINQ lọc khóa tạo lệnh sau.

```sql
SELECT [c].[Id]
FROM [dbo].[Customers] AS [c]
WHERE [c].[Id] = @id
```

Trên cùng dữ liệu, câu `SELECT Id AS [Value] FROM dbo.Customers WHERE Id = @id` gửi trực tiếp qua EF Core và Dapper trả đúng khóa. Khi kiểm compiler mới phải giữ nguyên câu do LINQ tạo.

## Chạy lại trên máy lab

Gateway chỉ cần Rust để biên dịch. Các bước còn lại dành riêng cho **client thử ngoài tiến trình**. Dùng Docker cho PG tạm, Python theo [lab G8.1](../g8.1/runbook.md), .NET SDK 10.0.405, EF Core SQL Server 10.0.6, Dapper 2.1.66, SqlClient 6.1.8, Node v24.22.3 và Tedious 18.6.1. Từ gốc repo có bộ thử, chạy trên máy lab không trỏ đến dữ liệu vận hành.

```bash
cargo build --locked --release --bin posql-server
(
  cd tests/clients/orm/efcore
  dotnet restore --locked-mode
  dotnet build --no-restore -c Release
)
(
  cd tests/clients/orm/tedious
  npm ci --ignore-scripts --no-audit --no-fund
)
report_dir=$(mktemp -d)
python3 tests/clients/orm/run.py --out "$report_dir/clients.json"
```

Chương trình xuất báo cáo chẩn đoán. Mã thoát 0 cho biết thu đủ mẫu và các kết quả đã nhận khớp dữ liệu kỳ vọng. Phải kiểm `matched` từng ca để biết ứng dụng có hoạt động hay không. Với Tedious, cần cả `startupErrors` rỗng và `queryMatched` đúng. Thử lại nếu mã băm thay đổi trong lúc chạy. Không chạy đồng thời với build.

Lần đo ban đầu dùng bộ thử ngoài cây mã nguồn để giữ SHA gateway sạch. Một lượt trùng lúc xây lại binary đã bị loại. Tệp đã lưu dùng cùng binary trong cả lượt. Khi chạy bằng checkout chứa tài liệu và bộ thử, SHA checkout và mã băm DLL mới có thể khác. Tệp chỉ ghi câu lệnh mẫu, kiểu tham số và kết quả kiểm, không lưu giá trị bind hay thông tin kết nối.
