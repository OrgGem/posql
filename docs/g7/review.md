# G7 · Đối chiếu review trên PostgreSQL 17.12

**Giữ `f31d5a7` làm mốc lab.** [Bộ 93 đường](results.md) đạt đủ 12 tiêu chí. Thay đổi `ORDER BY` trong bản thử giúp PostgreSQL tránh sắp xếp trên bốn trang của bộ một triệu đơn. Chưa đo ảnh hưởng tới độ trễ đầu cuối. Bản đang dùng giữ nguyên compiler, SQL đối chứng, chỉ mục kiểm thử và số ô cache. [Staging](../g4/acceptance.md) vẫn mở 0/11.

| Nội dung | Kết luận và bàn giao |
|---|---|
| Thứ tự theo khóa chính | Xác nhận khác biệt trong kế hoạch. B và C giữ kết quả để đánh giá ở vòng hiệu năng sau |
| Ngân sách kết nối | A và D cần đánh giá giới hạn riêng cho kết nối ban đầu và phiên đã xác thực trước khi mở cổng ngoài lab |
| Statement theo phiên | Giữ một câu kiểm catalog và tối đa một SELECT. Đo riêng tải đổi nguồn nếu có tác vụ ứng dụng thực tế |
| Luồng hàng | A và C giữ cơ chế mượn metadata và cấp chỗ theo nhóm đã kiểm trên `f31d5a7` |

## Thứ tự theo khóa chính

[Compiler Customers](../../crates/posql-compiler/src/lib.rs) và [compiler Sales](../../crates/posql-compiler/src/sales.rs) chỉ được dùng với các [khóa chính đã xác minh](../../crates/posql-postgres/src/lib.rs). Cả hai khóa đều không nhận NULL. Với hai khóa này, bỏ chỉ định vị trí NULL giữ nguyên thứ tự dữ liệu và cho phép PostgreSQL dùng trực tiếp thứ tự của B-tree mặc định. Customers giữ ASC hoặc DESC theo yêu cầu, Sales vẫn chỉ chấp nhận ASC. Với SortKey có thể NULL, tiếp tục dùng `ASC NULLS FIRST` hoặc `DESC NULLS LAST` theo T-SQL.

Mã nguồn chạy và bộ test ở `e0d6aa4` trùng với `f31d5a7`. Hai bản thử đều xuất phát từ `e0d6aa4`, bổ sung cùng phép kiểm tra một triệu đơn. Bản thử sửa hai vị trí sinh SQL trong compiler, cập nhật 13 kỳ vọng SQL của Customers và một của Sales, đồng bộ SQL của [đối chứng trực tiếp](../../crates/posql-postgres/examples/sales_load.rs), bỏ hai chỉ mục phụ của bài hủy và bước dọn chỉ mục. Các chỉ mục đó chỉ áp dụng cho CAN-06/07. Các bài tải dùng PG tạm riêng.

- Trên [Customers của bản chính](../evidence/g7/f31d5a7/lab-20261224/legacy/lab.json) có Sort ở cả sáu trang. Với bản sửa, cả sáu dùng Index Scan và không có Sort.
- Trên tập L của bài JOIN, bản chính có Sort ở 6/6 trang. Bản sửa chỉ còn một trang có Sort, `middle1000`. Planner vẫn có thể chọn Sort nếu ước tính chi phí thấp hơn. Không yêu cầu mọi trang nhỏ đều phải dùng Index Scan.
- Trên tập lớn, nạp 500.000 khách và 1.000.000 đơn, hai đơn mỗi khách. Đối chiếu năm cột cùng thứ tự trên J1 và J2 sau mã 500.000, cỡ 256 và 1.000. Có 2.512 hàng được so trong bốn trang, tương ứng 2.000 mã đơn khác nhau do chồng lấp. Hai bản đều trả đúng dữ liệu, tái dùng statement khi đổi cỡ và còn 0 phiên sau khi dọn.
- Bộ kiểm tra một triệu đơn dùng `EXPLAIN ANALYZE` trên statement thực đã chuẩn bị, không ép planner. Điều kiện riêng yêu cầu không có Sort trong các cây này. Bản đối chứng ghi kết quả rồi báo không đạt như dự kiến. Bản sửa đạt cả bốn. Không nhập các lượt này vào REG-07 hoặc LOAD-07.
- Bản thử đạt fmt, Clippy, 90 test Rust thường, doc test, 33 test Python, SqlClient smoke, G4, g6_pg và G7 lab đầy đủ gồm g7_pg, CAN-07 và BACK-07. Chưa chạy hai image hoặc chấm 93 đường cho bản sửa. Nếu chọn sửa, cần ghim lại cả SQL đối chứng, mã băm gateway và bộ đo rồi chạy lại trọn lịch.

