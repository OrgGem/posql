# Kế hoạch triển khai và nghiệm thu

**Giới hạn tài liệu** — Đây là mục lục các mốc. Khi review một kế hoạch, chỉ xét thay đổi của mốc đang làm theo [khối giới hạn ở đầu kế hoạch](g9.5.md#giới-hạn-kế-hoạch-và-review). Từ G9.2, dùng [mẫu chung](branch-review.md#mẫu-đầu-kế-hoạch) và đăng ký cả nhánh kế hoạch lẫn nhánh code trước khi tách luồng.

**[G9.5 · Truy vấn lồng và bảng thứ bảy](g9.5.md)** đang lập kế hoạch. [Bốn luồng và lịch ghép](g9.5.md#trình-tự-ghép) · [ADR 0011](decisions/0011-g95.md) · [Kiểm dữ liệu](g9.5/fixture.md) · [Điều kiện nghiệm thu](g9.5/acceptance.md) · [BENCH-95](g9.5/performance.md) · [Sổ nhánh](status.md#đồng-bộ-review-g95).

**[G9.4 · Bốn luồng Rust](g9.4.md)** đã ghép tại `4183949`. [Nghiệm thu chức năng](g9.4/results.md) gồm 78 tổ hợp, 324 biến thể qua ba client, 53 bước hồi quy và hai image trên bốn format. [Hồ sơ BENCH-94](g9.4/results.md#bench-94) được đánh giá riêng. Tiếp tục hoãn 207 đường PERF-08 và để mở staging.

**[G9.3 · Kế hoạch bốn luồng Rust](g9.3.md).** [Bản ghép Rust](g9.3/results.md) đạt 42/42 tổ hợp và 180/180 biến thể trên ba client. Xem [ADR 0009](decisions/0009-g93.md), [các ca R07–R14](g9.3/cases.json), [tiêu chí](g9.3/acceptance.md) và [bàn giao từng luồng](status.md#bàn-giao-g93). Hoãn PERF-08 và giữ staging mở 0/11.

**[G9.2 · Bốn luồng Rust](g9.2.md).** [Bản ghép](g9.2/results.md) đã kiểm 18/18 tổ hợp và 84/84 biến thể cho đọc, lọc tên, đếm và JOIN hai bảng. [Kiểm nạp lại catalog và quay lui](g9.2/runbook.md) có tiêu chí riêng. Hoãn PERF-08, staging mở 0/11.

**[G9.1 · Đã kiểm ứng dụng](g9/results.md).** Mốc đọc đầu tiên của [kế hoạch G9](g9.md) đạt trong lab qua EF Core LINQ, Dapper và Tedious trên PostgreSQL có sẵn. Theo [hướng G9–G15](roadmap.md), tiếp tục tập trung vào compiler Rust, kiểu và hành vi ứng dụng, giữ hoãn PERF-08.

**[G8.1 · Chốt chức năng](g8.1/results.md).** Bốn luồng đã ghép và xử lý thêm hai mục review trên `44854f0`. Đã kiểm khối chức năng của 15 mã. [19 tiêu chí](g8.1/acceptance.md) vẫn được giữ để tham chiếu khi mở lại lịch chấm. [Bàn giao](status.md#bàn-giao-g81). Giữ G7 trong lab và staging mở 0/11.

**[G8 · 12/13 tiêu chí lab](g8/results.md).** Bốn luồng đã triển khai [16 đầu việc](g8.md), xác minh [thứ tự theo khóa](g8/order-by.md) và [tiếp nhận kết nối](g8/admission.md), chạy đủ [207 đường đo](g8/benchmark.md) trên `b5d0933`. [Bàn giao](status.md#bàn-giao-g8) giữ đối chứng G7. PERF-08 và 11 ca staging vẫn mở.

**G7 · Đạt 12/12 tiêu chí lab trên `f31d5a7`.** Bốn luồng đã ghép lệnh phiên SqlClient, đọc và đếm đơn hàng trên PostgreSQL 17. Xem [kế hoạch](g7.md), [kết quả](g7/results.md), [mẫu chung](g7/workload.md), [12 tiêu chí](g7/acceptance.md), [phép đo](g7/benchmark.md) và [bàn giao](status.md). Giữ nguyên 0/11 ca staging.

**Giai đoạn đã nghiệm thu trong lab.** [Kế hoạch G6](g6.md) phân 12 đầu việc trong bốn tuần dự kiến để duyệt Customers theo Id. [Mẫu hai trang](g6/workload.md) và [10 tiêu chí](g6/acceptance.md) dùng [G5](g5/results.md) làm đối chứng và điểm quay lui. Đã ghép G6 tại `22b6e86`. [Kết quả từng mã](g6/results.md) và [hướng dẫn chạy lại](g6/benchmark.md) chỉ áp dụng trong lab. Staging vẫn mở.

**Các mốc trước.** [G5](g5.md) đã tối ưu truy vấn nhiều hàng trong lab. A4, B4, C4 và D4 đã ghép trên Customers. Đối chiếu [kế hoạch G4](g4.md) với [kết quả lab](g4/results.md). Xem [phiếu đầu vào](g4/inputs.md) và [ma trận 11 ca](g4/acceptance.md) trước khi chuẩn bị staging.

## Dự toán G0–G3

**Mục tiêu 8 tuần** là quyết định có thể thí điểm với một ứng dụng chỉ đọc hay không. Giả định có bốn đầu mối A–D làm song song, một người hiểu nghiệp vụ và một môi trường PG tách biệt. Đây là ước lượng ban đầu, chưa phải lịch phát hành. Nếu chỉ có một người, làm lần lượt theo phụ thuộc và đo lại tốc độ sau G1.

**Kết quả 21-12-2026.** G0–G3 đã hoàn thành phần kỹ thuật trong lab trên dữ liệu Customers. Đã chạy lại G1 và G2, kiểm tra hủy, truyền hàng, thay đổi schema và đo tải. Hai cấu hình gateway cục bộ đã được dùng để diễn tập quay lui. Tạm dừng ở phạm vi lab đến khi xác nhận Q-01, Q-03 và Q-04. Xem [bảng điều phối](status.md) và [bằng chứng](acceptance.md). Lịch dưới đây giữ nguyên dự toán ban đầu.

## PoC Rust trong G0 và G1

Dự kiến 5–10 ngày làm việc cho phép thử kỹ thuật đầu tiên trong kế hoạch 8 tuần. Các bước có thể thực hiện song song. Bước P4 cần cả kết nối, compiler và backend. Không tải SQL Server trong đợt này.

| Bước | Phụ trách | Bằng chứng để đánh giá |
|---|---|---|
| P0 · Cargo workspace | D0 | Năm crate biên dịch cùng nhau, ghi nhận phiên bản Rust, chạy `cargo test --workspace --locked` |
| P1 · TDS | A0, A1, D0 | Rà soát `mssql-mock-tds` của Microsoft để tham khảo. Dùng SqlClient kiểm tra kết nối TDS 7.4 với TLS và LOGIN7 trên gateway thử nghiệm |
| P2 · T-SQL | B0, B1 | Kiểm thử độc lập AST, ánh xạ tên, thứ tự cột và trường hợp phải từ chối |
| P3 · PostgreSQL | C0, C1 | Thực thi kế hoạch có tham số trên dữ liệu PG tạm với vai trò đọc. Xác nhận kết quả và kiểu vật lý |
| P4 · Ghép hệ thống | A1, B1, C1, D1 | SqlClient đọc dữ liệu PG qua Rust. Đổi dữ liệu bằng kết nối thứ hai rồi đọc lại để loại trừ phản hồi cố định |
| P5 · Kiểu trả về | A1, B1, C1, D1 | Kiểm tra tên, thứ tự, kiểu, Unicode, NULL và metadata khi không có hàng |
| P6 · Quyết định | D1 với A/B/C | Ghi kết quả từng bước, giới hạn của giao thức và chi phí còn lại vào [bảng điều phối](status.md). Đánh giá lại G1 trước khi mở rộng |

D đã nghiệm thu riêng các ca lỗi và đường truyền thật bằng SqlClient cho G1 và G2. Các trường hợp từ chối đúng nằm trong ma trận nghiệm thu.

## Việc cần làm trong năm ngày đầu

| Ngày | Người dẫn | Kết quả phải chia sẻ |
|---|---|---|
| 1 | D + chủ ứng dụng | Chọn một tác vụ đọc quan trọng, lấy phiên bản driver, kiểu đăng nhập, thiết lập kết nối và mẫu SQL đã ẩn dữ liệu. Nếu chưa có, dùng mẫu Customers và đánh dấu chỉ là thử nghiệm kỹ thuật |
| 2 | A + D | Ghim bộ công cụ Rust, SDK .NET cho client thử nghiệm và phiên bản SqlClient, dựng client, CA thử nghiệm và chứng chỉ đúng hostname. Ghi cách xác minh TLS và cách tái hiện lỗi login |
| 3 | B + C | Thống nhất mapping, thứ tự tham số, kiểu và dữ liệu mẫu. Chạy lại SQL tham chiếu, đối chiếu với [hợp đồng hiện hành](contracts.md) |
| 4 | A + B + C | Chạy riêng từng module với đối tác giả lập. A nhận schema mẫu, B nhận catalog mẫu, C nhận plan mẫu. Ghi rõ phần nào đã dùng hệ thật |
| 5 | D + A/B/C | Rà soát G0, thống nhất thay đổi hợp đồng, cập nhật bảng mốc và chọn việc còn chặn đường đi từ client tới PG |

## Các mốc quyết định

| Mốc dự kiến | Phạm vi và mã việc | Điều kiện qua mốc | Nếu chưa đạt |
|---|---|---|---|
| G0 · tuần 1 | A0, B0, C0, D0 | Có hồ sơ kết nối, phiên bản ghim, bản build chung, ví dụ request/plan/schema và bộ ca được các luồng dùng thống nhất | Khóa phạm vi ở Customers nếu thiếu workload. Không hứa hỗ trợ ứng dụng cụ thể |
| G1 · tuần 2–3 | A1, B1, C1, D1 | SqlClient mở TLS và login đúng. Ca NET-01, NET-02, SEL-01, SEL-02, SEL-03, ERR-01 đều đạt qua driver, có bằng chứng thực thi thật | Dừng mở rộng dialect. Phân biệt lỗi handshake, parser, executor và encoder. Xem lại [ADR 0001](decisions/0001-gateway.md) nếu chưa có đường xử lý |
| G2 · tuần 4–5 | A2, B2, C2, D2 | RPC-01, RPC-02, ORD-01, REJ-01, REJ-02, TYPE-01, TYPE-02 đạt theo [ma trận](acceptance.md). Các ca G1 vẫn đạt | Thu hẹp danh sách phép toán. Tính năng chưa chứng minh phải trả lỗi rõ ràng. Ca bắt buộc chưa đạt vẫn chặn mốc |
| G3 · tuần 6–8 | A3, B3, C3, D3 | SES-01, SES-02, ERR-02, LOAD-01 đạt. Chạy lại G1–G2. Chốt phạm vi thí điểm, báo cáo giới hạn và diễn tập quay lui | Không cấp lưu lượng thật nếu có lỗi sai dữ liệu, rò phiên, thiếu tác vụ bắt buộc hoặc không có đường quay lui |

**Đường găng** đi qua hồ sơ client → PRELOGIN/TLS → LOGIN7 → truy vấn thật → RPC có kiểu → kiểm thử hủy và tách phiên. B và C có thể phát triển trước bằng ví dụ đã chốt. Không cần chờ toàn bộ protocol để kiểm tra SQL.

### Phân bổ tuần 6–8

- **Tuần 6** kiểm tra lỗi sau khi trả một phần dữ liệu, ATTENTION, timeout, đóng kết nối và hai phiên chạy đồng thời. Kiểm tra hành vi khi thay đổi schema.
- **Tuần 7** đo chi phí gateway so với truy cập trực tiếp bằng `tokio-postgres`, chạy bộ tác vụ đã chốt, sửa lỗi ảnh hưởng dữ liệu và đo lại trên cùng dữ liệu.
- **Tuần 8** thử chuyển một client thử nghiệm sang gateway trong staging, diễn tập quay lại cấu hình trước đó, chốt giới hạn và người vận hành. Ghi quyết định tiếp tục hoặc dừng.

## Phạm vi để kiểm soát ước lượng

| Nhận trong thử nghiệm | Hoãn cho đến khi có quyết định mới |
|---|---|
| Một database, mapping tường minh, dữ liệu Unicode, số nguyên, NULL, TOP có ORDER BY xác định, tham số int, số phép toán giới hạn | SQL tùy ý, so sánh text phụ thuộc collation, DML, transaction do client điều khiển, DDL, truy vấn nhiều database |
| SQLBatch một câu và RPC sp_executesql đơn giản | Stored procedure nghiệp vụ, SQL động lồng nhau, MARS, BCP, cursor, Windows Auth, TDS 8.0, duyệt catalog như SSMS |
| Tắt pooling đầu tiên, giới hạn số phiên | Pooling phía ứng dụng và backend, multiplexing, mở rộng nhiều replica trước khi đo |

## Bàn giao sau G3

| Luồng | Phần đã ghép | Việc mở lại khi có dữ liệu thực tế | Điều kiện hoàn tất |
|---|---|---|---|
| [A3](streams/a-tds.md) | ATTENTION, phản hồi từng hàng, lỗi khi trả dở và đóng phiên | Chạy đúng cấu hình driver theo Q-01, kiểm tra hủy khi đường ghi bị chặn | Có bằng chứng kết nối lại, không ảnh hưởng phiên khác và không để lệnh PG mồ côi |
| [B3](streams/b-compiler.md) | Plan gắn phiên bản, phạm vi truy vấn Customers, từ chối ngoài tập | Phân loại các câu lệnh của Q-01 theo nghiệp vụ, duyệt mapping với C | Mỗi mẫu bắt buộc có SQL, metadata, dữ liệu mong đợi và ca qua driver |
| [C3](streams/c-postgres.md) | Kiểm tra schema, kênh giới hạn, hủy đúng phiên, đối chứng trực tiếp | Kiểm tra Q-03, TLS cho kết nối đọc và hủy, đề xuất ngân sách theo Q-04 | Schema, quyền, chi phí kiểm tra và giới hạn kết nối được xác nhận trong staging |
| [D3](streams/d-integration.md) | Chạy hồi quy, đo tải, diễn tập quay lui cục bộ | Chốt Q-01 và Q-04, tái chạy trên staging, điều phối quyết định | Tất cả ca bắt buộc đạt, có người chịu trách nhiệm dừng và đường quay lui đã thử |

## Quyết định sau G3

1. **Thí điểm** chỉ khi 100% ca bắt buộc của ứng dụng đạt, không sai kiểu hay giá trị, quyền chỉ đọc đã xác nhận, chủ ứng dụng chấp nhận giới hạn và có phương án thoát. Khi chưa có kết quả SQL Server để so sánh, chỉ ghi mức đã kiểm chứng bằng fixture và driver. Chưa công bố tương thích SQL Server rộng rãi.
2. **Thu hẹp hoặc đổi hướng** nếu cần thay quá nhiều code ứng dụng, có quy tắc collation không thể giữ đúng hoặc chi phí vận hành cao hơn đổi driver. So sánh bằng cùng bộ tác vụ.
3. **Mở rộng có điều kiện** bằng đợt riêng cho reset/pooling và các truy vấn ORM cần thiết. Trước khi ghi, viết ADR về transaction, mapping quyền, idempotency và lỗi commit. Test ghi chỉ dùng dữ liệu tạm. Chỉ ước lượng triển khai thật khi đã đo với tác vụ của ứng dụng đích.

**Quay lui.** Giữ nguyên cấu hình và nguồn dữ liệu đang hoạt động của ứng dụng. Chỉ chuyển client thử nghiệm đã chọn. Nếu lệch dữ liệu, trả sai metadata, không hủy được lệnh hoặc vượt ngưỡng đã chốt, dừng nhận phiên mới, đóng hoặc chờ phiên thử nghiệm, khôi phục cấu hình cũ và xác nhận tác vụ ban đầu. Mô hình này không bao gồm đồng bộ dữ liệu giữa hai hệ.
