# G9.6 · Chức năng đã kiểm trên PostgreSQL

**28-12-2026 · Đạt bộ chức năng đọc trong lab.** Ứng dụng có thể dùng driver SQL Server để đọc dữ liệu từ PostgreSQL qua PoSQL. Bản Rust `b33ee2cbcd3522b16ab60392056aafdc135633d8` phục vụ 42 nghiệp vụ đã chọn trên bảy bảng. Một ứng dụng cần `SaveChanges()`, transaction hay thủ tục nghiệp vụ vẫn chưa thể chuyển toàn bộ sang PoSQL.

[Tra từng nghiệp vụ](#kết-quả-từng-nghiệp-vụ) · [Phạm vi còn thiếu](../g9/coverage.md) · [Lệnh kiểm lại](runbook.md) · [Hồ sơ](../evidence/g9/b33ee2c/g9.6/manifest.json) · [Bàn giao A–D](../status.md#bàn-giao-g96)

## Khi nào dùng được

| Nhu cầu của ứng dụng | Đã kiểm qua TDS trong lab | Giới hạn quyết định khả năng chuyển đổi |
|---|---|---|
| Kết nối bằng driver SQL Server | TDS qua TLS, SQL Auth, SQLBatch và RPC `sp_executesql`, bind, metadata, kết thúc và hủy lệnh | EF Core và Dapper dùng chung SqlClient. Tedious là driver thứ hai. Chưa chứng nhận JDBC, ODBC hay công cụ quản trị |
| Dùng schema PostgreSQL có sẵn | Bật `POSQL_SQL_PROFILE=catalog-v1` và `POSQL_CATALOG_FILE` trỏ tới [TOML format 6](../../crates/posql-catalog/src/lab-v6.toml). Đã đổi tên vật lý và ID. Compiler Rust phân giải theo catalog, phát SQL có tham số, adapter kiểm khóa và quyền | Quản trị viên chuẩn bị bảng, ràng buộc, ánh xạ và quyền. Mặc định vẫn là `customers-v1`. Không tự phát hiện mọi schema |
| Tra cứu và báo cáo | Lọc, biểu thức có kiểu, JOIN, GROUP BY, HAVING, aggregate, DISTINCT, phép tập hợp, truy vấn con và CTE theo từng ca bên dưới | Còn thiếu nhiều tổ hợp kiểu, collation, hàm, cửa sổ, quan hệ và biểu thức ORM. So tên trong mẫu phân biệt hoa thường và dấu. Không có cam kết với T-SQL tùy ý |
| Đọc trang kế tiếp | TOP, OFFSET/FETCH, tiếp sau khóa ghép, thứ tự NULL, trang rỗng giữ metadata. R38 kiểm nhiều lần thanh toán cho một đơn, R42 kiểm đọc tiếp giữa hai dòng cùng đơn | Phải chứng minh thứ tự xác định. Không mở phân trang cho CTE, phép tập hợp, RIGHT/FULL hoặc cây lồng bất kỳ. Mỗi lệnh có snapshot riêng. Chèn/xóa giữa hai lệnh có thể làm lệch OFFSET |
| Xuất dữ liệu | Đã thử 1.000 hàng, trang cuối một hàng và trang rỗng. Đã kiểm cận 1 MiB dữ liệu ROW | Một câu và một tập kết quả. Không trang có thể trả 1.000 hàng trước lỗi 50002 tại hàng 1.001. Bỏ toàn bộ kết quả dở và mở phiên mới nếu phiên đã đóng |
| Thay database chính cho ứng dụng ghi | Chưa đáp ứng | Thiếu INSERT/UPDATE/DELETE, OUTPUT, transaction do client điều khiển, stored procedure tổng quát, batch, migration và scaffold. Mỗi phiên giữ một kết nối PG. Chưa có kiểm chứng đa người dùng và pooling theo mục tiêu G13 |

**Cách đọc con số.** 42 nghiệp vụ × 3 client = 126 tổ hợp. Mỗi client đã đọc 172 biến thể, tổng 516, trong đó G9.6 thêm 96. Hai CTE × 4 bộ tham số × 2 client = 16 lượt riêng. Đã kiểm dữ liệu, NULL, metadata và số hàng, kể cả kết quả rỗng. Không tính số lần chạy lại trên image, ca từ chối hay lượt tải vào độ phủ. 516/516 chỉ là tỷ lệ đạt tập lab.

**Cách đánh giá ứng dụng thật.** Ưu tiên một luồng chỉ đọc hoàn chỉnh, ví dụ mở danh sách đơn, lọc, chuyển trang và xem chi tiết hóa đơn. Dùng [quy tắc đếm nghiệp vụ](../g9/coverage.md#cách-tính-độ-phủ) với tập lệnh đã ẩn danh, gồm khởi tạo phiên, kiểu và tham số. Chạy đúng driver và cấu hình. So từng kết quả, metadata và lỗi với SQL Server. Chỉ tính nghiệp vụ đạt khi mọi bước bắt buộc đúng. Giữ các nghiệp vụ lỗi, bị chặn và chưa thử trong mẫu số. Chưa có dữ liệu đó để suy ra phần trăm thay thế MSSQL. Q-01, Q-03, Q-04 và staging mở 0/11.

## Kết quả từng nghiệp vụ

[Ma trận TDS](../evidence/g9/b33ee2c/g9.6/matrix96.json) lưu kết quả từng client. Ba client gồm EF Core LINQ, Dapper và Tedious. Hai client của T1–T2 gồm Dapper và Tedious. Cột cuối là số hàng trả về theo từng biến thể trên **một** client, đã đối chiếu đồng nhất giữa các client. Ví dụ R42 trả 2, 2, 3 rồi 0 hàng. Một hàng có giá trị NULL được tính là một hàng.

| Mã | Mốc | Chức năng đạt | Client × biến thể | Hàng từng biến thể |
|---|---|---|---:|---|
| R01 | G9.1 | Tra khách hàng theo mã | 3 × 3 | 1, 1, 0 |
| R02 | G9.1 | Đọc N khách hàng đầu tiên theo mã | 3 × 3 | 0, 1, 3 |
| R03 | G9.1 | Bỏ qua và lấy N khách hàng tiếp theo | 3 × 4 | 2, 2, 1, 0 |
| R04 | G9.2 | Lọc tên khách hàng và kiểm tra NULL | 3 × 10 | 2, 2, 1, 1, 1, 1, 1, 8, 1, 0 |
| R05 | G9.2 | Đếm khách hàng của một vùng | 3 × 4 | 1, 1, 1, 1 |
| R06 | G9.2 | Đọc khách hàng và vùng bằng INNER hoặc LEFT JOIN | 3 × 4 | 3, 4, 0, 1 |
| R07 | G9.3 | Tra SKU và đọc tồn kho | 3 × 4 | 1, 1, 1, 0 |
| R08 | G9.3 | Lọc giá tối thiểu cùng trạng thái | 3 × 4 | 1, 2, 2, 0 |
| R09 | G9.3 | Lọc ngày phát hành và thời điểm cập nhật | 3 × 4 | 1, 2, 2, 0 |
| R10 | G9.3 | Tra GUID, đọc nhãn nhị phân và giá trị thay thế | 3 × 4 | 1, 1, 1, 0 |
| R11 | G9.3 | Lọc danh sách Id cùng điều kiện về hạng hoặc NULL | 3 × 4 | 2, 1, 2, 0 |
| R12 | G9.3 | Chiếu mã rộng, tồn kho mặc định và cờ trạng thái | 3 × 4 | 0, 1, 4, 6 |
| R13 | G9.3 | Lọc nhãn Unicode dài tới 80 đơn vị UTF-16 | 3 × 4 | 2, 1, 1, 0 |
| R14 | G9.3 | Lọc theo hai đại lượng gần đúng | 3 × 4 | 2, 2, 5, 0 |
| R15 | G9.4 | Đọc hóa đơn từ Orders, Customers, OrderLines và Products | 3 × 4 | 0, 2, 5, 7 |
| R16 | G9.4 | Liệt kê cả khách chưa đặt hàng | 3 × 4 | 0, 2, 6, 11 |
| R17 | G9.4 | Tra vùng, sản phẩm và từng khoản thanh toán trên sáu bảng | 3 × 4 | 0, 4, 7, 9 |
| R18 | G9.4 | Tìm đơn trước qua self LEFT JOIN | 3 × 4 | 0, 1, 3, 6 |
| R19 | G9.4 | Gom dòng hàng theo đơn, tổng số lượng và tiền, min/max | 3 × 4 | 0, 1, 3, 5 |
| R20 | G9.4 | Chọn khách theo số đơn bằng HAVING | 3 × 4 | 4, 2, 0, 4 |
| R21 | G9.4 | Tính tiền thanh toán trung bình theo đơn | 3 × 4 | 0, 2, 3, 4 |
| R22 | G9.4 | Liệt kê RegionId khác nhau | 3 × 4 | 0, 1, 3, 3 |
| R23 | G9.4 | Hợp và loại trùng bằng UNION | 3 × 4 | 0, 2, 3, 5 |
| R24 | G9.4 | Giữ bản sao bằng UNION ALL | 3 × 4 | 0, 2, 6, 14 |
| R25 | G9.4 | Lấy hiệu bằng EXCEPT | 3 × 4 | 0, 1, 1, 1 |
| R26 | G9.4 | Lấy giao bằng INTERSECT | 3 × 4 | 0, 0, 1, 3 |
| R27 | G9.5 | Khách đã có đơn, giới hạn theo mã khách | 3 × 4 | 0, 1, 4, 4 |
| R28 | G9.5 | Đơn thiếu chi tiết | 3 × 4 | 0, 0, 1, 1 |
| R29 | G9.5 | Sản phẩm xuất hiện trên ít nhất một dòng hàng | 3 × 4 | 0, 1, 4, 5 |
| R30 | G9.5 | Khách có đơn chứa dòng đạt ngưỡng số lượng | 3 × 4 | 3, 3, 1, 0 |
| R31 | G9.5 | Đếm số dòng từng đơn | 3 × 4 | 0, 1, 4, 6 |
| R32 | G9.5 | Đơn có số lượng lớn nhất trên một dòng đạt ngưỡng | 3 × 4 | 5, 3, 1, 0 |
| R33 | G9.5 | Đơn có ít nhất một lần giao vào hoặc trước ngày đã chọn | 3 × 4 | 0, 1, 2, 3 |
| R34 | G9.5 | Ngày giao gần nhất của từng đơn | 3 × 4 | 0, 1, 4, 6 |
| R35 | G9.6 | Những dòng có số lượng lớn nhất trong các đơn đã lọc | 3 × 4 | 0, 1, 3, 7 |
| R36 | G9.6 | Danh sách khách, kể cả khách chưa đặt hàng | 3 × 4 | 3, 3, 2, 0 |
| R37 | G9.6 | Đơn hiện tại và đơn trước | 3 × 4 | 2, 2, 1, 0 |
| R38 | G9.6 | Dòng hàng gắn từng lần thanh toán | 3 × 4 | 2, 2, 3, 0 |
| R39 | G9.6 | Khách đạt ngưỡng số đơn | 3 × 4 | 2, 2, 2, 0 |
| R40 | G9.6 | Mã đơn trước không trùng | 3 × 4 | 1, 2, 1, 0 |
| R41 | G9.6 | Đơn có lần giao trước hoặc trong ngày đã chọn | 3 × 4 | 1, 2, 1, 0 |
| R42 | G9.6 | Đọc tiếp sau cặp mã đơn và số dòng cuối trang | 3 × 4 | 2, 2, 3, 0 |
| T1 | CTE | Ngày giao gần nhất qua một CTE | 2 × 4 | 0, 1, 3, 4 |
| T2 | CTE | Lọc và tổng hợp lượt giao qua hai CTE | 2 × 4 | 0, 1, 2, 3 |

## Kiểm chức năng, lỗi và phục hồi

[Ứng viên S6](../evidence/g9/b33ee2c/g9.6/manifest.json) dùng Rust 1.95.0, PostgreSQL 17.12, .NET 10.0.405, EF Core SQL Server 10.0.6, Dapper 2.1.66, SqlClient 6.1.8 và Tedious 18.6.1. Chỉ dùng dữ liệu tổng hợp. Đã chạy lại ba lệnh [tiền kiểm](acceptance.md#tiền-kiểm-trên-nền-g95). 32 lệnh EF có 12 dạng, 76 bind. Tham chiếu PG khớp 32 bộ đầu vào và 33 truy vấn theo cỡ.

| Phần | Chứng cứ trên bản ghép |
|---|---|
| BASE, ORDER, JOIN, GROUP, WRAP, SCOPE | [Mốc dựng](../evidence/g9/b33ee2c/g9.6/steps.json) · [Bộ kiểm](verify_matrix96.py). S0, S1, S2, S3, S4 lần lượt đạt 420, 444, 480, 504 và 516 lượt, mỗi bước thêm 16 CTE. Giữ phần chưa mở ở trạng thái từ chối. S5 và S6 đạt 516 + 16, dùng hai build riêng của cùng commit. G9.5 và S0 chạy với v5 đều từ chối đủ 96 yêu cầu mở rộng |
| MAP | [Đổi tên vật lý](../evidence/g9/b33ee2c/g9.6/renamed96.json) đạt 516 + 16. [Đổi ID](../evidence/g9/b33ee2c/g9.6/map96.json) đạt 96 lượt, 9 SQLBatch và 5 cấu hình bị từ chối lúc khởi động |
| RPC, META, LIMIT | [96 RPC](../evidence/g9/b33ee2c/g9.6/rpc96.json) gồm 76 + 80 + 80 tham số, kiểm cả trường hợp dùng chung OFFSET và FETCH. Bản quan sát bật `catalog-lab`. Release chạy [528 ca biên](../evidence/g9/b33ee2c/g9.6/guards96.json), 329 thành công và 199 từ chối đúng mã 50001 trước PG |
| WALK, SEEK | [93 lần đọc cố định](../evidence/g9/b33ee2c/g9.6/walk96.json), 4 lần bọc DISTINCT, 18 lượt đổi dữ liệu và 18 lượt so cách đọc R42/O42. Cả ba client khớp cùng 100 hàng ở từng cỡ |
| PG, CACHE, STREAM | [23 mốc không giữ khóa](../evidence/g9/b33ee2c/g9.6/pg96.json), 16 cây kế hoạch và [truyền TLS](../evidence/g9/b33ee2c/g9.6/stream96.json). Kiểm riêng kiểu, OID, vị trí cột, quyền, lỗi 50002 trước và sau hàng đầu, ATTENTION, giới hạn hàng và byte |
| LIVE, BACK | [Nạp lại](../evidence/g9/b33ee2c/g9.6/reload96.json), [đang truyền khi đổi cấu hình](../evidence/g9/b33ee2c/g9.6/overlap96.json) và [quay lui](../evidence/g9/b33ee2c/g9.6/back96.json). G9.5 đọc 420 + 16 trở lại, hai database không đổi |
| LAB | [Hồi quy](../evidence/g9/b33ee2c/regression/checks.json) đạt 53/53 đến `seal`. Fmt, Clippy, doctest, 325 Rust mặc định, [326 với mọi feature](../evidence/g9/b33ee2c/g9.6/features.json), 13 test cần fixture được chạy riêng và 70 Python. [Hai image](../evidence/g9/b33ee2c/g9.6/images.json) mỗi image kiểm v1–v6 với 30, 84, 180, 324, 420 và 516 lượt, thêm 16 CTE ở từng v5 và v6 |

### Các lần thử và nguồn gốc dữ liệu

- Chưa xác định nguyên nhân mất đối tượng Git `150bd79` sau lần mất kết nối trước. Không khẳng định phục dựng trùng byte. Đợt này ghim lại từng SHA và binary từ S0. Không lấy mẫu của đợt cũ. Xem [dữ liệu phục dựng commit tạm](../evidence/g9/b33ee2c/g9.6/development/merges.json).
- Cache Cargo có bản `posql-core` thiếu `PageSpec` làm lần chạy test S6 đầu lỗi biên dịch. Tách target cũ, dựng lại từ đầu, giữ nguyên mã. Dựng riêng server đối chứng G8 và G9.1–G9.4 cho hash khác. Sau khi thêm các example đúng theo [hướng dẫn](runbook.md), toàn bộ đối chứng đều khớp.
- Hai lần BuildKit không phân giải được `index.crates.io`. Dùng cache của 133 gói đã xác minh với `Cargo.lock`. Lần ba thành công trên Dockerfile gốc. [Nhật ký 53 bước](../evidence/g9/b33ee2c/regression/checks.json) giữ cả hai lần lỗi và lần thành công.
- Các lượt dùng chung DLL ứng dụng EF Core/Dapper có SHA-256 `e5829c0f0a6741e964293b3d4efc84ecae4f5d03790e9ef0c9a1e51790162f27`. DLL có metadata Git `596c0c8`. Đã kiểm diff nguồn EF và Tedious rỗng đến `b33ee2c`. Biên dịch lại ở thư mục khác cho hash DLL khác. Dùng một DLL duy nhất cho các cặp so sánh cùng đợt và ghi hash mới khi đo lại.

## BENCH-96

**Đủ lịch, chưa đạt hiệu năng.** [12 hồ sơ](../evidence/g9/b33ee2c/g9.6/benchmarks.json) có 937 lượt hợp lệ, 2.148.915 lệnh hoàn tất. Tổng thời gian thực của các profile là 3 giờ 54 phút 11 giây, riêng S6 là 2 giờ 57 phút 12 giây. Không tính thời gian build và kiểm chức năng giữa các profile. CLI Rust đọc lại 14 hồ sơ G9.4 và 17 hồ sơ G9.5. Ở S5 [dừng sau lượt 21](../evidence/g9/b33ee2c/g9.6/bench/rejected.json), giữ nguyên nhóm 1 gồm 13 lượt, từ chối 9 bản sai rồi chạy lại từ 14. Tám lượt dở không nằm trong 937 lượt.

| Profile | Lượt qua các bước | Tổng | Kết luận S6 |
|---|---|---:|---|
| quick | S0–S6 lần lượt 3, 12, 21, 27, 30, 30, 30 | 153 | Chẩn đoán |
| control | S0 và S6 mỗi bước 13 | 26 | 1 ô nhiễu |
| regression | S5 và S6 mỗi bước 200 | 400 | 18 ô nhiễu, 2 ô trùng binary |
| full | S6 có 358 | 358 | 28 ô nhiễu, 4 ô trùng binary, R38 ổn định và R36 cảnh báo với Tedious một phiên |

[Chi tiết từng ô](comparisons.md) · [Ngưỡng đã chốt](performance.md). S6 có 601 lượt và chỉ 1/55 ô được phân loại ổn định. 47 ô chưa kết luận do A/A nhiễu. 6 ô R41 có cùng hash Release ở S4 và S6. Không nới ngưỡng, loại cặp hoặc suy rộng sang ứng dụng thật. D giữ R39 một phiên Dapper cỡ M ở trạng thái chưa kết luận sau khi cả S5 và S6 đều nhiễu. PERF-08, 207 đường và `screen` tiếp tục hoãn.

### R36 trên Tedious một phiên, cỡ L

S2 và S6 trả cùng trang 100 hàng từ phép nối khách hàng với đơn, giữ cả khách chưa có đơn. Hiệu chuẩn p95 đạt với 0,996 / 0,971 / 0,977. Ba tỷ số p95 B/A là 1,099 / 1,308 / 1,534. Tỷ số lệnh/giây là 0,845 / 0,830 / 0,748. Trung vị p95 tăng 30,8%, thông lượng giảm 17,0%.

[Chẩn đoán S2](../evidence/g9/b33ee2c/g9.6/diag2.json) và [S6](../evidence/g9/b33ee2c/g9.6/diag6.json) tách hẳn khỏi lịch, mỗi bản chỉ có hai lần R36. Mỗi lần có ba slot, hai gói, 100 hàng, DONE thành công. Thời gian dưới đây tính bằng micro giây. Các khoảng có chồng lấn. Hàng đầu TDS là lúc gateway ghi, chưa phải client nhận.

| Bản | Cache SELECT | Parse / resolve / emit | PG đến hàng đầu | TDS đến hàng đầu | Ghi TLS | TDS đến DONE |
|---|---|---|---:|---:|---:|---:|
| S2 | Miss | 128 / 16 / 11 | 16.146 | 16.211 | 51 | 17.352 |
| S2 | Hit | 155 / 16 / 11 | 10.582 | 10.637 | 44 | 11.334 |
| S6 | Miss | 320 / 17 / 12 | 16.754 | 16.817 | 56 | 18.453 |
| S6 | Hit | 146 / 18 / 13 | 21.911 | 21.984 | 55 | 22.912 |

Phần lớn thời gian quan sát nằm trước khi PG cung cấp hàng đầu. Chưa đủ dữ liệu kết luận nguyên nhân. C kiểm kế hoạch và chờ tại PG của chính R36, B so SQL và slot, A so mốc client nhận dữ liệu với mốc gateway gửi, D giữ nguyên lịch và kiểm lại cả profile trên máy ít nhiễu. Bảng của R42 và O42 trong [phần chẩn đoán](comparisons.md#kế-hoạch-postgresql) không giải thích cảnh báo ở R36.
