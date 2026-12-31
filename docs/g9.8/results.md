# G9.8 · Kết quả đọc quan hệ qua TDS

**Ứng viên Rust `71f3c4b2e387d9e91f55560f520c0401fce39e33`.** Trên bảy bảng tổng hợp trong PostgreSQL 17.12, cả ba client đọc đúng **62 nghiệp vụ, 186/186 tổ hợp, 756/756 lượt đọc**, thêm **16 CTE và 18 quy trình**. Trong 96 lượt mới có 84 lượt bản G9.7 từng từ chối. **[REG-98 đạt 52/53 bước](#hồi-quy).** LOAD-01 mặc định vượt ngưỡng ở cả ba lần đo nên G9.8 chưa đạt toàn mốc. Đây là số đo cho tập đọc đã định nghĩa. Chưa đối chiếu với ứng dụng thật hoặc SQL Server.

[Ma trận](../evidence/g9/71f3c4b/g9.8/matrix98.json) · [Theo ID và liên kết](../evidence/g9/71f3c4b/g9.8/summary98.json) · [Manifest](../evidence/g9/71f3c4b/g9.8/manifest.json) · [Tái lập](runbook.md) · [Bàn giao A–D](../status.md#bàn-giao-g98) · [Phạm vi còn thiếu](../g9/coverage.md)

## Khả năng ứng dụng

| Client | R55–R62 trên v7 → v8 | R01–R62 trên v8 | Hàng phẳng / tập rỗng | CTE riêng | Quy trình |
|---|---|---|---|---|---|
| EF Core SQL Server 10.0.6 | 4 → 32 | 252/252 | 557 / 59 | Ngoài phạm vi | 6/6 |
| Dapper 2.1.66 | 4 → 32 | 252/252 | 557 / 59 | 8/8 | 6/6 |
| Tedious 18.6.1 | 4 → 32 | 252/252 | 557 / 59 | 8/8 | 6/6 |

EF Core chạy LINQ và dùng cùng Microsoft.Data.SqlClient 6.1.8 với Dapper. Tedious là driver TDS độc lập. Mỗi phiên dùng TLS tới gateway và PostgreSQL, tắt MARS và pooling. Mỗi câu phát một SELECT và trả một tập kết quả. Các ca lỗi, tracking, câu T98, thử lại COUNT và lượt chạy image có mẫu số riêng.

| Nghiệp vụ | Dữ liệu kiểm được |
|---|---|
| R55 · Tham chiếu khách | Không gộp hai đơn cùng khách. Đơn 102 và 103 cùng tham chiếu khách 2 |
| R56 · Danh sách con | Khách 1 có đơn 105 rồi 101. Khách 5 và 6 giữ danh sách rỗng |
| R57 · Lấy trang đầu | Take(1) trả một khách với hai đơn. Take(12) trả đủ chín khách |
| R58 · Bỏ qua và lấy trang | Skip(1), Take(2) trả khách 2 với đơn 103 và 102, khách 3 với đơn 104. Ba hàng thành hai gốc. Trang sau cùng có thể rỗng |
| R59 · Lọc con | Khi ngưỡng là 107, cả sáu khách còn nguyên, không có đơn. Điều kiện lọc nằm trong khối con trước LEFT JOIN |
| R60 · Hai cấp tham chiếu | Ba cột Id theo vị trí. Đơn 101 thiếu vùng, đơn 102 có Active đúng và đơn 104 có Active sai |
| R61 · Đếm theo khách | Sáu kết quả 2, 2, 1, 1, 0, 0. Vẫn dùng đường COUNT có tương quan của v7 |
| R62 · Lấy đơn đầu | Sáu kết quả 101, 102, 104, 106, NULL, NULL. TOP(1) có khóa xác định thứ tự và trả NULL nếu không khớp |

**GRAPH-98.** Mỗi client có 91 gốc, 106 hàng và 7 lần rỗng trên 32 ca bổ sung. Riêng bốn nghiệp vụ collection có 47 gốc, 42 đơn và 20 danh sách rỗng. Dapper multi-mapping dùng `splitOn` tại khóa đầu mỗi đoạn. Kiểm hàng theo thứ tự trước khi gom và so lại đồ thị từ fixture. EF không tracking phải giữ tracker rỗng. Khi bật tracking, cả 24 ca dùng DbContext mới, kiểm cùng instance, liên kết ngược và trạng thái Unchanged. R60.04 có bốn khách, sáu đơn và hai vùng.

**FLOW-98.** 18 quy trình có 75 bước và 48 liên kết. F05 lấy số đếm làm cỡ trang, dùng khách và đơn nhận được để lọc rồi tìm đơn đầu. F06 đi từ trang khách tới đơn, kiểm vùng và tra ngược lại. Cả ba client dùng đầu ra thật của bước trước làm đối số sau bước đầu. F01–F04 giữ 12 đối số độc lập từ fixture trên mỗi client. Mỗi quy trình giữ một kết nối, chưa có giao dịch xuyên các câu.

## Các bước ghép

| Mốc | SHA kiểm | Mỗi client trên 32 ca mới | Điều kiện |
|---|---|---:|---|
| [Đối chứng v7](../evidence/g9/71f3c4b/g9.8/development/base98.json) | `226528c` | 4 | Binary Release gốc. Bộ chạy ứng dụng từ `5f1d453` |
| [S0](../evidence/g9/71f3c4b/g9.8/development/s0.json) | `b9ae682` | 4 | V8 giữ kết quả v7. Gateway dựng từ `a878a55` cùng nguồn Rust, sau đó ghép bộ điều phối ứng dụng |
| [S1](../evidence/g9/71f3c4b/g9.8/development/s1.json) | `f5e60b2` | 16 | Tham chiếu, collection và ba nhãn Id |
| [S2](../evidence/g9/71f3c4b/g9.8/development/s2.json) | `5f1d453` | 24 | Trang cha, giữ đủ hàng con |
| [S3](../evidence/g9/71f3c4b/g9.8/development/s3.json) | `13d0de1` | 28 | Lọc con và ghép hai bảng dẫn xuất |
| [S4](../evidence/g9/71f3c4b/g9.8/development/s4.json) | `4a4ba5f` | 32 | Đủ các scalar, T98, 660 lượt cũ và 16 CTE |
| [S5](../evidence/g9/71f3c4b/g9.8/development/s5.json) | `28d09ce` | 32 | Tracking, liên kết và thử lại COUNT. A và C thử giới hạn và quyền trên nhánh của mình |
| [S6](../evidence/g9/71f3c4b/g9.8/matrix98.json) | `71f3c4b` | 32 | Chạy lại độc lập từ checkout sạch với Release mặc định |

S0–S5 là bằng chứng phát triển. S1–S3 chỉ chạy ma trận mới và T98. S6 có SHA và hash binary riêng. [Năm vấn đề trước push](acceptance.md#sửa-sau-review-ngày-31-12-2026) và [hai góp ý tự động sau push](../status.md#đồng-bộ-review-g98) đều đã có lệnh kiểm.

## Kiểm ngoài ma trận

| Nhóm | Bằng chứng S6 |
|---|---|
| [META-98, RPC-98](../evidence/g9/71f3c4b/g9.8/rpc98.json) | 118 lần quan sát, 102 RPC và 16 SQLBatch, 132 tham số int trên dây và 164 slot PG tính cả hằng. Có 418 hàng, không từ chối. [V7](../evidence/g9/71f3c4b/g9.8/rpc98v7.json) trên riêng 96 ca ORM có 12 thành công, 84 lần từ chối và 33 hàng |
| [SQL-98](../evidence/g9/71f3c4b/g9.8/matrix98.json) | 6 câu độc lập qua hai driver dưới dạng SQLBatch và ba biến thể RPC trên mỗi driver. 18/18 lượt. Bốn lần kiểm thứ tự NULL tách riêng. Đơn 101 có hai lô hàng, `DeliveredDay ASC, Id` lấy NULL, DESC lấy 5 |
| [COMPOSE-98, REJ-98](../evidence/g9/71f3c4b/g9.8/compose98.json) | 80 yêu cầu trên mapping đổi tên, ID và dữ liệu. Sáu kết quả đối chiếu riêng bằng PG. 34 lần từ chối 50001 trước executor, mỗi lần đều có truy vấn hợp lệ sau đó trên cùng kết nối. Dữ liệu đối chứng cho T98.05 phải lấy số lượng 2 của dòng có khóa lớn nhất khi đảo chiều |
| [PG-98, CACHE-98](../evidence/g9/71f3c4b/g9.8/pg98.json) | 12 thay đổi chứng cứ trên trang rỗng, 7 lỗi mapping hoặc quyền mỗi lỗi thử hai lần rồi khôi phục. Kiểm OID, attnum ẩn, kế hoạch đã chuẩn bị và 32 thời điểm phiên không còn giữ khóa. Một phiên xen kẽ COUNT theo cha mới, đường cũ và COUNT toàn câu trả 6, 6, 1, 6, 6 hàng. COUNT 1.001 con vẫn trả một ô 1.001 |
| [LIFE-98](../evidence/g9/71f3c4b/g9.8/life98.json) | Một cha với 1.000 con thành công. Hàng 1.001 gây lỗi muộn 50002, bỏ kết quả. Hai tải 1.048.575 và 1.048.576 byte thành công, thêm một byte lỗi sau 999 hàng. Hủy khi chờ khóa và khi đang truyền đều có đúng một DONE_ATTN trên dây. Khi hủy giữa nhóm, client đã đọc một hàng trong khi 437 hàng đã ra dây. Số hàng lúc hủy có thể thay đổi. Kiểm reset TCP và SIGTERM riêng, SIGTERM cho nhóm 1.000 hàng chạy hết. Không còn phiên treo |
| [SNAP-98](../evidence/g9/71f3c4b/g9.8/life98.json) | Hai reload hợp lệ, ba lần từ chối gồm reload chéo format. Kiểm epoch cũ và mới. [Cấu hình v7](../evidence/g9/71f3c4b/g9.8/format7.json) và [quay lui với binary G9.7](../evidence/g9/71f3c4b/g9.8/rollback98.json) có báo cáo riêng |

**Lưu ý khi tích hợp.** Với lệnh đã nhận một phần kết quả rồi gặp 50002, ứng dụng cần bỏ toàn bộ phần đã nhận và mở lại kết nối. Với ATTENTION, Tedious có thể báo ECONNRESET sau khi hủy. Bộ thử kiểm cả token trên luồng TDS đã giải mã để phân biệt trường hợp đã gửi DONE_ATTN. Không dùng kết quả dở dang làm dữ liệu hoàn chỉnh.

## Hồi quy

Trên checkout sạch, `cargo fmt`, Clippy với `-D warnings` và doctest đều qua. Có **382** test Rust mặc định, **386** khi bật đủ tính năng và **86** test Python đạt. Hai tập Rust chồng lấp. Bốn test bổ sung kiểm dữ liệu trên dây, vị trí và vai trò tham số. [Danh sách test Rust](../evidence/g9/71f3c4b/g9.8/features.json) tách 15 ca cần chạy bằng lệnh riêng.

**Chạy lại từ đầu sau khi sửa MAP-96.** Khi kiểm thử bản `ef71c74`, fixture cũ dùng format 8 làm phiên bản lạ. Gateway G9.8 nhận format này, mở listener và ca chờ từ chối hết hạn sau 15 giây. D chuyển sang `4294967295` (giá trị u32 hợp lệ chưa được hỗ trợ) ở `8ac01d1`. Mã Rust và điều kiện từ chối giữ nguyên. Hồ sơ S6 chỉ lấy từ bản ghép mới `71f3c4b`.

**Ứng dụng cũ và image.** Đã kiểm các format 1–8 trên [hai image](../evidence/g9/71f3c4b/g9.8/images.json), một bản dựng từ nguồn và một bản đóng gói Release ngoại tuyến. Số lượt chính trên mỗi image lần lượt là 30, 84, 180, 324, 420, 516, 660 và 756. Từ format 5 mỗi ma trận còn có 16 lượt CTE riêng. Lần khởi tạo đầu cho format 4 trên image nguồn gặp cổng loopback bận trước khi chạy truy vấn. Thử lại trên cùng ID thành công. Mỗi lần so dùng mã băm và dữ liệu riêng của format đó. Không cộng các lượt kiểm image vào 756 lượt chính.

**Các lần phải chạy lại.** [Lịch sử](../evidence/g9/71f3c4b/regression/checks.json) giữ mã thoát và mã băm log cho từng lần. Không sửa mã, ngưỡng hoặc cỡ mẫu giữa các lần trên `71f3c4b`.

- `g8-quick` chưa quan sát được đồng thời một phiên hợp lệ và một kết nối trước đăng nhập trong lần đầu. Khi giảm số tác vụ đồng thời, cả hai profile đều qua. Các bộ đầy đủ G8 và G8.1 cũng qua. Dữ liệu chưa đủ để quy lỗi cho môi trường.
- Lần đầu `quick` [dừng sau 19/32 trường hợp](../evidence/g9/71f3c4b/g9.8/retries/quick-1/progress.json). Binary đối chứng G7 trả 50002 khi khởi động 10 client trên trang đầu của tập một triệu đơn. Đã chạy lại độc lập [đủ 32/32](../evidence/g9/71f3c4b/regression/quick/result.json) sau khi các bộ ứng dụng kết thúc. Đây là bài kiểm nhanh không tính điểm.

### LOAD-01

**REG-98 chưa niêm phong.** Lần gần nhất của 52/53 bước đạt. Bước còn mở là `default`. Mỗi cấu hình chạy ba lượt cho từng mức 1, 5 và 10 client. Từng lượt phải có chênh lệch p95 truy vấn nhỏ giữa gateway và đường đối chứng trực tiếp tối đa 10 ms. Tất cả lượt đều không có lỗi kiểm dữ liệu, không còn phiên sau khi kết thúc. Phép đo này gồm hai đường client và chi phí kết nối với dịch vụ. Không thể tách riêng thời gian compiler chỉ từ các con số này.

| Cấu hình theo thứ tự chạy | Làm nóng / đo (giây) | Lượt vượt 10 ms | Chênh lệch lớn nhất |
|---|---:|---:|---:|
| [Mặc định, lần 1](../evidence/g9/71f3c4b/g9.8/retries/default-1.json) | 1 / 4 | 1/9 | 23,807 ms |
| [CI](../evidence/g9/71f3c4b/g9.8/retries/ci-1.json) | 3 / 8 | 0/9 | 8,666 ms |
| [Mặc định, lần 2](../evidence/g9/71f3c4b/g9.8/retries/default-2.json) | 1 / 4 | 1/9 | 20,116 ms |
| [Mặc định, lần 3](../evidence/g9/71f3c4b/g9.8/retries/default-3.json) | 1 / 4 | 4/9 | 17,180 ms |

Cả ba lần mặc định đều có lượt vượt ngưỡng ở 10 client. Lần cuối còn vượt ở 1 và 5 client. Tổng cộng có 6/27 lượt vượt ngưỡng. D giữ cả bốn báo cáo để A và C có thể phân tách chi phí ở client, TDS và PG khi chẩn đoán tiếp. Cần đo đối chứng cùng điều kiện trước khi kết luận có hồi quy do thay đổi G9.8. Không dùng kết quả CI để thay thế cấu hình mặc định.

[Bộ kiểm](verify.py) với `--evidence-only` trả 0 sau khi đối chiếu 118 tệp kết quả ứng dụng và kiểm bổ sung cùng 51 tệp hồi quy. Chế độ nghiệm thu trả 1 với thông báo `REG-98 remains open for default`. [Hướng dẫn chạy](runbook.md#kiểm-hồ-sơ-ngoại-tuyến).

## Phạm vi tiếp theo

Giữ một SELECT chỉ đọc, một mức khối con mới, tối đa ba khối và một cạnh nhân hàng. Mỗi hồ sơ cần khóa, FK và kiểu đã khai báo. Khi thêm chức năng, ưu tiên truy vấn có dữ liệu kiểm độc lập cho nhiều collection, biểu thức ngày giờ, số học decimal, danh sách tham số lớn và collation. Chưa hỗ trợ SaveChanges, DML, migration, transaction của client, MARS, split query hoặc stored procedure nghiệp vụ. Chưa kết luận tương thích tổng quát với MSSQL. Hoãn PERF-08, không chạy 207 đường, staging mở 0/11, giữ Q-01/Q-03/Q-04.
