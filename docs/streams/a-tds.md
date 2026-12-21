# Luồng A · TDS và phiên

**Phụ trách** `crates/posql-tds` và phần xác thực, quản lý phiên trong `crates/posql-server`. Người nhận việc ghi tên và mã việc ở mục bàn giao.

**Đầu vào** Bộ client và CA thử nghiệm từ D. Dùng schema và hàng RPC-01 giả lập khi C chưa sẵn sàng.

**Đầu ra** Giao hồ sơ kết nối và loại token cho D, QueryRequest cùng cờ phiên cho B, tín hiệu hủy và vòng đời phiên cho C.

## Hàng đợi

| Việc | Trạng thái | Đầu vào cần có | Đầu ra nghiệm thu | Ca liên quan |
|---|---|---|---|---|
| A0 | Đạt trong lab | Phiên bản client từ D0 để chốt | P1 · Rà soát MIT của mssql-mock-tds, chọn codec TDS và mô tả handshake và lệnh driver tự gửi. Gửi mẫu request cho B | NET-01, NET-02 |
| A1 | Đạt trong lab | A0, D0. Dùng executor giả trước C1 | P1/P4/P5 · PRELOGIN, tokio-native-tls, LOGIN7, SQLBatch, lỗi login, trả metadata và hàng qua driver. Kiểm tra cả gói tin bị phân mảnh | NET-01, NET-02, SEL-01–03, ERR-01 |
| A2 | Đạt trong lab | A1, hợp đồng bind của B2 | RPC theo tên và ID, NULL, token kết thúc, lỗi bind và kiểu không hỗ trợ. Kiểm tra truy vấn tiếp theo trên cùng phiên | RPC-01, RPC-02, REJ-01, REJ-02 |
| A3 | Đạt trong lab | A2, C2 | ATTENTION, deadline, disconnect và dọn trạng thái. Báo cho D phạm vi tái sử dụng phiên đã chứng minh | SES-01, ERR-02 |
| A4 | Dự kiến | A3, Q-01 với D, hủy PG qua TLS từ C | [Kế hoạch G4](../g4.md) · Chốt hồ sơ client, hủy an toàn và diễn tập dừng nhận phiên | TDS-04, CAN-04, OPS-04 |

Số cuối của mã việc là số mốc. Có thể chuẩn bị với dữ liệu mẫu trước khi ghép. Xem [điều kiện qua mốc](../plan.md), [hợp đồng](../contracts.md) và [mã ca G1–G3](../acceptance.md). G4 dùng [ma trận nghiệm thu riêng](../g4/acceptance.md).

## Kế hoạch G4

Các việc sau mới ở mức kế hoạch, chưa triển khai hoặc nghiệm thu.

1. **A4.1 · Tuần 1 · TDS-04.** A phụ trách giao thức và phiên, cùng D giải quyết Q-01. Nhận phiên bản driver, cấu hình TLS, đăng nhập và lệnh khởi tạo đã lọc. Ghi hồ sơ vào `docs/contracts.md` và ca tái hiện tại `tests/clients/dotnet/`. Đạt khi client hợp lệ đọc được dữ liệu, còn chứng chỉ sai tên và database ngoài quyền đều bị từ chối.
2. **A4.2 · Tuần 2–3 · CAN-04.** Theo hồ sơ A4.1, kiểm tra giới hạn gói, xác thực và quyền chỉ đọc trong `crates/posql-tds/`. Phối hợp C hủy lệnh PG qua TLS tại `crates/posql-server/src/stream.rs` khi client ngừng đọc. Phải dừng lệnh đúng hạn, gửi ACK khi an toàn hoặc đóng phiên nếu ghi dở, giữ phiên khác độc lập và tránh lộ bí mật trong log.
3. **A4.3 · Tuần 4–6 · OPS-04.** Sau CAN-04, áp dụng ngân sách kết nối và thời hạn đã duyệt ở `crates/posql-server/src/main.rs`. Diễn tập trên staging việc từ chối phiên vượt trần, dừng nhận phiên mới và giải phóng phiên cũ đúng hạn. Giao D log đã lọc, số phiên và thời gian đo để ghi nhận trong `docs/evidence/g4/`. Nếu rò dữ liệu, còn lệnh PG quá hạn hoặc vượt trần, dừng thử và khôi phục cấu hình trước đó.

## Bàn giao mới nhất

**21-12-2026 · A3 · Đã nghiệm thu trong lab · v0.3 · TDS 7.4.** `ResponseWriter` trong `crates/posql-tds/src/response.rs` gửi ngay hàng đầu tiên. Các hàng sau được ghép vào gói tối đa 4.096 byte. Bộ đệm chỉ giữ phần gói chưa gửi và một token giới hạn theo schema, tối đa 32 cột. Chỉ gói cuối bật EOM.

- SQLBatch và RPC dùng cùng `DONE_ATTN` khi hủy. Sau lỗi do backend, gateway gửi `ERROR` và `DONE` hoặc `DONEPROC` với cờ lỗi, kể cả khi đã trả một phần dữ liệu. Khi lỗi ghi hoặc timeout ngay giữa gói, đóng kết nối để tránh mất đồng bộ.
- `cargo test --locked -p posql-tds` đạt 15 test, trong đó 6 test của bộ ghi kiểm tra tập rỗng, phân gói, ACK khi hủy, lỗi từng phần, giới hạn cột và ngắt kênh. Clippy không có cảnh báo.
- D xác nhận SES-01 và ERR-02 qua SqlClient trong [ma trận](../acceptance.md). Không dùng lại phiên đã hủy, cần kết nối lại. Sau khi hủy, phiên khác đọc đúng dữ liệu và PG không còn lệnh chờ khóa. Bài kiểm tra hết hạn riêng xác nhận 50002 sau khoảng 5 giây.
- **Bàn giao cho A và D.** Tái hiện bằng `python3 tests/smoke.py`. Kiểm tra `pg_cancel_sent=true`, lần đọc của phiên còn lại và kết quả kiểm tra dọn phiên. Bắt đầu tại `crates/posql-server/src/stream.rs` nếu cần xử lý hủy khi bộ ghi TLS bị chặn. Hiện ACK có thể trễ hoặc không đến nếu phải đóng kết nối do quá hạn. Trước khi mở rộng hồ sơ client, D cung cấp thiết lập thật theo Q-01. A kiểm tra lại gói khởi tạo, ATTENTION và cách client kết nối lại.

### Bàn giao trước

**21-12-2026 · PoC Rust · hợp đồng v0.2.** TDS 7.4 và TLS 1.2 qua SqlClient đã chạy. SQLBatch nhiều gói dùng trạng thái 0x04 và sp_executesql dùng cờ 0x02. Lỗi 50001 cho phép đọc tiếp, 50002 đóng phiên.

Bằng chứng từ `cargo test --workspace --locked` và `python3 tests/smoke.py`. Xem [ma trận](../acceptance.md) và [bảng điều phối](../status.md). Ghi lần cập nhật mới ở trên theo [mẫu bàn giao](../coordination.md).
