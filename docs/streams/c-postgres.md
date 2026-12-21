# Luồng C · PostgreSQL và dữ liệu

**Phụ trách** `crates/posql-postgres` và các ca kiểm thử của crate. Người nhận việc ghi tên và mã việc ở mục bàn giao.

**Đầu vào** Dùng plan mẫu RPC-01 và dữ liệu từ [SQL tham chiếu](../examples/pg-reference.sql) khi compiler chưa sẵn sàng.

**Đầu ra** Giao catalog và chính sách kiểu cho B, ResultEvent cùng hành vi hủy cho A, dữ liệu độc lập và cách quan sát PostgreSQL cho D.

## Hàng đợi

| Việc | Trạng thái | Đầu vào cần có | Đầu ra nghiệm thu | Ca liên quan |
|---|---|---|---|---|
| C0 | Đạt trong lab | PG 17 tạm | P3 · Lặp lại fixture bằng role đọc, xác nhận mapping. Gửi snapshot và cách tạo dữ liệu thử đã commit riêng cho SEL-03 | SEL-02, SEL-03 |
| C1 | Đạt trong lab | C0, D0 | P3/P4/P5 · Mở kết nối tokio-postgres với quyền tối thiểu, chạy SELECT, kiểm tra schema, trả hàng và giải phóng tài nguyên | SEL-01–03, ERR-01 |
| C2 | Đạt trong lab | C1, B0 | Bind vị trí có kiểu, tham số NULL, kiểm tra giới hạn UTF-16. So sánh schema trước khi trả metadata | RPC-01, RPC-02, ORD-01, TYPE-01, TYPE-02 |
| C3 | Đạt trong lab | C2, A2 | Hủy lệnh, xử lý thay đổi kiểu, client chậm và lỗi giữa luồng. Đo kết nối và bộ nhớ cùng D | SES-01, SES-02, ERR-02, LOAD-01 |
| C4 | Dự kiến | C3, Q-03, Q-04, CA và hostname staging | [Kế hoạch G4](../g4.md) · Xác minh TLS, ánh xạ, giới hạn kết nối và hủy lệnh trên staging | PG-TLS-04, MAP-04, CAP-04, CAN-04 |

Số cuối của mã việc là số mốc. Có thể chuẩn bị với dữ liệu mẫu trước khi ghép. Xem [điều kiện qua mốc](../plan.md), [hợp đồng](../contracts.md) và [mã ca G1–G3](../acceptance.md). G4 dùng [ma trận nghiệm thu riêng](../g4/acceptance.md).

## Kế hoạch G4

C4 chưa triển khai. Thiếu quyền đọc, CA tin cậy hoặc ngân sách kết nối đã duyệt sẽ chặn nghiệm thu staging.

1. **C4.1 · Tuần 1.** Nhận schema, collation và quyền PostgreSQL từ quản trị viên. Cùng B chốt Q-03, gửi phiên bản ánh xạ và danh sách quyền tối thiểu cho A/D. Với Q-04, cùng D tính trần phiên mỗi replica sau khi trừ kết nối dự phòng và tải khác, kể cả lúc cập nhật phiên bản.
2. **C4.2 · Tuần 2–3.** Tại `crates/posql-postgres/src/lib.rs`, phối hợp A áp dụng TLS cho cả truy vấn và yêu cầu hủy. PG-TLS-04 phải từ chối sai hostname hoặc CA trên cả hai đường. MAP-04 phải phát hiện lệch schema trước khi trả hàng. Cùng D kiểm tra CAP-04 từ chối phiên vượt trần và giải phóng chỗ sau khi đóng.
3. **C4.3 · Tuần 4–6.** Cùng D xây bộ chạy riêng cho staging, tham chiếu `crates/posql-postgres/examples/pg_load.rs` để đo PG trực tiếp. Chỉ chạy `tests/smoke.py` với PG tạm trong lab. CAN-04 phải hủy đúng truy vấn khi chờ khóa, giữ phiên khác hoạt động và không để truy vấn mồ côi. Bàn giao cho D số phiên trước và sau tải, p95, kết quả bốn ca cùng log đã lọc theo revision.

## Bàn giao mới nhất

**21-12-2026 · C3 · Đã nghiệm thu trong lab · v0.3.** Luồng C đã chuyển sang đọc từng hàng qua `RowStream`, kiểm tra `mapping_version` và cấp `Session::cancel_token()` cho luồng A. Mỗi lần đọc phải có chỗ trống trong kênh giới hạn dung lượng. A/D vừa chạy `execute` vừa tiêu thụ hàng, chỉ gửi thành công sau khi hàm trả `Ok(count)` và đã gửi hết hàng. Với truy vấn bảng, chỉ trả `Ok` sau commit. Nếu gặp lỗi muộn, không phát lại dữ liệu. Khi client hủy hoặc ngắt, A/D yêu cầu hủy truy vấn PostgreSQL rồi đóng phiên.

- `cargo test --locked -p posql-postgres` đạt 6/6 unit test. Bốn ca mới dùng luồng giả để kiểm tra kênh đầy, phía nhận biến mất, lỗi sau hàng đầu và ranh giới 1.000/1.001 hàng. `cargo clippy --locked -p posql-postgres --all-targets -- -D warnings` đạt.
- Với `tokio-postgres 0.7.19`, kênh phản hồi trong `client.rs` dùng `mpsc::channel(1)` theo lô thông điệp. `connection.rs` tạm dừng đọc khi kênh đầy. Kích thước lô, bộ đệm socket và bộ nhớ cho giá trị đã giải mã vẫn khác nhau. Ngưỡng 1 MiB là ngân sách ước tính cho dữ liệu hàng TDS, không phải trần RAM của tiến trình.
- `python3 tests/smoke.py` với PostgreSQL 17.12 và SqlClient kiểm tra hủy khi chờ khóa, timeout riêng, thay kiểu SortKey, đọc chậm và lỗi sau 1.000 hàng. Cả SES-01, SES-02 và ERR-02 đều đạt. Trong LOAD-01, số phiên reader quan sát được đúng bằng 1, 5 hoặc 10 khi khởi động và trở về 0 sau từng đường đo. Xem [kết quả tải](../acceptance.md).
- **Bàn giao cho C cùng B/D.** Bắt đầu ở `crates/posql-postgres/src/lib.rs` và `examples/pg_load.rs`. Đối chiếu schema, collation và quyền thật với B theo Q-03. Cùng D chốt ngân sách PG và đo riêng chi phí kiểm tra catalog cho Q-04. Trước khi dùng mạng ngoài loopback cần TLS ở cả kết nối đọc và hủy. Giữ kiểm tra ACCESS SHARE và mapping nếu tối ưu có cache.

### Bàn giao trước

**21-12-2026 · PoC Rust · hợp đồng v0.2.** Đã chạy tokio-postgres với phiên đọc, kiểm tra schema dưới ACCESS SHARE, phát hiện SortKey đổi kiểu và từ chối trả dữ liệu sai. SES-02 đạt.

Bằng chứng từ `cargo test --workspace --locked` và `python3 tests/smoke.py`. Xem [ma trận](../acceptance.md) và [bảng điều phối](../status.md). Ghi lần cập nhật mới ở trên theo [mẫu bàn giao](../coordination.md).
