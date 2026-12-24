# G7 · Theo dõi bản f31d5a7

**Chưa chấm xong.** Đang chạy lại đủ 93 đường với cùng tiêu chí. Giữ G6 làm mốc lab tới khi có đủ 12 mã trên cùng SHA. Staging vẫn mở 0/11.

| Bản | Trạng thái |
|---|---|
| [519a6cc](results-519a6cc.md) | 10/12 tiêu chí. Ba lượt vượt ngưỡng độ trễ |
| [a839330](results-a839330.md) | 11/12 tiêu chí. LOAD-07 đạt cả 12 cặp. REG-07 không đạt ở lượt 1, trang 256 hàng, một phiên |
| `f31d5a7` | Đạt 90 test Rust thường, 33 test Python, fmt và Clippy. Đang kiểm tra tích hợp, image và hiệu năng |

## Bốn điểm cần rà soát

- [A](../streams/a-tds.md) mượn schema của QueryPlan, kiểm soát biên gói 4.096 byte, vẫn gửi ngay hàng đầu.
- [B](../streams/b-compiler.md) giữ phiên bản compiler sau vòng đầu. Đối chiếu TOP và thứ tự bind. Chưa có căn cứ gán lượt chậm cho compiler.
- [C](../streams/c-postgres.md) giữ chỗ theo dung lượng khả dụng của kênh và bỏ tính thời gian mỗi hàng khi tắt chẩn đoán. Kiểm việc trả chỗ khi dừng sớm.
- [D](../streams/d-integration.md) thêm một ca chẩn đoán phân trang ở một phiên, cỡ 256. [Lịch chính thức](benchmark.md) và [ngưỡng](acceptance.md) không đổi.
