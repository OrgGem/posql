# Luồng B · Biên dịch T-SQL

**Phụ trách** `crates/posql-compiler` và các ca kiểm thử của crate. Người nhận việc ghi tên và mã việc ở mục bàn giao.

**Đầu vào** Dùng ánh xạ cố định `customers-v1` trong hợp đồng, request mẫu RPC-01 và cây cú pháp của `sqlparser` 0.64 với `MsSqlDialect`.

**Đầu ra** Giao QueryPlan và thứ tự bind cho C, schema logic và mã lỗi cho A, fixture mong đợi cho D.

## Hàng đợi

| Việc | Trạng thái | Đầu vào cần có | Đầu ra nghiệm thu | Ca liên quan |
|---|---|---|---|---|
| B0 | Đạt trong lab | Mẫu hợp đồng | P2 · Chốt AST cho phép, mapping và quy tắc lỗi. Viết mẫu plan và ca cần từ chối trước thực thi | RPC-01, REJ-02 |
| B1 | Đạt trong lab | B0, D0 | P2/P4/P5 · Biên dịch một SELECT, literal int, đọc Id/Name, alias và ORDER BY. Phân giải tên chưa ánh xạ thành lỗi | SEL-01–03 |
| B2 | Đạt trong lab | B1, snapshot của C0 | Bind theo tên, TOP, NULLS FIRST, tham số lặp. Từ chối hint, hàm và kiểu chưa chứng minh | RPC-01, RPC-02, ORD-01, REJ-01, REJ-02, TYPE-01, TYPE-02 |
| B3 | Đạt trong lab | B2, bộ Customers từ D | Gắn phiên bản ánh xạ cho từng plan, kiểm tra tác vụ đọc dài và ca bị từ chối. Chờ mẫu thực tế để đánh giá ứng dụng | SES-02, ERR-02, LOAD-01 |
| B4 | Đã ghép trong lab, chờ Q-01 và Q-03 | Dữ liệu Customers, mẫu từ D và ánh xạ cùng C | Đối chiếu từng tác vụ và hành vi từ chối theo [Kế hoạch G4](../g4.md) | APP-04, SQL-04, MAP-04 |
| B5 | Sẵn sàng lập mốc đo | Ánh xạ customers-v1, truy vấn chuẩn D5.1 | [Kế hoạch G5](../g5.md) · Khóa ngữ nghĩa, thử giảm chi phí compile theo số liệu | ROW-05, PLAN-05, BASE-05, TDS-05 |

Số cuối của mã việc là số mốc. Có thể chuẩn bị với dữ liệu mẫu trước khi ghép. Xem [điều kiện qua mốc](../plan.md), [hợp đồng](../contracts.md) và [mã ca G1–G3](../acceptance.md). G4 dùng [ma trận nghiệm thu riêng](../g4/acceptance.md).

## Bàn giao đầu G5

