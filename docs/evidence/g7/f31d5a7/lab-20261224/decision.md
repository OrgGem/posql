# G7 · Quyết định trong lab ngày 24-12-2026

**Đạt 12/12 tiêu chí lab trên `f31d5a7104647da5bb353f3414889f4907f4f028`. G7 là mốc lab mới. Giữ G6 `22b6e86` để quay lui.** Chỉ áp dụng cho dữ liệu tổng hợp. Staging giữ mở 0/11. [Phiếu đầu vào](../../../../g4/inputs.md) chờ Q-01, Q-03 và Q-04.

- [REG-07](legacy/reg/result.json) gồm 27 đường 256 khách, [24 đường phân trang](legacy/pages/result.json), [6 đường cùng RPC](compat/result.json) và hai bộ hiệu chuẩn. Kết quả đạt.
- [LOAD-07](sales/result.json) gồm 24 đường đo đơn hàng. Kết quả đạt. Δ p95 cao nhất 62,378 và 33,955 ms tại cỡ 256 và 1.000.
- [BACK-07](lab.json) khôi phục 256 khách sau 410,916 ms, rút hết phiên sau 426,986 ms. Xác minh 11 RPC đọc 2.501 khách, không còn khóa hoặc phiên thử.

Mọi lượt đều đạt các điều kiện đã khóa trước khi phát triển.

[Manifest](manifest.json) ghi phiên bản, mã băm và quyết định cho từng bộ. [Báo cáo](../../../../g7/results.md) giữ đủ 93 đường theo lịch với cả hai hiệu chuẩn đạt ngay lần đầu.
