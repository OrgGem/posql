# Quyết định G5 · 23-12-2026 UTC

**Giữ `87487c0bfa458ddb8a25e2f6fb5bc643122c544f` làm mốc lab Customers.** Mốc cũ để phục hồi là `753cbb18b086a13251af773b3f97837cd030e13e`. [Tiêu chí](../../../../g5/acceptance.md) được ghi nhận trước khi đo tại `af49a02eeac48136142840b63aea912c981af86d`. [Báo cáo theo từng mã](../../../../g5/results.md) giải thích phạm vi, phương pháp và giới hạn.

| Luồng | Xác nhận trong lab | Quyết định và người nhận |
|---|---|---|
| [A](../../../../streams/a-tds.md) | TDS-05, CAN-05 | Giữ ghi UTF-16 một lượt. Giảm thời gian ghi riêng và CPU. Mức giảm p95 đầu cuối khi chỉ đổi A nằm trong nhiễu. D giữ kiểm tra byte và hủy |
| [B](../../../../streams/b-compiler.md) | ROW-05, PLAN-05 | Khóa hợp đồng v0.4. Giữ compiler hiện tại, không thêm cache. A và C nhận dữ liệu chuẩn |
| [C](../../../../streams/c-postgres.md) | PLAN-05, CAN-05, OPS-05 | Giữ chuẩn bị câu lệnh theo phiên và gửi khóa trước truy vấn catalog. Từng lần đọc phải kiểm tra lại quyền, schema, OID và metadata. A và D giữ bài thử đổi bảng, thu hồi quyền, hủy và dọn |
| [D](../../../../streams/d-integration.md) | BASE-05, PERF-05, TAIL-05, COST-05, OPS-05, BACK-05 | Giữ bộ đo, báo cáo và job thủ công. 27/27 đường hoàn tất. A/B/C dùng G4 khi tái hiện quay lui, dùng đúng binary G5 khi đối chiếu kết quả |

**Điểm theo dõi.** Ở 10 phiên lượt 3, p99 đọc đủ tăng từ 13,505 ms lên 13,999 ms, tương đương 3,7%, dưới trần tăng 10%. Cùng lượt, p95 truy vấn nhỏ tăng từ 3,872 lên 4,052 ms so với G4. Chênh với PG trực tiếp là 2,037 ms, dưới trần 10 ms của LOAD-01. D giữ cả lượt này trong hồ sơ. Nếu tăng tải, A/C/D cần kiểm tra lại phần thời gian sau hàng đầu và biến động p99.

**Khôi phục.** D giữ nguyên hai phiên bản và xác nhận [mã băm](manifest.json). Chuyển việc mở kết nối mới về G4, rút phiên G5 bằng SIGTERM và kiểm tra readiness, thời hạn dừng, số lệnh cùng số phiên PG. Không phát lại yêu cầu dở. [Diễn tập](lab.json) dùng hai role và cổng loopback, TLS hai chặng. Thời gian đã đo không phải cam kết cho ứng dụng.

**Phạm vi.** Chưa chuyển lưu lượng. Q-01, Q-03, Q-04 và 11 ca staging vẫn mở. Không phát hành ứng viên từ workflow đo.