**23-12-2026 · B5 · Sẵn sàng · chưa triển khai.** Bắt đầu từ [G4 trên main](https://github.com/OrgGem/posql/commit/753cbb18b086a13251af773b3f97837cd030e13e), hợp đồng v0.4 và Customers trong lab. Staging tiếp tục để mở. Dùng [phép đo chung](../g5/benchmark.md) và [tiêu chí G5](../g5/acceptance.md).

1. **B5.1 · Tuần 1.** Tại `crates/posql-compiler/src/tests.rs`, chốt plan của SELECT hằng và câu bảng Id/Name ORDER BY Id. Gửi C SQL chính xác kể cả `FROM ONLY` và `ASC NULLS FIRST`. Gửi A/D schema, hàng đầu, hàng cuối và lỗi mong đợi với 0, 1, 16, 256, 1.000 và 1.001 hàng. Kiểm tra riêng chỉ Id, Name có NULL, dấu tiếng Việt và ký tự cần hai đơn vị mã UTF-16. Chạy thử compile độc lập ở Release để biết chi phí cố định mỗi yêu cầu.
2. **B5.2 · Tuần 2.** Nếu đo được đóng góp đáng kể, thử giảm cấp phát ở `Field::resolve`, `Scalar::sql` và phần ghép chuỗi của `compile` trong `crates/posql-compiler/src/lib.rs`. Đo từng thay đổi, giữ nguyên parser, giới hạn token và kiểm tra tên, kiểu, ánh xạ. Không tái sử dụng nguyên `QueryPlan` vì `params` chứa giá trị từng yêu cầu. Nếu compile nhỏ hơn độ nhiễu, dừng tối ưu ở B và hỗ trợ C đối chiếu plan.
3. **B5.3 · Tuần 3–4.** Kiểm tra ràng buộc RPC đảo thứ tự, tên lặp, NULL, cận thay đổi liên tục, alias trùng tên sắp xếp, TOP và thứ tự NULL. Đổi dữ liệu bằng kết nối quản trị lab rồi đọc lại trên cùng phiên. Nếu C thử tái dùng Statement, phải kiểm chứng không lẫn dữ liệu giữa hai lần gọi hay giữa hai phiên. Đối chiếu lỗi 50001 trước executor và lỗi muộn 50002 qua client.

**Giao cho A/C/D.** Danh mục câu lệnh đã duyệt, đầu vào có kiểu, kết quả độc lập từ fixture, bảng so sánh plan và chi phí biên dịch. Chạy `cargo test --locked -p posql-compiler`, sau đó D chạy `python3 tests/smoke.py`. Loại mọi biến thể thay đổi SQL ngoài dự kiến, sai schema, sai thứ tự hoặc gọi executor ở ca từ chối.

## Phân loại tác vụ Customers

- **Đọc giá trị và danh sách** (SEL-01–03). Truy vấn hằng `SELECT 1 AS [Value]` bỏ qua kiểm tra bảng. Với `FROM dbo.Customers`, chỉ ánh xạ Id, Name, SortKey lần lượt sang customer_id, customer_name, sort_key. Kết quả rỗng vẫn có tên và kiểu cột.
- **Lọc và sắp xếp** (RPC-01, RPC-02, ORD-01). Cho phép kết hợp các so sánh số nguyên và kiểm tra SortKey IS NULL hoặc IS NOT NULL bằng AND. Hỗ trợ tham số int có thể NULL, cộng hai tham số, sắp xếp theo Id hoặc SortKey. TOP cần hằng số và ORDER BY có Id để phân định. Cùng tên tham số dùng cùng vị trí bind.
- **Đọc dài** (ERR-02, LOAD-01). `SELECT Id, Name FROM dbo.Customers ORDER BY Id` giữ nguyên số hàng yêu cầu. Chỉ thêm `LIMIT 1000` khi có `TOP (1000)`. Unit test B kiểm tra SQL và metadata. Việc đo tải, xử lý ngắt và giới hạn truyền hàng do A/C/D kiểm chứng riêng.
- **Tính đúng của ánh xạ** (SES-02). Mỗi plan mang `mapping_version` từ `posql_core::MAPPING_VERSION`. Cờ `reads_customers` dựa trên FROM, kể cả khi cột nguồn chỉ xuất hiện trong WHERE hoặc ORDER BY. C kiểm tra phiên bản và schema vật lý trước khi thực thi.
- **Từ chối** (REJ-01, REJ-02, TYPE-01, TYPE-02). Không hỗ trợ bảng khác, tên vật lý thay tên logic, cột lạ, `SELECT *`, JOIN, GROUP BY, COUNT, ISNULL, hàm tùy ý, so sánh hay sắp xếp text, hint, batch nhiều câu hoặc ghi dữ liệu. Từ chối đúng không có nghĩa là hỗ trợ tính năng.

**Giới hạn compiler** gồm 8.192 byte SQL UTF-8, 256 token không tính khoảng trắng và chú thích, 32 cột, 32 tham số và 63 byte cho tên cột do client đặt. Giới hạn của giao thức và backend có thể chặt hơn.

## Kế hoạch G4

**Đã triển khai phần biên dịch cho [bộ mẫu Customers](../g4/workload.md).** Thiếu mẫu ứng dụng, ánh xạ hoặc kết quả chuẩn được duyệt sẽ chặn nghiệm thu tác vụ liên quan.

1. **B4.1 · Tuần 1 · APP-04.** Nhận bộ SQL đã ẩn dữ liệu từ D theo Q-01, kèm kiểu tham số, thiết lập phiên và mức bắt buộc. Gắn mã cho từng mẫu, phân loại hỗ trợ, cần mở rộng hoặc từ chối. Giao D danh sách đầy đủ và nêu tác vụ bị chặn.
2. **B4.2 · Tuần 2–3 · SQL-04 và MAP-04.** Chốt phiên bản ánh xạ Q-03 với C trong `docs/contracts.md`. Chỉ bổ sung biểu thức có kiểu cần cho tác vụ đã duyệt vào `crates/posql-compiler/src/lib.rs`. Cùng C kiểm tra NULL, giới hạn kiểu và sai phiên bản ở `crates/posql-compiler/src/tests.rs`. Bàn giao A/C các plan, metadata và lỗi dự kiến sau khi kiểm thử đạt.
3. **B4.3 · Tuần 4–6 · APP-04, SQL-04, MAP-04.** Cùng D chạy xuyên suốt qua `tests/clients/dotnet`, đối chiếu giá trị, thứ tự, kiểu và lỗi với bộ kết quả chuẩn được chủ ứng dụng duyệt. Xác nhận câu bị từ chối không đến bộ thực thi. D lưu bằng chứng theo mã ca trong `docs/evidence/g4/`. Chỉ nghiệm thu khi mọi tác vụ bắt buộc khớp. Không cài SQL Server.

## Bàn giao G4

**21-12-2026 · B4 · 2da85b7 · v0.4 · Customers.** Chạy `cargo test --locked -p posql-compiler` đạt 13/13 unit test. Clippy với `-D warnings` đạt. Ba test mới kiểm tra thứ tự bind, cận NULL, int biên, dấu ngoặc, chú thích, vị từ trên SortKey và 14 đầu vào phải từ chối. Phiên bản ánh xạ vẫn là `customers-v1`.

**Kết quả tích hợp.** [Bộ ca](../g4/workload.md) có bốn biến thể đọc khoảng qua SqlClient. Cả bốn khớp dữ liệu và metadata. `tests/smoke.py` xác nhận tám yêu cầu bị từ chối không làm tăng số lần thực thi và kiểm tra biên UTF-16. `tests/g4.py` xác nhận `FROM ONLY` loại hàng trùng Id ở bảng con. Xem [kết quả SQL-04, APP-04 và MAP-04](../g4/results.md).

**Bàn giao A/C/D.** D cung cấp Q-01 gồm mẫu, kiểu bind, thứ tự gửi và kết quả độc lập. Khởi đầu tại `crates/posql-compiler/src/tests.rs`. B và C duyệt từng cột của Q-03 kể cả cột chỉ dùng trong điều kiện. Chốt ngữ nghĩa trước khi mở rộng ngoài AND và kiểm tra NULL đã thử. A giữ mã 50001 cho yêu cầu ngoài danh sách. D kiểm tra lại toàn tác vụ qua driver.

## Bàn giao G3

**21-12-2026 · B3 · Đã nghiệm thu trong lab · v0.3.** Đã chạy `cargo test --locked -p posql-compiler` tại thư mục gốc. Cả 10 unit test đạt, gồm một test duyệt 35 câu lệnh phải từ chối. Kiểm tra định dạng và Clippy với `-D warnings` đều đạt. Các kết quả này áp dụng cho ánh xạ tĩnh customers-v1 và dữ liệu lab.

**Kết quả ghép với C/D.** SES-02 phát hiện SortKey đổi kiểu ngay cả khi chỉ chiếu Id. ERR-02 phân biệt đúng `TOP (1000)` với câu lệnh không giới hạn. LOAD-01 dùng cả plan hằng và plan bảng. Mỗi plan mang phiên bản `customers-v1`. B và A dùng chung `posql_core::MAX_COLUMNS`. Tái hiện bằng `python3 tests/smoke.py` và hồ sơ đo trong [ma trận](../acceptance.md).

**Bàn giao Q-01 và Q-03.** Khi có tác vụ thực tế, D chuyển danh sách câu SQL đã ẩn dữ liệu, loại batch hoặc RPC, tên và kiểu tham số, tùy chọn phiên, tên và kiểu cột trả về, thứ tự mong đợi và mức bắt buộc. B gắn mã từng mẫu ở `crates/posql-compiler/src/tests.rs`, phân loại hỗ trợ, từ chối hoặc chờ làm rõ ngữ nghĩa. Thống nhất thay đổi ánh xạ với C trước khi mở rộng. D chạy lại qua driver và ghi bằng chứng từng tác vụ. Chưa có dữ liệu để kết luận phạm vi ứng dụng thật.

## Lịch sử

**21-12-2026 · PoC Rust · hợp đồng v0.2.** Đã kiểm tra SELECT đơn, TOP có Id làm khóa phân định, thứ tự NULL và bind theo tên. Các ca COUNT, ISNULL, hint và nhiều statement trả 50001.

Bằng chứng từ `cargo test --workspace --locked` và `python3 tests/smoke.py`. Xem [ma trận](../acceptance.md) và [bảng điều phối](../status.md). Ghi lần cập nhật mới ở trên theo [mẫu bàn giao](../coordination.md).
