# G8 · Mức đáp ứng yêu cầu ban đầu

**Có thể dùng PoSQL để thử một ứng dụng chỉ đọc có mẫu truy vấn khớp với Customers hoặc Sales.** Chưa có căn cứ để ước tính bao nhiêu phần trăm truy vấn của một ứng dụng khác sẽ chạy đúng. Bộ đo dùng Microsoft.Data.SqlClient 6.1.8 và PostgreSQL 17.12 tạm trên loopback.

## Ba cách đọc kết quả

| Câu hỏi | Bằng chứng | Kết luận |
|---|---|---|
| Đã nối được client MSSQL với PostgreSQL chưa? | 4/4 bước từ nhận TDS, phân tích và dịch T-SQL, thực thi PG đến trả kết quả TDS | Đã chạy xuyên suốt trên SQL được phép với binary và Docker |
| Ứng viên có đạt điều kiện G8 không? | [12/13 tiêu chí lab](results.md), tương đương 92,3% nếu đếm đều. 10/10 nhóm chức năng và vận hành, 2/3 nhóm tải | PERF-08 còn trượt. Giữ G7 làm mốc lab |
| Dùng được cho ứng dụng thật đến đâu? | [0/11 ca staging](../g4/acceptance.md) được nghiệm thu. Chưa có mẫu ứng dụng, schema, quyền và ngân sách vận hành thật | Chưa định lượng được tương thích thực tế. 0/11 biểu thị các ca còn mở |

Ba nhóm lệnh từng nêu trong đề xuất là SELECT, INSERT và UPDATE. Hiện có **một phần của SELECT**. Đếm nhóm có hỗ trợ cho kết quả 1/3, nhưng mỗi nhóm có phạm vi và tần suất khác nhau. Không thể quy đổi trực tiếp thành tỷ lệ tương thích MSSQL.

## Đối chiếu theo khả năng

| Khả năng | Đã kiểm trong lab | Giới hạn cần tính đến |
|---|---|---|
| Dịch vụ độc lập trước PostgreSQL | Rust, Docker, cổng TDS 1433 cấu hình được. PostgreSQL dùng driver chuẩn, không cần extension riêng | Mỗi phiên dùng một kết nối PG. Chưa có triển khai nhiều bản sao hoặc ghi nhận lưu lượng thật |
| Client | Microsoft.Data.SqlClient, SQL Authentication, PRELOGIN, TLS, LOGIN7, SQLBatch và RPC `sp_executesql` có tham số int | Chưa chứng minh cho JDBC, ODBC, DBeaver hay SSMS. Chưa hỗ trợ MARS hoặc pooling |
| [Customers mặc định](../g6/workload.md) | TOP hằng và tham số, bind NULL, lọc khoảng, SortKey, thứ tự và phân trang theo Id | Ánh xạ tĩnh `dbo.Customers`. Tối đa 32 cột, 1.000 hàng, 1 MiB ước tính mỗi phản hồi |
| [Sales tùy chọn](../g7/workload.md) | `@@VERSION`, `DB_NAME()`, `SET NOCOUNT`, mẫu INNER JOIN Customers–Orders, COUNT, ISNULL và BIT | Chỉ các mẫu được mô tả. Chưa có trình dịch T-SQL tổng quát hay catalog tương thích công cụ quản trị |
| Kết quả và phiên | Metadata, hàng, Unicode, NULL, DONE, lỗi, ATTENTION, kiểm quyền và TLS hai chặng | Chưa đối chiếu SQL Server thật. Mỗi trang là một giao dịch đọc riêng, dữ liệu có thể đổi giữa hai trang |
| Ghi và giao dịch | Từ chối ngoài danh sách cho phép, role PG chỉ đọc | Chưa có INSERT, UPDATE, DELETE, DDL, transaction phía client hay thủ tục nghiệp vụ |
| Vận hành | [Giới hạn trước xác thực](admission.md), kiểm tra sẵn sàng, metrics, SIGTERM và quay lui | NAT dùng chung hạn mức theo IP. Còn ba cặp đo nhỏ vượt ngưỡng. [Đầu vào thực tế](../g4/inputs.md) tiếp tục để mở |

## Đo độ phủ cho ứng dụng thật khi có dữ liệu

1. Q-01 ghi các luồng nghiệp vụ đã ẩn danh, driver, truy vấn khởi tạo, lệnh bắt buộc và tần suất. Ghi lỗi dự kiến, metadata, kiểu, giá trị, thứ tự, giao dịch và trạng thái phiên. Dùng kết quả chuẩn đã được chủ ứng dụng duyệt.
2. Q-03 chốt mapping và đặc quyền tối thiểu. Kiểm cả ca sai quyền, NULL, quy tắc so sánh, đồng thời và độ mới giữa các trang.
3. Báo hai tỷ lệ riêng. Độ phủ nghiệp vụ bằng số luồng vượt qua **mọi bước bắt buộc** chia tổng luồng. Độ phủ theo lưu lượng bằng tổng tần suất các luồng đạt chia tổng tần suất. Giữ các luồng chưa chạy trong mẫu số và ghi lượng chưa biết. Công bố riêng luồng quan trọng còn thiếu dù tần suất thấp.
4. Q-04 chốt SLA về độ trễ, thông lượng và tài nguyên theo ứng dụng. Dùng [ma trận staging](../g4/acceptance.md) để quyết định có thể cấp lưu lượng. Chưa thực hiện bước này.

## Review độc lập

[Nhánh review](https://github.com/OrgGem/posql/tree/review/g8-order-admission) có [mã đã đo](https://github.com/OrgGem/posql/commit/b5d09333349d1d09e833607ef3f2cfa738d90a37) và hồ sơ riêng. Xem [bàn giao từng luồng](../status.md#bàn-giao-g8) để khoanh vùng. Từ repo đã clone, có thể kiểm báo cáo mà không tải SQL Server.

```bash
git fetch origin review/g8-order-admission
git worktree add --detach ../posql-review-g8 FETCH_HEAD
cd ../posql-review-g8
git diff --stat f8a4a66 b5d0933
out=docs/evidence/g8/b5d0933/lab-20261224
python3 tests/g8_verify.py "$out" --perf "$out/perf/customers" "$out/perf/sales" "$out/perf/million"
```

Bộ chấm in ba quyết định và thoát mã 1 khi PERF-08 không đạt. [Quy trình đo lại](benchmark.md) yêu cầu checkout sạch tại SHA đã đo. Không đưa bộ thử MSSQL Rust riêng vào Git, workflow hay bằng chứng.
