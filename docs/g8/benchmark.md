# G8 · Đo hồi quy và hiệu quả của ORDER BY

**Thiết kế phép đo, chưa có số liệu G8.** D đề xuất giữ nguyên 93 đường của [G7](../g7/benchmark.md) và thêm 114 đường. Phần mới so sánh trực tiếp hai gateway với cùng driver và cùng dữ liệu, bao gồm trường hợp trang nhỏ có nhiều lượt truy cập bộ đệm hơn. Các ngưỡng chỉ áp dụng trong lab. Chốt trước khi chạy theo [CHG-006](../coordination.md).

## Đối chứng cố định

| Bản | Vai trò |
|---|---|
| G5 · `316658d64fc55ce024c7e118ed583d2226f46cd1` | Đối chứng lịch sử cho 57 đường đầu của bộ G6 |
| G6 · `22b6e86a3d5fd38b75696ad086e4bab64a502e25` | Hiệu chuẩn và so Customers cùng RPC khi bật Sales |
| G7 · `f31d5a7104647da5bb353f3414889f4907f4f028` | [Bản đã chấm](../evidence/g7/f31d5a7/lab-20261224/manifest.json), đối chứng trực tiếp của PERF-08 và đích BACK-08 |
| G8 | Một SHA sạch phát triển từ `11a4113`. Dùng đúng một binary Release xuyên suốt các nhóm. Ghi SHA đầy đủ của tiêu chí và của ứng viên riêng |
| PG trực tiếp | Driver Rust, SQL kiểm soát độc lập. [pg_load](../../crates/posql-postgres/examples/pg_load.rs) giữ nguyên. C đồng bộ [sales_load](../../crates/posql-postgres/examples/sales_load.rs) với thứ tự mới, ghi băm SQL và binary mới |

Dựng checkout và thư mục build riêng, Rust 1.95.0 với Cargo.lock của từng bản. Client .NET SDK 10.0.405, Microsoft.Data.SqlClient 6.1.8, restore locked, build Release. Dùng cùng bản client cho hai vị trí trong mỗi cặp. Ghim [PG 17.12 và cấu hình](plans.md). Ghi CPU, bộ nhớ, cgroup, hệ điều hành, cấu hình PG, image digest, thiết lập TLS, hồ sơ, giới hạn, dữ liệu và SHA-256 của tệp thực thi, bộ chạy, bộ chấm và mẫu SQL. Giữ nguyên phiên bản G5/G6/G7. Tách SHA thực khỏi tên vị trí `g6` hoặc `g7` mà công cụ cũ dùng cho ứng viên.

## Lịch tối thiểu

Một đường đo một phương thức truy cập ở một cấu hình. Một cặp gồm hai đường liên tiếp. Chạy trên máy cô lập, cùng máy và cùng PG trong một cặp, chỉ một đường tại một thời điểm. Tất cả đường được làm nóng 15 giây và đo 60 giây, trừ 27 đường bộ ba làm nóng 60 giây và đo 300 giây.

| Mã | Nhóm | Đường | Thời gian tối thiểu |
|---|---|---:|---:|
| REG-08 | G5/G5, 3 cặp | 6 | 7 phút 30 giây |
| REG-08 | PG, G5 và G8 ở 1, 5, 10 phiên, 3 bộ ba mỗi mức | 27 | 162 phút |
| REG-08 | Phân trang G5/G8, 2 cỡ × 2 mức phiên × 3 cặp | 24 | 30 phút |
| REG-08 | G6/G6 rồi G6/G8 cùng RPC, 3 cặp mỗi nhóm | 12 | 15 phút |
| LOAD-08 | PG trực tiếp và G8 đọc trọn L, 2 cỡ × 2 mức phiên × 3 cặp | 24 | 30 phút |
| PERF-08 | Ba bài hiệu chuẩn G7/G7, mỗi bài 3 cặp | 18 | 22 phút 30 giây |
| PERF-08 | G7/G8 duyệt trọn Customers và Sales nhỏ, 2 tác vụ × 2 cỡ × 2 mức phiên × 3 cặp | 48 | 60 phút |
| PERF-08 | G7/G8 đọc một trang trên M, 4 trang × 2 mức phiên × 3 cặp | 48 | 60 phút |
| **Tổng** | **69 + 24 + 114** | **207** | **6 giờ 27 phút** |