[Phiên bản và mã băm](../evidence/g7/review-e0d6aa4/manifest.json) · [Một triệu đơn trước](../evidence/g7/review-e0d6aa4/million-before.json) · [Sau](../evidence/g7/review-e0d6aa4/million-after.json) · [L trên bản chính](../evidence/g7/f31d5a7/lab-20261224/lab.json) · [L trên bản thử](../evidence/g7/review-e0d6aa4/trial-lab.json) · [Customers trên bản thử](../evidence/g7/review-e0d6aa4/trial-pages.json)

## Đối chiếu kế hoạch trên PostgreSQL 17.12

Mỗi cặp ghi bản chính → bản thử. Hàng là số hàng đã kiểm tra ở gốc của cả hai cây. Sort gồm mọi nút Sort và Incremental Sort, mỗi nút tính một lần. Hit/read là số khối trúng và đọc vào bộ đệm dùng chung tại gốc. Các số này không đo độ trễ hay số lần đọc đĩa vật lý.

### Mẫu L · 2.501 hàng sau khi nối

| Trang | Hàng | Sort chính → thử | Hit/read chính → thử | Cây chính | Cây thử |
|---|---:|---:|---:|---|---|
| Đầu 256 | 256 | 1 → 0 | 29/0 → 388/0 | Limit(Sort(Hash Join(Seq Scan, Hash(Seq Scan)))) | Limit(Nested Loop(Index Scan, Memoize(Index Scan))) |
| Giữa 256 | 256 | 1 → 0 | 29/0 → 389/0 | Limit(Sort(Hash Join(Seq Scan, Hash(Seq Scan)))) | Limit(Nested Loop(Index Scan, Memoize(Index Scan))) |
| Rỗng 256 | 0 | 1 → 0 | 5/0 → 5/0 | Limit(Sort(Nested Loop(Index Scan, Index Scan))) | Limit(Nested Loop(Index Scan, Index Scan)) |
| Đầu 1000 | 1000 | 1 → 0 | 29/0 → 1510/0 | Limit(Sort(Hash Join(Seq Scan, Hash(Seq Scan)))) | Limit(Nested Loop(Index Scan, Memoize(Index Scan))) |
| Giữa 1000 | 1000 | 1 → 1 | 29/0 → 29/0 | Limit(Sort(Hash Join(Seq Scan, Hash(Seq Scan)))) | Limit(Sort(Hash Join(Seq Scan, Hash(Seq Scan)))) |
| Rỗng 1000 | 0 | 1 → 0 | 5/0 → 5/0 | Limit(Sort(Nested Loop(Index Scan, Index Scan))) | Limit(Nested Loop(Index Scan, Index Scan)) |

Tổng số nút sắp xếp trên các trang chuyển từ **6** sang **1**.

Đã kiểm thêm K1 trả một hàng ở cả hai bản. Tổng trên chỉ tính sáu trang.

### Mẫu riêng · 1.000.000 đơn

