# G5 · Thử trước khi chốt phiên bản

Các lần này chạy sau khi push kế hoạch `af49a02`, trên cây làm việc còn thay đổi. Giữ số đo để giải thích quyết định và lỗi. Chỉ dùng [hồ sơ bản đã chốt](../../87487c0/lab-20261223/) để nghiệm thu.

| Tệp | Nội dung và giới hạn |
|---|---|
| [pilot](pilot/error.log) | Lần đầu thử bảng rỗng, client Rust đóng phiên trước khi công cụ đọc số phiên cuối. Chưa có đường hoàn chỉnh. Đã giữ đối tượng Client tới khi nhận DUMP |
| [first-probe](first-probe/trials.jsonl) | Chạy lại 15 đường để kiểm tra dữ liệu. Có job build chạy đồng thời, loại khỏi mọi phép so sánh hiệu năng |
| [first-control](first-control/result.json) | G4 đối chiếu với chính nó, đạt 2/3 cặp trong ±5%. Sau đó bổ sung kiểm tra bộ đếm, trần phiên, ghi nguyên tử và đối chiếu đầu vào. Chạy lại đầy đủ trên checkout sạch |
| [tds-variants.log](tds-variants.log) và [tds.log](tds.log) | Đo riêng bộ ghi. Thứ tự G4, A, A, G4 ở lượt cuối. Xem [diễn giải A](../../../../streams/a-tds.md) |
| [pg-variants.log](pg-variants.log) | Kế hoạch PG và năm cách truy vấn trong [báo cáo C](../../../../streams/c-postgres.md). Dòng số ghi cỡ bảng, vòng, biến thể 0–4, số mẫu và thống kê từng bước. Dấu chấm phẩy ngăn p50 và p95 |
| [first-harness.log](first-harness.log) | Lượt thử C dừng do đọc stdin chặn tác vụ rollback trong runtime đơn luồng. Đổi công cụ thử sang runtime hai worker rồi kiểm tra lại từ đầu trên PG tạm mới |
| [pg-fixtures.log](pg-fixtures.log) và [pg-phase.log](pg-phase.log) | Thử lại trên phiên PG đang mở, đối chiếu bind, metadata, OID, bảng con và quyền. Các dòng thông số theo đơn vị µs, không có SQL của người gọi |
| [49339e0](../../49339e0/lint/checks.log) | Clippy dừng tại `client.prepare(*sql)` trong đối chứng rỗng. Sửa thành `client.prepare(sql)` và bắt đầu lại toàn bộ kiểm tra |