Dự phòng thêm thời gian build, nạp dữ liệu, mở kết nối, dọn, thử lỗi và lưu hồ sơ. [Workflow G7](../../.github/workflows/g7.yml) giới hạn 355 phút. D dự kiến dùng hai job đo thủ công nối tiếp trên máy ổn định, 244 phút 30 giây và 142 phút 30 giây tối thiểu. Tách build và kiểm chức năng trước đó. Chuyển nguyên bộ binary đã băm qua hai job, kiểm lại băm và môi trường trước khi chạy. Không chia hai phía một cặp sang hai job. Có thể chạy hết ở một máy lab riêng. Giữ CI khi push ở chế độ nhanh.

## 93 đường kế thừa

1. Dùng [g6_load.py](../../tests/g6_load.py) với G8 mặc định, G5 và PG loopback theo đúng [quy trình G6](../g6/benchmark.md). Giữ TDS TLS và PG NoTls của phần lịch sử. Áp dụng đầy đủ [REG-06, LOAD-06](../g6/acceptance.md), cả hiệu chuẩn, 10.000 mẫu mỗi loại mỗi đường của bộ ba, p95, p99, thời gian đến hàng đầu, thông lượng, CPU và RSS. Giữ Δ p95 truy vấn nhỏ ≤ 10 ms so với PG. Không đổi lịch, client theo từng mẫu hoặc cách tính số lượt.
2. Dùng [g7_load.py](../../tests/g7_load.py) với G6 và G8 `sales-v2` trên L, xác minh TLS hai chặng. G6/G6 rồi G6/G8 cùng đọc Customers bằng RPC cỡ 256, 10 phiên. Kiểm hiệu chuẩn và 3 cặp, p95 cả lượt G8/G6 ≤ 1,10 và lượt/giây ≥ 0,90. Mỗi đường ít nhất 100 lượt trọn vẹn. Đây là phần cuối của REG-08.
3. LOAD-08 giữ [tác vụ G7](../g7/workload.md) và cách chấm 12 cặp. Mỗi đường ít nhất 100 lượt. p95 cả lượt qua G8 trừ p95 PG trực tiếp cùng cặp ≤ 120 ms khi cỡ 256 hoặc ≤ 50 ms khi cỡ 1.000. Tốc độ G8 ≥ 20% PG. Kiểm đúng tổng như bảng dưới. Cả SQL qua gateway lẫn SQL trực tiếp dùng thứ tự mới. Vì mốc PG đã đổi, không dùng chênh lệch giữa LOAD-07 và LOAD-08 để kết luận G8 nhanh hơn.
4. Chạy riêng `probe` của G6 để xác nhận hai lần chuẩn bị SELECT cho mỗi lượt Customers, dùng lại từ trang thứ ba. Với `probe` của G7, xác nhận đúng ba lần chuẩn bị SELECT trong lượt K1 → J1 → J2 và dùng lại cho các J2 tiếp theo. `quick`, `probe`, EXPLAIN, đo đăng nhập và chẩn đoán nằm ngoài 207 đường.

## PERF-08 · 114 đường mới

**Câu hỏi.** Trên cùng giao thức, thay bản G7 bằng G8 có giảm p95 khi đọc trang lớn và giữ được tốc độ của tác vụ nhỏ hay không? Kết quả phản ánh toàn bộ bản ghép. Khi cần tách riêng chi phí của thay đổi SQL, dùng hai bản trung gian chỉ khác phần compiler trong lượt chẩn đoán, giữ ngoài phép chấm.

| Tác vụ | Hồ sơ, dữ liệu và thao tác tính một lượt | Số yêu cầu và hàng với N lượt |
|---|---|---|
| Customers | `customers-v1`, 2.501 khách, [RPC G6](../g6/workload.md), tăng dần đến trang rỗng | 11N hoặc 4N yêu cầu và 2.501N hàng |
| Sales L | `sales-v2`, 2.501 đơn khớp, K1 rồi J1 và J2 đến trang rỗng | 12N hoặc 5N yêu cầu và 2.502N hàng gồm K1 |
| Sales M | `sales-v2`, [một triệu đơn](plans.md), một RPC cố định J1 hoặc J2 sau 500.000, cỡ 256 hoặc 1.000 | N yêu cầu và 256N hoặc 1.000N hàng. Không có K1 hay trang cuối rỗng |