| Trang | Hàng | Sort chính → thử | Hit/read chính → thử | Cây chính | Cây thử |
|---|---:|---:|---:|---|---|
| Đầu 256 | 256 | 1 → 0 | 8434/0 → 1029/0 | Limit(Gather Merge(Sort(Hash Join(Seq Scan, Hash(Seq Scan))))) | Limit(Nested Loop(Index Scan, Index Scan)) |
| Giữa 256 | 256 | 1 → 0 | 8434/0 → 1029/0 | Limit(Gather Merge(Sort(Hash Join(Seq Scan, Hash(Seq Scan))))) | Limit(Nested Loop(Index Scan, Index Scan)) |
| Đầu 1000 | 1000 | 1 → 0 | 8434/0 → 4011/0 | Limit(Gather Merge(Sort(Hash Join(Seq Scan, Hash(Seq Scan))))) | Limit(Nested Loop(Index Scan, Index Scan)) |
| Giữa 1000 | 1000 | 1 → 0 | 9189/0 → 4011/0 | Limit(Nested Loop(Gather Merge(Sort(Seq Scan)), Index Scan)) | Limit(Nested Loop(Index Scan, Index Scan)) |

Tổng số nút sắp xếp trên các trang chuyển từ **4** sang **0**.

Trên trang đầu cỡ 1.000, số lượt tìm thấy khối trong bộ đệm giảm từ 8.434 xuống 4.011 ở tập lớn, nhưng tăng từ 29 lên 1.510 ở tập L. Một khối có thể được truy cập nhiều lần. Chỉ đếm số nút Sort chưa đủ để kết luận tốc độ cao hơn trên mọi cỡ dữ liệu.

## Bộ nhớ đệm trên bản chính

Phép đo chẩn đoán riêng với một phiên, ngoài lịch chấm tải.

| Cỡ trang | Lượt | Yêu cầu | Chuẩn bị SELECT | Dùng lại SELECT | Thời gian chuẩn bị trung bình K1 / J1 / J2 đầu tiên (µs) |
|---:|---:|---:|---:|---:|---:|
| 256 | 62 | 744 | 186 | 558 | 252,9 / 265,3 / 265,2 |
| 1000 | 125 | 625 | 375 | 250 | 250,3 / 263,0 / 277,1 |

Mỗi lượt chuẩn bị ba SELECT, sau đó dùng lại J2 đến hết trang rỗng. K1, J1 và J2 dùng cùng nguồn nên thêm ô catalog thứ hai không giảm số lần chuẩn bị trong chuỗi này. Bộ đếm trên chỉ đo SELECT. [Bộ chấm](../../tests/g7_load.py) kiểm đúng ba lần chuẩn bị trên mỗi lượt. [Cache theo phiên](../../crates/posql-postgres/src/prepared.rs) còn so nguồn, phiên bản ánh xạ, OID, SQL và kiểu tham số. Đổi nguồn làm thay câu catalog trong [executor](../../crates/posql-postgres/src/lib.rs). Cần đo riêng nếu một phiên luân phiên hai nguồn.

## Quản lý phiên trước khi mở staging

Đã đối chiếu thiết kế [tiếp nhận phiên](../../crates/posql-server/src/main.rs), [readiness](../../crates/posql-server/src/health.rs) và [kiểm thử sức chứa](../../tests/clients/dotnet/Program.cs). Hiện ngân sách phiên bao gồm cả bước bắt tay. PostgreSQL chỉ mở sau xác thực. Chưa thử lại tình huống làm cạn tài nguyên. Đề xuất tách ngân sách trước đăng nhập khỏi ngân sách phiên đã xác thực, giới hạn thời gian và duy trì tổng trần tài nguyên. Cần thống nhất ý nghĩa của readiness và các bộ đếm sau thay đổi. Client kiểm thử hiện chấp nhận 50002 khi hết sức chứa.

Các mức 32 kết nối hay 3 giây trong review chỉ là gợi ý. Trước khi áp dụng cần đối chiếu tình huống dùng chung địa chỉ mạng, thời gian TLS thực tế và yêu cầu vận hành. Giữ giới hạn nguồn TCP và [phiếu đầu vào](../g4/inputs.md) mở. Không thay đổi chính sách triển khai trong lần này.

## Giới hạn kiểm chứng

[Phiên bản đã chấm](results.md) đã qua kiểm tra chức năng, hai image, hủy, quay lui và đo tải. Số advisory, kết quả rà thông tin nhạy cảm và tổng lượt fuzz trong review bên ngoài chưa được xác minh độc lập. Chưa chạy SQL Server, ứng dụng thật, staging hoặc kiểm kê gói hệ điều hành của image trong lượt này.
