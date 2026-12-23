# G6 · Kết quả phân trang Customers

**Đạt 10/10 tiêu chí trong lab Customers.** Giữ `22b6e86` làm mốc kỹ thuật G6. Ở 10 phiên, p95 cho cả 2.501 hàng là **35,262–36,112 ms** với cỡ 1.000 và **66,632–67,542 ms** với cỡ 256. Trong bài hồi quy đọc 256 hàng, p99 ở 10 phiên giảm 0,51–10,75% so với G5 đo cùng lượt. Kết quả này chỉ áp dụng cho cấu hình lab.

**Staging tiếp tục để mở, 0/11 ca xác nhận.** Chỉ dùng Customers tổng hợp, PostgreSQL 17.12 tạm và SqlClient 6.1.8. Q-01, Q-03 và Q-04 vẫn cần thông tin từ ứng dụng và vận hành. Chưa đối chiếu với SQL Server.

**Phạm vi phiên bản.** [Kế hoạch trên GitHub](https://github.com/OrgGem/posql/commit/14f35f40ef40eead74587e075cf4c401c0c87ccc) đã qua [ba job CI](https://github.com/OrgGem/posql/actions/runs/51385082488). Mã và test G6 được ghép riêng tại `22b6e86` và chạy từ checkout sạch. Đối chứng là [G5](https://github.com/OrgGem/posql/commit/316658d64fc55ce024c7e118ed583d2226f46cd1). Xem [hướng dẫn tái hiện](benchmark.md), [tiêu chí cố định](acceptance.md) và [quyết định](../evidence/g6/22b6e86/lab-20261223/decision.md).

## Kết quả từng mã

| Mã | Kết quả | Phép kiểm và bằng chứng |
|---|---|---|
| PAGE-06 | Đạt | [SqlClient](../evidence/g6/22b6e86/lab-20261223/lab.json) xác nhận 2.501 hàng đúng giá trị và thứ tự, hai chiều, cỡ 1/16/255/256/257/1.000. Đổi cỡ và kết nối giữa các trang, hai client ngược chiều, khóa biên, tập rỗng và trang vừa đầy đều đúng |
| PLAN-06 | Đạt | [Compiler và PG](../streams/c-postgres.md) dùng `$1` cho TOP, giữ thứ tự khi RPC gửi đảo hoặc dùng lặp tham số. Truy vấn có WHERE chỉ cần chuẩn bị lại sau đổi dạng SQL hoặc định danh bảng. Có sáu EXPLAIN và kiểm tra tên statement thật |
| REJ-06 | Đạt | [22 yêu cầu](../streams/b-compiler.md) bị chặn bằng 50001. Đúng hai lần thực thi hợp lệ và ba hàng trong cả nhóm đối chứng. Đọc tiếp được trên cùng phiên. Truy vấn cũ vượt giới hạn vẫn gặp 50002 sau 1.000 hàng |
| LIVE-06 | Đạt | Sau commit từ kết nối khác, trang sau mốc 3 trả 4 và 5 với tên vừa đổi, rồi trang rỗng. Bảy ca sai quyền, schema, metadata hoặc mapping đều bị chặn ngay cả khi trang rỗng. Không giữ khóa qua hai trang |
| TDS-06 | Đạt | [Byte theo trang](../streams/a-tds.md) khớp với G5. Giữ cờ kết thúc, metadata và số hàng. Lỗi UTF-16 trên Id 4 sau khi đã nhận Id 3 không làm mốc đã xác nhận tiến từ 2 lên 3 |
| CAN-06 | Đạt | [Nhật ký](../evidence/g6/22b6e86/lab-20261223/checks.log) ghi hủy 0,109 giây và mất client 0,105 giây khi vừa chờ ghi TLS vừa chờ khóa PG. Phiên khác vẫn đọc giảm dần. CAN-04 lần lượt 0,146 và 0,103 giây. Sai CA, sai tên và tắt TLS đều không hạ mức bảo vệ |
| REG-06 | Đạt | 27/27 đường, 9/9 cặp đạt. P95 đọc đủ tăng nhiều nhất 1,19%, p99 tăng nhiều nhất 2,40%. Chênh lệch p95 truy vấn nhỏ lớn nhất 1,846 ms |
| LOAD-06 | Đạt | 24/24 đường, 12/12 cặp đạt. P95 cả lượt duyệt tăng nhiều nhất 0,79%, tốc độ giảm nhiều nhất 1,06%. Đã đối chiếu số trang và số hàng với bộ đếm tại gateway |
| OPS-06 | Đạt | [Hai image](../evidence/g6/22b6e86/lab-20261223/images.log), tiến trình không đặc quyền, SIGTERM, kiểm tra sức chứa và dọn phiên. Image build từ mã đọc được qua TLS cả hai chặng. Tất cả lượt đo về 0 phiên thử trong 5 giây |
| BACK-06 | Đạt | Ngừng mẫu TOP tham số. G6 báo readiness 503 và ngừng nhận kết nối. G5 đọc lại đủ 256 hàng sau 357,8 ms, G6 kết thúc sau 373,9 ms kể từ SIGTERM. Duyệt lại 2.501 hàng bằng TOP hằng trên G5 trong 11 request, còn 0 phiên và 0 khóa thử |

## Hồi quy từ checkout sạch

- [Nhật ký đầy đủ](../evidence/g6/22b6e86/lab-20261223/checks.log) ghi fmt, Clippy, 64/64 unit test Rust thường, doc test và 21/21 test Python. Cả bốn ca Rust tách riêng đều được chạy gồm đo compiler Release, CAN-04, CAN-06 và tích hợp phân trang PG. Đã chạy bộ ghi TDS trong bộ nhớ và TLS, kiểm tra PostgreSQL, SQL tham chiếu và actionlint cho cả ba workflow.
- [16 ca qua driver và LOAD-01](../acceptance.md) được chạy lại. Độ lệch p95 truy vấn nhỏ lớn nhất là 3,857 ms với [cấu hình mặc định](../evidence/g6/22b6e86/lab-20261223/load-legacy.json) và 1,768 ms với [cấu hình CI](../evidence/g6/22b6e86/lab-20261223/load-ci.json). Cả hai có 9/9 cặp dưới giới hạn 10 ms.
- Hồi quy G4/G5 gồm hai phiên bản, [12 ca chẩn đoán và BACK-05](../evidence/g6/22b6e86/lab-20261223/legacy-lab.json), [15 đường kiểm tra cỡ kết quả](../evidence/g6/22b6e86/lab-20261223/legacy-probe/manifest.json). Trong các tệp lịch sử này, nhãn `g5` của bộ chạy cũ chỉ vị trí ứng viên `22b6e86` so với G4. Các bài G6 bên dưới dùng đúng cặp G5 và G6.
- [Chẩn đoán bốn đường](../evidence/g6/22b6e86/lab-20261223/probe/trials.jsonl) trên một phiên xác nhận hai lần chuẩn bị SELECT mỗi lượt duyệt, lần đầu và lần đầu có WHERE. Từ trang kế tiếp, kể cả trang rỗng, chỉ đổi giá trị. [Chín đường nhanh](../evidence/g6/22b6e86/lab-20261223/quick/trials.jsonl) kiểm tra đồng bộ và bộ đếm trước khi đo dài.

## Kiểm tra trước khi đo

Trên cùng máy, cả ba cặp [chạy hai bản G5](../evidence/g6/22b6e86/lab-20261223/aa01/result.json) tại 10 phiên đều đạt giới hạn ±5%. Chênh lệch p95 lần lượt là +1,71%, -0,09%, -0,61%. Hai bài dưới dùng cùng đối chứng. Mã băm hai binary trùng giữa lần kiểm tra chức năng và hai bài tải. Client chức năng dùng Debug, hai bài tải dùng cùng client Release. Mỗi đường qua PoSQL khởi động một tiến trình gateway mới. Các đường chạy nối tiếp.

## REG-06 · Giữ hiệu năng truy vấn cũ

**Đạt.** [Lịch và môi trường](../evidence/g6/22b6e86/lab-20261223/reg/manifest.json) · [Số đo từng đường](../evidence/g6/22b6e86/lab-20261223/reg/trials.jsonl) · [Chấm theo cặp](../evidence/g6/22b6e86/lab-20261223/reg/result.json).

27 đường trong 162,6 phút. Có 26.638.894 truy vấn đã đối chiếu, gồm 5.787.678 truy vấn qua G6. Ít nhất 136.751 mẫu mỗi loại trên mỗi đường. Không gộp phân vị giữa các lượt. Các cột thời gian dùng ms. Tỷ số và mức thay đổi lấy G5 cùng lượt làm mốc.

Đo xen kẽ truy vấn một hàng và truy vấn 256 hàng trên bảng 256 hàng. Các cột p95 và p99 dưới đây tính đến khi đọc đủ 256 hàng và đóng reader. Δ nhỏ là p95 truy vấn một hàng qua G6 trừ p95 qua PG trực tiếp.

| Phiên | Lượt | p95 PG | p95 G5 | p95 G6 | Đổi p95 | p99 G5 | p99 G6 | Đổi p99 | Δ nhỏ |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 1 | 0,665 | 2,108 | 2,007 | -4,79% | 2,902 | 2,687 | -7,41% | 0,281 |
| 1 | 2 | 0,607 | 2,070 | 1,979 | -4,40% | 2,925 | 2,891 | -1,16% | 0,304 |
| 1 | 3 | 0,607 | 2,063 | 1,986 | -3,73% | 2,955 | 2,802 | -5,18% | 0,315 |
| 5 | 1 | 1,435 | 4,116 | 4,124 | +0,19% | 5,002 | 5,122 | +2,40% | 0,951 |
| 5 | 2 | 1,413 | 4,155 | 4,102 | -1,28% | 5,232 | 4,982 | -4,78% | 0,969 |
| 5 | 3 | 1,348 | 4,141 | 3,961 | -4,35% | 5,381 | 4,671 | -13,19% | 0,942 |
| 10 | 1 | 1,900 | 6,193 | 6,267 | +1,19% | 8,961 | 8,915 | -0,51% | 1,846 |
| 10 | 2 | 1,984 | 6,269 | 6,092 | -2,82% | 8,933 | 7,973 | -10,75% | 1,682 |
| 10 | 3 | 1,986 | 6,172 | 6,051 | -1,96% | 8,385 | 7,953 | -5,15% | 1,659 |

Tỷ số R bằng G6 chia G5, so trên giá trị chưa làm tròn. Cột hàng đầu là p95 đến hàng đầu. CPU dùng giây trên 1.000 hàng đã kiểm tra.

| Phiên | Lượt | R hàng đầu | R thông lượng | R đỉnh RSS | R CPU |
|---:|---:|---:|---:|---:|---:|
| 1 | 1 | 0,9552 | 1,0341 | 1,0170 | 0,9773 |
| 1 | 2 | 0,9607 | 1,0277 | 1,0021 | 0,9758 |
| 1 | 3 | 0,9674 | 1,0301 | 1,0074 | 0,9581 |
| 5 | 1 | 1,0000 | 1,0036 | 1,0079 | 0,9938 |
| 5 | 2 | 0,9854 | 1,0062 | 0,9931 | 0,9945 |
| 5 | 3 | 0,9535 | 1,0291 | 1,0127 | 0,9862 |
| 10 | 1 | 1,0143 | 0,9863 | 0,9904 | 1,0060 |
| 10 | 2 | 0,9704 | 1,0134 | 1,0009 | 1,0098 |
| 10 | 3 | 0,9809 | 1,0067 | 0,9991 | 0,9928 |

**Theo dõi p99.** Ở 5 phiên lượt 1, p99 tăng 2,40% từ 5,002 lên 5,122 ms. Tại 10 phiên lượt 1, p95 tăng 1,19% và tốc độ giảm 1,37%. Giữ cả hai lượt trong báo cáo. Chưa đủ dữ liệu để gán chênh lệch này cho một thay đổi trong compiler.

## LOAD-06 · Thời gian duyệt đủ 2.501 hàng

**Đạt.** [Lịch và môi trường](../evidence/g6/22b6e86/lab-20261223/pages/manifest.json) · [Số đo từng đường](../evidence/g6/22b6e86/lab-20261223/pages/trials.jsonl) · [Chấm theo cặp](../evidence/g6/22b6e86/lab-20261223/pages/result.json).

24 đường trong 30,4 phút. Có 240.963 lượt duyệt, tương ứng 1.520.072 request và 602.648.463 hàng đã kiểm tra. Ít nhất 2.723 mẫu mỗi loại trên mỗi đường. Không gộp phân vị giữa các lượt. Các cột thời gian dùng ms. Tỷ số và mức thay đổi lấy G5 cùng lượt làm mốc.

G5 gửi TOP hằng bằng SQLBatch ở trang đầu, G6 dùng RPC với TOP tham số. Từ trang thứ hai, cả hai gửi RPC. Tính từ đầu truy vấn đầu tiên tới khi đóng reader của trang rỗng. Mỗi lượt duyệt có 11 request ở cỡ 256 hoặc 4 request ở cỡ 1.000. Tốc độ là số lượt duyệt trọn vẹn mỗi giây.

| Cỡ | Phiên | Lượt | p95 G5 | p95 G6 | Đổi p95 | p99 G6 | Tốc độ G5 | Tốc độ G6 | Đổi tốc độ |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 1 | 1 | 34,325 | 24,962 | -27,28% | 32,612 | 45,4 | 48,0 | +5,88% |
| 256 | 1 | 2 | 23,489 | 23,010 | -2,04% | 24,846 | 49,3 | 50,2 | +1,99% |
| 256 | 1 | 3 | 22,960 | 21,741 | -5,31% | 23,137 | 51,4 | 52,5 | +2,11% |
| 256 | 10 | 1 | 70,658 | 66,632 | -5,70% | 72,186 | 168,6 | 172,1 | +2,10% |
| 256 | 10 | 2 | 67,050 | 67,542 | +0,73% | 73,035 | 172,3 | 170,8 | -0,87% |
| 256 | 10 | 3 | 67,020 | 67,106 | +0,13% | 72,326 | 171,2 | 171,8 | +0,37% |
| 1.000 | 1 | 1 | 11,308 | 11,392 | +0,74% | 13,647 | 103,0 | 101,9 | -1,06% |
| 1.000 | 1 | 2 | 11,268 | 11,340 | +0,64% | 13,303 | 102,2 | 102,0 | -0,16% |
| 1.000 | 1 | 3 | 11,168 | 11,215 | +0,42% | 12,326 | 102,3 | 102,9 | +0,54% |
| 1.000 | 10 | 1 | 35,511 | 35,262 | -0,70% | 39,095 | 347,5 | 350,5 | +0,85% |
| 1.000 | 10 | 2 | 36,388 | 36,112 | -0,76% | 40,783 | 342,1 | 344,5 | +0,69% |
| 1.000 | 10 | 3 | 35,532 | 35,813 | +0,79% | 39,645 | 346,4 | 345,5 | -0,26% |

**Đọc bảng.** Mỗi cặp được xét riêng với trần R p95 là 1,10 và sàn R tốc độ là 0,90. P99 là số liệu chẩn đoán. Phép đo bao gồm khác biệt cách gửi câu đầu và thời gian đọc kết quả, nên chưa thể quy chênh lệch cho riêng compiler hoặc PG.

**Điểm cần theo dõi.** Ở cỡ 256, một phiên lượt 1 có p95 G5 cao hơn rõ rệt so với hai lượt sau. Giữ nguyên cặp này, không dùng mức giảm 27,28% để dự báo cho ứng dụng. Ở cỡ 1.000, mức thay đổi p95 của cả sáu cặp nằm trong ±1%. Trên bộ dữ liệu này, cỡ lớn giúp giảm số lần gọi từ 11 xuống 4, cả G5 và G6 đều hưởng lợi. Khi chốt Q-01 cần thử lại trên độ rộng hàng và kiểu lọc thực tế.

## Giới hạn và bàn giao

- Cả hai bài đo dài dùng TLS phía TDS và PG loopback trong lab. Kiểm tra chức năng và diễn tập quay lui dùng TLS hai chặng. [Ca hủy có chỉ mục riêng](../streams/a-tds.md) để tạo tình huống đã nhận một phần kết quả trước khi chờ khóa. Các bài đo tốc độ không dùng chỉ mục đó.
- Kết quả mỗi lần đọc phản ánh một giao dịch riêng. Chỉ xác nhận đọc đủ từng khóa đúng một lần khi dữ liệu ổn định. Client giữ mốc của trang cuối hoàn tất và không tự phát lại lệnh. Chưa hỗ trợ nhảy trực tiếp đến số trang hay giữ cùng ảnh chụp trên nhiều trang.
- [A](../streams/a-tds.md) giữ phép thử gói và đường hủy. [B](../streams/b-compiler.md) giữ kiểm tra tham số, thứ tự, alias và giới hạn. [C](../streams/c-postgres.md) giữ kiểm tra quyền và câu lệnh theo phiên. [D](../streams/d-integration.md) giữ client, bộ đo, kiểm tra lại phiên bản và quyết định theo SHA.
