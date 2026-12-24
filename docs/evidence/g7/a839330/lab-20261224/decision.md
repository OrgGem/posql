# G7 · Quyết định trong lab ngày 24-12-2026

**Đạt 11/12 tiêu chí lab trên `a83933099b04533c0b5454f909581b015a07ba4f`. Giữ G6 `22b6e86` làm mốc lab. Chưa đạt REG-07.** Chỉ áp dụng cho dữ liệu tổng hợp. Staging giữ mở 0/11. [Phiếu đầu vào](../../../../g4/inputs.md) chờ Q-01, Q-03 và Q-04.

- [REG-07](legacy/reg/result.json) gồm 27 đường 256 khách, [24 đường phân trang](legacy/pages/result.json), [6 đường cùng RPC](compat/result.json) và hai bộ hiệu chuẩn. Kết quả **chưa đạt**.
- [LOAD-07](sales/result.json) gồm 24 đường đo đơn hàng. Kết quả đạt. Δ p95 cao nhất 60,275 và 34,720 ms tại cỡ 256 và 1.000.
- [BACK-07](lab.json) khôi phục 256 khách sau 525,456 ms, rút hết phiên sau 557,882 ms. Xác minh 11 RPC đọc 2.501 khách, không còn khóa hoặc phiên thử.

- LOAD-06 p95 rows=256 clients=1 trial=1
- LOAD-06 rate rows=256 clients=1 trial=1

[Manifest](manifest.json) ghi phiên bản, mã băm và quyết định cho từng bộ. [Báo cáo](../../../../g7/results-a839330.md) giữ đủ 93 đường theo lịch và 0 đường hiệu chuẩn bổ sung.
