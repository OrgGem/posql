# Luồng D · Tích hợp và nghiệm thu

**Phụ trách** `crates/posql-core`, phần ghép module trong `crates/posql-server`, `tests/clients/dotnet`, Cargo workspace, fixture và CI. Người nhận việc ghi tên và mã việc ở mục bàn giao.

**Đầu vào** Dùng dữ liệu Customers nếu chưa có mẫu ứng dụng. Gắn nhãn thử nghiệm kỹ thuật trong mọi báo cáo thay thế.

**Đầu ra** Giao bộ khung build, tài liệu chung, fixture và cấu hình client không bí mật. Chủ trì quyết định tại mỗi mốc với chủ ứng dụng.

## Hàng đợi

| Việc | Trạng thái | Đầu vào cần có | Đầu ra nghiệm thu | Ca liên quan |
|---|---|---|---|---|
| D0 | Đạt trong lab | Phạm vi đề xuất | P0/P1 · Chọn driver, ghi phiên bản Rust, khóa phụ thuộc Cargo, tạo client thử, cung cấp CA lab và một lệnh tái hiện cho cả đội. Chốt hợp đồng v0.2 với A/B/C | NET-01, RPC-01 |
| D1 | Đạt trong lab | A1, B1, C1 để nghiệm thu | P4/P5/P6 · Ghép gateway Rust, chạy driver qua gateway, kiểm tra trace, đổi dữ liệu bằng kết nối khác, ngắt backend, lưu báo cáo | Toàn G1 |
| D2 | Đạt trong lab | A2, B2, C2 để nghiệm thu | Chạy ma trận RPC, kiểu và lỗi. Xác minh executor không được gọi cho ca bị từ chối. Phân biệt feature đã hỗ trợ với ca từ chối đúng | G1 + G2 |
| D3 | Đạt trong lab | A3, B3, C3 để nghiệm thu | Kiểm tra tách phiên, tải và tác vụ Customers. Chờ Q-01 để đánh giá tác vụ thật. So sánh với tokio-postgres trực tiếp, diễn tập quay lui, chốt có thí điểm hay không | G1 + G2 + G3 |

Số cuối của mã việc là số mốc. Có thể chuẩn bị với dữ liệu mẫu trước khi ghép. Xem [điều kiện qua mốc](../plan.md), [hợp đồng](../contracts.md) và [mã ca](../acceptance.md).

## Bàn giao mới nhất

**21-12-2026 · D3 · Đã nghiệm thu trong lab · v0.3.** D đã ghép bốn luồng, 5 crate và bộ thử Microsoft.Data.SqlClient 6.1.8. Kết quả trên PostgreSQL 17.12 gồm 31 unit test Rust và 17/17 ca nghiệm thu. Chưa duyệt cấp lưu lượng ứng dụng thật.

1. **Tái hiện.** Dùng [README](../../README.md) và [ma trận kiểm thử](../acceptance.md). Chạy kiểm tra Rust, script PG và SQL tham chiếu, sau đó `tests/smoke.py` và `tests/load.py` lần lượt. Xem `docs/evidence/g3/` trong gói mã nguồn để tra log, phiên bản mã và từng lượt đo.
2. **Kiểm tra phiên.** `tests/clients/dotnet/Program.cs` đồng bộ với `tests/smoke.py`. Chờ xác nhận lệnh thực sự bị khóa trong PG trước khi hủy. So sánh với lệnh để hết hạn. Kiểm tra phiên sống, phiên đóng, không còn lệnh bị khóa và đúng 1.000 hàng trước lỗi 50002 ở ERR-02.
3. **Đo tải.** `tests/clients/dotnet/Load.cs` và `crates/posql-postgres/examples/pg_load.rs` kiểm tra cả dữ liệu và metadata. `tests/load.py` so sánh p50/p95, lấy RSS cao nhất của gateway, kiểm tra số phiên và lưu JSON. Khi thay cấu hình, lưu hồ sơ đo mới cùng log và mã nguồn.
4. **Quay lui.** Hàm `rollback` trong `tests/smoke.py` đã chuyển client thử giữa hai cổng của cùng binary, thu hồi SELECT của role thử, kiểm tra 50002, dừng gateway thử rồi đọc lại ba hàng qua cổng cũ. Số phiên role thử còn lại bằng 0. Chưa thử đổi phiên bản hay chuyển ứng dụng thật.
5. **Bàn giao tiếp.** D nhận Q-01 từ chủ ứng dụng và gom Q-03 của B/C, Q-04 của C/vận hành. Khi có đầu vào, thêm ca nghiệp vụ đã ẩn dữ liệu, đo tải dài trong môi trường tách biệt, chỉ định người dừng và diễn tập quay lui trên staging. Cập nhật [bảng điều phối](../status.md) trước khi cấp lưu lượng. Chưa thiết lập CI.

### Bàn giao trước

**PoC Rust v0.2.** 19 unit test và 14/17 ca đã đạt, các ca còn thiếu là SES-01, ERR-02 và LOAD-01. G3 đã bổ sung cả ba.