- **Hiệu chuẩn riêng từng tác vụ.** Trước mỗi nhóm, chạy cùng binary G7 ở hai vị trí A/B, 10 phiên, cỡ 256, trên M dùng `middle256`. Chạy A/B, B/A, A/B. Tỷ số p95 B/A trong [0,90, 1,10] ở cả ba cặp, ít nhất hai cặp trong [0,95, 1,05]. Nếu không ổn định, giữ kết quả và tìm nguyên nhân môi trường. Chưa đủ điều kiện chấm nhóm đó.
- **Đối chiếu.** Lần lượt Customers, L, M. Với Customers và L chọn 256 rồi 1.000. M chọn `first256`, `first1000`, `middle256`, `middle1000`. Mỗi trường hợp chạy 1 rồi 10 phiên. Bắt đầu cặp đầu bằng G7 rồi G8, đảo thứ tự sau mỗi cặp, kể cả khi chuyển tổ hợp. Chốt toàn bộ thứ tự trong manifest. Các cặp hiệu chuẩn có lịch riêng.
- **Điều kiện đồng nhất.** Mở gateway mới cho mỗi đường. Dùng cùng cấu hình được hai bản hỗ trợ, S=16, G8 dùng mặc định P=32 và I=16. PG và TDS đều xác minh TLS, một kết nối mỗi phiên, không pooling hoặc MARS. NOCOUNT OFF. Không gọi probe, lệnh S hoặc EXPLAIN trong cửa sổ đo. Giữ một yêu cầu đang chạy mỗi phiên. Kiểm tra mọi ô, thứ tự và metadata qua client độc lập. Băm trang M một lần trước khi đo theo C8.1. Không ghi dữ liệu hàng vào log.
- **Lấy mẫu.** Đồng bộ client sau khi mở, làm nóng và loại toàn bộ lượt làm nóng. Đo bằng đồng hồ đơn điệu từ trước lệnh đầu tới đóng reader cuối. Hoàn tất lượt đã bắt đầu, dùng thời gian thực khi tính tốc độ. Lấy phân vị theo thứ hạng làm tròn lên trên các lượt của cả đường. Tối thiểu 100 lượt hoàn tất mỗi đường, kể cả hiệu chuẩn. Không lỗi, dở, từ chối hoặc sai bộ đếm. Lưu N, p50/p95/p99, hàng đầu, tốc độ, CPU/1.000 hàng, RSS và số phiên đỉnh. Dưới 1.000 mẫu chỉ dùng p99 để chẩn đoán.
- **Quyết định đề xuất.** Với từng cặp, đặt R bằng p95 G8 chia p95 G7 và T bằng lượt/giây G8 chia lượt/giây G7. Mọi cặp phải có R ≤ 1,10 và T ≥ 0,90. Trên M, mỗi tổ hợp trang và mức phiên còn phải có trung vị của ba R ≤ 0,80, tức giảm ít nhất 20%. Mức này lớn hơn biên nhiễu 10% của phép hiệu chuẩn. Báo riêng cả tám trung vị. Đạt PLAN-08 mà trượt ngưỡng này vẫn chưa đạt PERF-08.

## Công cụ, tính toàn vẹn và tiến độ

D dự kiến bổ sung `tests/g8_lab.py`, `tests/g8_load.py`, `tests/test_g8.py` và `.github/workflows/g8.yml`. [Bàn giao D](../streams/d-integration.md) mô tả cách ghép bộ hiện có. Kiểm các biên chính xác bằng so sánh trước khi làm tròn, thiếu hoặc trùng đường, nhầm phiên bản, lệch thứ tự, sai số hàng, mẫu số 0, số không hữu hạn, gián đoạn và trường hợp một trong tám trung vị trượt.

Lưu dưới `docs/evidence/g8/<sha>/<run-id>/` với `manifest.json`, `functional/`, `plans/`, `legacy/`, `sales/`, `perf/`, `back/`, `result.json` và `decision.md`. Mỗi nhóm ghi một dòng vào `trials.jsonl` sau mỗi đường. Cập nhật `progress.json` nguyên tử sau mỗi đường, mỗi 30 giây và khi dừng. Hiển thị mã bài, đường hiện tại, số hoàn tất trên tổng, pha, số phiên, giờ UTC, thời lượng, dự kiến còn lại và lý do dừng. Lọc theo [quy tắc A](admission.md).

Lần đo bị gián đoạn phải giữ thư mục dở và chạy lại cả tổ hợp bị ảnh hưởng với cùng băm và hiệu chuẩn hợp lệ. Không thay thế lượt trượt ngưỡng bằng lượt chạy lại. Không cộng lượt của các ứng viên khác nhau. Đổi binary, SQL, client, dữ liệu hoặc quy tắc chấm thì khóa lại phiên bản và đo lại toàn bộ. D ghi kết luận cho [từng mã](acceptance.md), gồm giới hạn và người xử lý tiếp.
