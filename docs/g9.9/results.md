# G9.9 · Kết quả đọc ORM và T-SQL trong lab

[Giới hạn](../g9.9.md#giới-hạn-kế-hoạch-và-review) · [Ứng dụng và cách chấm](acceptance.md) · [Tái lập](runbook.md) · [Bản ghi S6](../evidence/g9/4d7da84/g9.9/manifest.json) · [Bàn giao](../status.md#bàn-giao-g99)

**Ứng viên Rust `4d7da84d11bdc92ad60c90d0b28e104861a05a62`** trên `g99/integration`. Mỗi client đã chạy đúng 40/40 lệnh bổ sung so với 4/40 trên v8. Cùng SQL và tham số, R63 giữ bốn lượt đọc giá, R64–72 mở thêm 36 lượt trên mỗi client. [Danh sách theo ID](../evidence/g9/4d7da84/g9.9/summary99.json). Chỉ dùng bảy bảng tổng hợp của lab, PostgreSQL 17.12, TLS hai chặng, không pooling hoặc MARS.

**Kết luận.** APP-99 đạt 876/876. [REG-99 đạt 51/53](#hồi-quy), còn `quick` trên đối chứng G7 và `default` của LOAD-01. Chưa chốt toàn mốc. Sau đợt đo, [cả năm nhánh đã được push và đối chiếu SHA](../status.md#đồng-bộ-review-g99) ngày 02-01-2027. [G9.10](../g9.10/regression.md) tiếp nhận hai bước còn mở.

## Ứng dụng

| Nhóm | Kết quả trên format 9 |
|---|---|
| [APP-99](../evidence/g9/4d7da84/g9.9/matrix99.json) | 72 nghiệp vụ × 3 client = 216 cặp. Mỗi client có 252 lượt cũ và 40 lượt bổ sung. Tổng 876/876 lượt, 2.016 hàng, 207 kết quả rỗng. Tăng 108 lượt so với v8 |
| CTE và tracking | 16 lượt CTE của Dapper và Tedious, 24 lượt tracking EF riêng. Đối chứng T98 vẫn chạy trong phần G9.8 |
| FLOW-99 | 24 quy trình, 99 bước, 66 lần lấy tham số từ kết quả trước. F07–08 thêm 6 quy trình, 24 bước và 18 liên kết trên ba client |
| SQL-99 | Dapper và Tedious mỗi bên 8 SQLBatch và 4 RPC. Tổng 24 lượt T99 và 96 hàng. Giữ riêng với APP-99 |
| [COMPOSE-99 và REJ-99](../evidence/g9/4d7da84/g9.9/compose99.json) | 57 lượt trên schema đổi tên và dữ liệu đổi. 21 lần trả 50001 trước khi gọi executor, 21 lệnh hợp lệ sau lỗi trên cùng phiên |
| [RPC-99 v9](../evidence/g9/4d7da84/g9.9/rpc99.json) và [v8](../evidence/g9/4d7da84/g9.9/rpc99v8.json) | Bản quan sát v9 thực thi 144 lệnh, 441 hàng. Đối chứng v8 thực thi 12 lệnh, 33 hàng, từ chối 108. Cả hai còn 0 phiên |
| [LIFE-99](../evidence/g9/4d7da84/g9.9/life99.json) | Release và bản quan sát mỗi bên nhận đúng 8 DONE_ATTN trên dây. Đủ 8 sự kiện sau flush trên bản quan sát. Đóng kết nối không phát ACK. Qua biên 1.000/1.001 hàng, 1 MiB ±1 byte, timeout, reload và drain |
| [PG-99, CACHE-99, SNAP-99](../evidence/g9/4d7da84/g9.9/pg99.json) | 53 mốc có đồng bộ. Đổi OID và attnum, thu quyền, cấp thừa, đổi PK/FK và typmod. NOWAIT trả 55P03 khi giữ khóa orders và payments. Kiểm rollback trước BEGIN kế, còn 0 phiên |

EF Core SQL Server 10.0.6 phát lệnh LINQ thật. Dapper 2.1.66 dùng cùng Microsoft.Data.SqlClient 6.1.8. Tedious 18.6.1 là driver TDS độc lập. [Lệnh và đáp án](acceptance.md#giá-trị-và-metadata) kiểm cả kiểu và metadata của tập rỗng. Đối chứng PostgreSQL viết riêng cho 40 lệnh EF và 8 câu T99 cho 143 hàng, kiểm 12 cột nguồn/typmod. Đọc lại 120 ca ở UTC+7 cho cùng kết quả ngày.

**Giới hạn số rộng.** Với W73, PostgreSQL, byte TDS và decimal .NET giữ đúng `99999999999800000000.0001`. Tedious dùng JavaScript Number và trả `99999999999800000512.0000`. [Bộ kiểm trên dây](tds.md) lấy hệ số nguyên trước khi chuyển thành Number. Ca ngoài ma trận này không chứng minh ứng dụng JavaScript giữ đủ chữ số. R68 đã loại sản phẩm 5 trong SQL từ trước khi triển khai.

## Từ đối chứng đến ứng viên

| Bước | SHA | Kết quả lũy kế trên mỗi client |
|---|---|---|
| S0 | `b9e04d0` | 4/40 trên [Release v8 gốc](../evidence/g9/4d7da84/g9.9/development/base98.json), [binary S0 với format 8](../evidence/g9/4d7da84/g9.9/development/oldformat.json) và [format 9](../evidence/g9/4d7da84/g9.9/development/s0.json). Binary dựng ở `f19288f` cùng nguồn Rust. Kiểm lại 756 lượt cũ và 16 CTE |
| S1 | `67caeee` | 16/40. DATEPART, DATEDIFF, chuyển sang date và NULL |
| S2 | `e1a336d` | 28/40. Tính số thập phân và COALESCE |
| S3 | `55b3ec1` | 40/40. Thêm INNER/LEFT JOIN và biểu thức ở WHERE |
| S4 | `965f74e` | 40/40 cùng T99, W73 và 49 lượt đổi mapping khi phát triển |
| S5 | `25ab5e1` | 40/40 cùng F07–08 và kiểm lại múi giờ |
| S6 | `4d7da84` | Chạy lại trên checkout sạch, 57 lượt đổi mapping sau kiểm chéo. Không lấy kết quả từ `843ffb3` đã dừng |

[Review kế hoạch](../status.md#đồng-bộ-review-g99) và [ADR 0015](../decisions/0015-g99.md) giải thích vì sao R72 chỉ cần hai phép tính độc lập và cách chọn đường xử lý theo cả câu. Kiểm lại trường hợp chỉ WHERE có biểu thức, COALESCE trong IS NULL, cột trong ngoặc và mất cây kiểm chứng sau phân giải.

## Hồi quy

Mã nguồn, client và fixture chốt tại `4d7da84`. Release có SHA-256 `f45ef395e39bf298ce6734097dfabd0514f09ed04da92cc090d618d0afbefc0f`, binary `catalog-lab` có SHA-256 `c9c7d782dba30a6b272f8055fbe86185f682e1fc3b49f807b6a5e8cff90a7a12`. [Danh sách từng test khi bật đủ feature](../evidence/g9/4d7da84/g9.9/features.json). Cấu hình mặc định đạt 418 test Rust, đủ feature đạt 424. Hai tập có phần giao nhau. Cả hai qua fmt, Clippy và doctest. Python đạt 91 test. Năm workflow qua actionlint. Job mới `rust-all-features` chạy khi có PR, push main hoặc kích hoạt thủ công. Chưa có kết quả GitHub Actions trên năm nhánh code.

**Kiểm lại theo phiên bản.** Đã chạy các nhóm G9.1–G9.9 trên cùng checkout và lưu 105 báo cáo ứng dụng riêng trước khi tổng hợp. [Bản mới dùng catalog v8](../evidence/g9/4d7da84/g9.9/format8.json) và [quay lui bằng binary G9.8](../evidence/g9/4d7da84/g9.9/rollback99.json) cùng giữ 756 lượt cũ và 16 CTE, chỉ nhận R63 trong 40 ca mới trên mỗi client. Giữ các test Rust cần fixture trong nhóm tương ứng, gồm 8 test riêng của bộ nền và `postgres_format_two` tới `postgres_format_nine` của các lab PG.

[Nhật ký các nhóm](../evidence/g9/4d7da84/g9.9/runs.json) và [lịch sử 53 bước](../evidence/g9/4d7da84/regression/checks.json) giữ riêng từng lần chạy. Cả hai image đã qua format 1–9, mỗi image lần lượt 30, 84, 180, 324, 420, 516, 660, 756 và 876 lượt. Từ format 5 thêm 16 CTE mỗi format. ID image dựng từ nguồn `de089e35e71a` và image ngoại tuyến `0ee5971169d3` khớp kết quả TLS của cả customers-v1 và sales-v2. [Dữ liệu format 1–8](../evidence/g9/4d7da84/g9.9/images.json) · [Format 9 từ nguồn](../evidence/g9/4d7da84/g9.9/image99-source.json) · [Format 9 ngoại tuyến](../evidence/g9/4d7da84/g9.9/image99-offline.json).

### Hạn thời gian và số phiên

- **`g8-lab` đạt khi chạy riêng.** [Lần đầu](../evidence/g9/4d7da84/g9.9/retries/g8-lab-1/error.json) ở sales-v2, đúng một lượt từ chối trước đăng nhập nhưng hai socket đang giữ cũng hết hạn PRELOGIN. Lần chạy riêng khớp bộ đếm trên cả hai profile, cùng binary và cùng ngưỡng. Giữ cả hai lần trong [lịch sử](../evidence/g9/4d7da84/regression/checks.json). A và D theo dõi độ ổn định của cửa sổ 3 giây này khi chạy nhiều lab đồng thời.
- **`quick` chưa đạt.** Bài đối chứng ngắn, không tính điểm, dừng hai lần sau 19/32 trường hợp. Cùng bước 20 trên binary G7, trang đầu 256 hàng, 10 client, một triệu đơn. [Lần đầu](../evidence/g9/4d7da84/g9.9/retries/quick-1/error.json) báo 50002 khi làm nóng. [Lần thứ hai](../evidence/g9/4d7da84/g9.9/retries/quick-2/observer-error.json) chạy sau khi các bộ ứng dụng kết thúc, thấy 8/10 phiên gốc trong lúc đo, cả 8 có TLS. Không suy diễn nguyên nhân mất phiên từ mẫu quan sát này. G7 có Sort ở cả bốn trang, ứng viên có 0 trên cùng tập. Phép so kế hoạch này chưa xác nhận nguyên nhân lỗi.
- D giữ cả hai lần, tiếp tục 8 bước image và 2 bước LOAD-01 bằng lệnh gốc, không tạo dấu đạt hoặc coverage cho đợt hồi quy. A/C cần thu nguyên nhân kết thúc từng phiên G7 tại bước 20, đối chiếu thời hạn và PG backend theo thời điểm. D cần một lần hoàn tất đủ 32 trường hợp, không thay đối chứng, số client hoặc ngưỡng.

### LOAD-01

Mỗi cấu hình có ba lượt ở từng mức 1, 5 và 10 client. Mỗi lượt yêu cầu chênh p95 truy vấn nhỏ qua gateway so với đường trực tiếp tối đa 10 ms. S6 chạy tuần tự CI rồi mặc định, sau khi kết thúc tất cả bộ ứng dụng và image. [Điều kiện máy](../evidence/g9/4d7da84/g9.9/machine.json) gồm quota 4 CPU, RAM 32 GiB và tải tại các ranh giới. Lần S0 dùng binary đối chứng đã dựng sẵn, không có mẫu tải máy và dung lượng tại thời điểm đó.

| Bản và cấu hình | Làm nóng / đo | Số vượt | Chênh p95 lớn nhất |
|---|---|---:|---:|
| [S0, v8 mặc định](../evidence/g9/4d7da84/g9.9/development/v8default.json) | 1 s / 4 s | 0/9 | 9,542 ms |
| [S6, CI](../evidence/g9/4d7da84/regression/legacy/load-ci.json) | 3 s / 8 s | 0/9 | 4,836 ms |
| [S6, mặc định](../evidence/g9/4d7da84/regression/legacy/load-default.json) | 1 s / 4 s | 1/9 | 11,764 ms |

Ở 10 client, lượt thứ ba của cấu hình mặc định có p95 trực tiếp 6,108 ms và gateway 17,872 ms. Dữ liệu đúng, 0 lỗi và 0 phiên sau mỗi lượt. Giữ bước này chưa đạt. Không dùng CI thay mặc định và không chấm lại.

**Một lượt [chẩn đoán riêng](../evidence/g9/4d7da84/g9.9/diagnosis99.json)** dùng đúng bài tĩnh `customers-v1`, 10 client, bật đo theo tầng, cùng client và driver ở cả hai binary. [Cấu hình mặc định](../../crates/posql-server/src/config.rs) không chọn catalog format 9. p95 ở client là 4,015 ms trên đường trực tiếp, 7,116 ms ở v8, 6,302 ms ở ứng viên. Lần này không tái hiện đỉnh trễ lúc chấm.

| p95 đo trong dịch vụ, tính cả làm nóng | Release v8 | Ứng viên |
|---|---:|---:|
| Biên dịch, gộp hai cỡ | 131 µs | 119 µs |
| PostgreSQL, truy vấn một hàng | 5.587 µs | 4.757 µs |
| Chuẩn bị câu lệnh, một hàng | 3.164 µs | 2.771 µs |
| TDS chờ hàng đầu, truy vấn một hàng | 5.606 µs | 4.769 µs |
| TDS ghi, một hàng | 140 µs | 117 µs |

Các khoảng đo có thể chồng lấn. Không cộng p95. Số đo gợi ý A/C ưu tiên theo dõi chờ hàng và thời điểm prepare nếu lỗi lặp lại. Chưa xác định nguyên nhân, chưa đủ để quy lỗi hoặc tuyên bố cải thiện tốc độ.

## Giới hạn triển khai

Chỉ đọc một SELECT theo [miền hỗ trợ](../g9/coverage.md). Phép mới nhận một bảng hoặc một JOIN theo FK. Không mở ghi, transaction từ client, DDL, proc hoặc MARS. Chưa đối chiếu SQL Server hoặc ứng dụng thật. Kết quả mô tả chính xác tập lệnh đã thử, chưa đủ tính tỷ lệ thay thế SQL Server. REG-98 giữ nguyên 52/53. PERF-08, `screen` và 207 đường tiếp tục hoãn. Staging mở 0/11.
