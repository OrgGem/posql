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
| C4 | Đã ghép trong lab, chờ Q-03 và Q-04 | C3, Q-03, Q-04, CA và hostname staging | [Kế hoạch G4](../g4.md) · Xác minh TLS, ánh xạ, giới hạn kết nối và hủy lệnh trên staging | PG-TLS-04, MAP-04, CAP-04, CAN-04 |
| C5 | Sẵn sàng lập mốc đo | SQL chính xác B5.1, dữ liệu và lịch D5.1 | [Kế hoạch G5](../g5.md) · Đo từng thao tác PG, giảm lượt chuẩn bị dư khi an toàn | PLAN-05, CAN-05, COST-05, OPS-05 |

Số cuối của mã việc là số mốc. Có thể chuẩn bị với dữ liệu mẫu trước khi ghép. Xem [điều kiện qua mốc](../plan.md), [hợp đồng](../contracts.md) và [mã ca G1–G3](../acceptance.md). G4 dùng [ma trận nghiệm thu riêng](../g4/acceptance.md).

## Bàn giao đầu G5

**23-12-2026 · C5 · Sẵn sàng · chưa triển khai.** Bắt đầu từ [G4 trên main](https://github.com/OrgGem/posql/commit/753cbb18b086a13251af773b3f97837cd030e13e), hợp đồng v0.4 và Customers trong lab. Staging tiếp tục để mở. Dùng [phép đo chung](../g5/benchmark.md) và [tiêu chí G5](../g5/acceptance.md).

1. **C5.1 · Tuần 1.** Tại `crates/posql-postgres/src/lib.rs`, đo `checked_customers`, `read_rows`, `forward_rows` và `decode_name`. Ghi riêng thời gian giao dịch, khóa, catalog, chuẩn bị, chờ hàng, chuyển kiểu, chờ chỗ kênh và commit. So SQL ở `examples/pg_load.rs` với SQL của B bằng kế hoạch thực thi trên PG tạm. Thực hiện ngoài cửa sổ nghiệm thu.
2. **C5.2 · Tuần 2.** So G4 gọi `query_one` với hai biến thể độc lập cho CHECK_CUSTOMERS. Thử `query_typed_one` với kiểu INT4, sau đó thử chuẩn bị câu catalog một lần trong phiên. Mỗi lần đọc vẫn phải mở giao dịch chỉ đọc, khóa đúng bảng bằng ONLY, thực thi lại truy vấn catalog, đối chiếu kiểu, khóa chính và quyền trước khi trả dữ liệu. Không lưu kết quả kiểm tra quyền hoặc schema.
3. **C5.3 · Tuần 3–4.** Chỉ khi prepare SELECT còn đáng kể, thử tái dùng một Statement gần nhất trong chính kết nối PG. Khóa theo phiên bản mapping, SQL đã sinh và kiểu bind. Đặt giới hạn byte và bỏ qua lưu khi vượt. Tách giá trị bind mỗi yêu cầu, xác minh metadata kể cả tập rỗng, hủy mục khi lỗi hoặc đóng phiên. Không thay thẳng bằng luồng hàng thiếu metadata khi không có hàng. Không phát lại truy vấn. Nếu thời gian nằm ở chuyển hàng, ưu tiên thử nghiệm kênh cùng A.

**Giao cho B/D.** So sánh số lần prepare, chi phí theo cỡ kết quả, phiên PG và kết quả sau đổi kiểu, mất khóa, cấp dư quyền cột, thu hồi quyền, tạo lại bảng cùng tên và bảng con kế thừa. Chạy `cargo test --locked -p posql-postgres`. A/D chạy hủy, TLS, kiểm tra phiên qua `tests/g4.py` và `tests/smoke.py`. Bất kỳ sai khác quyền hoặc dữ liệu nào đều chặn ghép.

## Kế hoạch G4

Đã triển khai bộ kết nối và kiểm tra quyền cho Customers. Hồ sơ Q-03, Q-04 và CA staging còn chờ xác nhận.

1. **C4.1 · Tuần 1.** Nhận schema, collation và quyền PostgreSQL từ quản trị viên. Cùng B chốt Q-03, gửi phiên bản ánh xạ và danh sách quyền tối thiểu cho A/D. Với Q-04, cùng D tính trần phiên mỗi replica sau khi trừ kết nối dự phòng và tải khác, kể cả lúc cập nhật phiên bản.
2. **C4.2 · Tuần 2–3.** Tại `crates/posql-postgres/src/lib.rs`, phối hợp A áp dụng TLS cho cả truy vấn và yêu cầu hủy. PG-TLS-04 phải từ chối sai hostname hoặc CA trên cả hai đường. MAP-04 phải phát hiện lệch schema trước khi trả hàng. Cùng D kiểm tra CAP-04 từ chối phiên vượt trần và giải phóng chỗ sau khi đóng.
3. **C4.3 · Tuần 4–6.** Cùng D xây bộ chạy riêng cho staging, tham chiếu `crates/posql-postgres/examples/pg_load.rs` để đo PG trực tiếp. Chỉ chạy `tests/smoke.py` với PG tạm trong lab. CAN-04 phải hủy đúng truy vấn khi chờ khóa, giữ phiên khác hoạt động và không để truy vấn mồ côi. Bàn giao cho D số phiên trước và sau tải, p95, kết quả bốn ca cùng log đã lọc theo revision.

## Bàn giao G4

**21-12-2026 · C4 · 2da85b7 · v0.4 · Customers.** `crates/posql-postgres/src/backend.rs` cấu hình chung TLS 1.2 trở lên cho kết nối đọc, kiểm tra sẵn sàng và hủy. Khi có CA, chỉ tin các chứng chỉ gốc trong PEM đã cấp, kiểm tra tên máy và dừng khi PostgreSQL từ chối TLS. Cấu hình lab thiếu CA chỉ dùng một địa chỉ `127.0.0.1`. `Session::cancel()` thay cho việc lấy token trực tiếp. Gửi yêu cầu hủy thành công chưa xác nhận lệnh đã dừng. A phải đóng phiên và D đối chiếu hoạt động PG.

- `Backend::probe()` dùng kết nối riêng mang tên `posql-probe`, cùng role và chính sách TLS. Probe xác nhận ánh xạ, quyền và `SELECT 1` trong giao dịch chỉ đọc. D cần dành chỗ cho probe và hủy trong Q-04. Giới hạn mở phiên là 5 giây, `statement_timeout` là 5 giây trên từng lệnh.
- Các truy vấn đọc Customers kiểm tra lại quyền và schema trong cùng lần đọc catalog dưới khóa ACCESS SHARE. Role cần CONNECT, USAGE và SELECT toàn bảng. Từ chối role đặc quyền, CREATE trên database hoặc schema public, quyền ghi trên bảng hoặc riêng từng cột. Ánh xạ yêu cầu bảng thường, khóa chính, kiểu, NULL và collation mặc định của cột Name. Quản trị viên vẫn phải duyệt quyền ngoài bảng, RLS và dữ liệu thực theo Q-03.
- `cargo test --locked -p posql-postgres` đạt 8/8 unit test gồm hai ca mới kiểm tra địa chỉ lab, CA trống hoặc hỏng và không hạ cấp TLS. `cargo clippy --locked -p posql-postgres --all-targets -- -D warnings` đạt. D đã chạy `tests/smoke.py`, `tests/g4.py` và `tests/g4_image.py`. [Báo cáo G4](../g4/results.md) ghi cả bốn cấu hình TLS, kết quả dọn phiên và ngân sách thử.
- MAP-04 chặn đọc khi mất khóa chính, lệch kiểu hay cấp dư UPDATE trên một cột. Dùng `ONLY` khi khóa và đọc bảng để giữ nguyên miền khóa chính khi có bảng con kế thừa. CAP-04 giữ nhiều nhất bốn kết nối đọc trên hai tiến trình với trần hai mỗi bên. Đã dùng lại được chỗ trống. LOAD-01 đạt đỉnh số phiên đúng bằng 1, 5 hoặc 10 và về 0 sau mỗi lượt. Khi mở staging, đo riêng chi phí kiểm tra catalog cho truy vấn 256 hàng.
- **CAN-04 · `f9c76b8`.** D dùng chính sách RLS tạm dừng lần quét tại Id 850 trong lab. C xác nhận kết nối PG có TLS, đang chờ đúng khóa do bộ thử giữ qua `pg_blocking_pids` và chỉ còn phiên độc lập sau mỗi tín hiệu hủy hoặc ngắt. Phép thử này chỉ tạo điều kiện chờ và chưa đánh giá chính sách RLS của ứng dụng.
- **Tiếp nhận.** C đối chiếu Q-03 cùng B và quản trị viên PG tại `crates/posql-postgres/src/lib.rs`. Gửi D ngân sách Q-04 gồm cả probe, hủy và thời gian chạy song song. C và A đo lại hủy khi đổi endpoint. Chỉ xác nhận dọn xong sau khi kiểm tra hoạt động PG. Khi thử tải staging, dùng CA thực và đường đối chứng đã duyệt.

### Bàn giao G3

**21-12-2026 · C3 · Đã nghiệm thu trong lab · v0.3.** Luồng C đã chuyển sang đọc từng hàng qua `RowStream`, kiểm tra `mapping_version` và cấp `Session::cancel_token()` cho luồng A. Mỗi lần đọc phải có chỗ trống trong kênh giới hạn dung lượng. A/D vừa chạy `execute` vừa tiêu thụ hàng, chỉ gửi thành công sau khi hàm trả `Ok(count)` và đã gửi hết hàng. Với truy vấn bảng, chỉ trả `Ok` sau commit. Nếu gặp lỗi muộn, không phát lại dữ liệu. Khi client hủy hoặc ngắt, A/D yêu cầu hủy truy vấn PostgreSQL rồi đóng phiên.

- `cargo test --locked -p posql-postgres` đạt 6/6 unit test. Bốn ca mới dùng luồng giả để kiểm tra kênh đầy, phía nhận biến mất, lỗi sau hàng đầu và ranh giới 1.000/1.001 hàng. `cargo clippy --locked -p posql-postgres --all-targets -- -D warnings` đạt.
- Với `tokio-postgres 0.7.19`, kênh phản hồi trong `client.rs` dùng `mpsc::channel(1)` theo lô thông điệp. `connection.rs` tạm dừng đọc khi kênh đầy. Kích thước lô, bộ đệm socket và bộ nhớ cho giá trị đã giải mã vẫn khác nhau. Ngưỡng 1 MiB là ngân sách ước tính cho dữ liệu hàng TDS, không phải trần RAM của tiến trình.
- `python3 tests/smoke.py` với PostgreSQL 17.12 và SqlClient kiểm tra hủy khi chờ khóa, timeout riêng, thay kiểu SortKey, đọc chậm và lỗi sau 1.000 hàng. Cả SES-01, SES-02 và ERR-02 đều đạt. Trong LOAD-01, số phiên reader quan sát được đúng bằng 1, 5 hoặc 10 khi khởi động và trở về 0 sau từng đường đo. Xem [kết quả tải](../acceptance.md).
- **Bàn giao cho C cùng B/D.** Bắt đầu ở `crates/posql-postgres/src/lib.rs` và `examples/pg_load.rs`. Đối chiếu schema, collation và quyền thật với B theo Q-03. Cùng D chốt ngân sách PG và đo riêng chi phí kiểm tra catalog cho Q-04. Trước khi dùng mạng ngoài loopback cần TLS ở cả kết nối đọc và hủy. Giữ kiểm tra ACCESS SHARE và mapping nếu tối ưu có cache.

### Bàn giao trước

**21-12-2026 · PoC Rust · hợp đồng v0.2.** Đã chạy tokio-postgres với phiên đọc, kiểm tra schema dưới ACCESS SHARE, phát hiện SortKey đổi kiểu và từ chối trả dữ liệu sai. SES-02 đạt.

Bằng chứng từ `cargo test --workspace --locked` và `python3 tests/smoke.py`. Xem [ma trận](../acceptance.md) và [bảng điều phối](../status.md). Ghi lần cập nhật mới ở trên theo [mẫu bàn giao](../coordination.md).
