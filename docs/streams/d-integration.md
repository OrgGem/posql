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
| D4 | Đã ghép trong lab, chờ đầu vào staging | Chủ ứng dụng, vận hành và A4/B4/C4 | [Kế hoạch G4](../g4.md) · Bộ thử nghiệp vụ, CI, báo cáo staging và đề xuất quyết định | APP-04, CI-04, OPS-04, LOAD-04, BACK-04 |
| D5 | Đã ghép và kiểm tra trong lab | G4 đã push, mẫu B5.1 và số liệu A/C | [Kế hoạch G5](../g5.md) · Bộ đo ba đường, báo tiến độ và kết luận theo SHA | BASE-05, PERF-05, TAIL-05, COST-05, BACK-05 |
| D6 | Sẵn sàng chuẩn bị | G5 trên main, mẫu A/B/C | [Kế hoạch G6](../g6.md) · Client, bộ chấm điểm và khôi phục G5 | PAGE-06, REG-06, LOAD-06, OPS-06, BACK-06 |

Số cuối của mã việc là số mốc. Có thể chuẩn bị với dữ liệu mẫu trước khi ghép. Xem [điều kiện qua mốc](../plan.md), [hợp đồng](../contracts.md) và [mã ca G1–G3](../acceptance.md). G4 dùng [ma trận nghiệm thu riêng](../g4/acceptance.md).

## Bàn giao đầu G6

**D6 · Sẵn sàng chuẩn bị, chưa triển khai.** Mốc `316658d` và hợp đồng v0.4. [Tiêu chí G6](../g6/acceptance.md) áp dụng cho Customers trong lab. Staging vẫn mở.

1. **D6.1 · Tuần 1.** Giữ [G5 trên main](https://github.com/OrgGem/posql/commit/316658d64fc55ce024c7e118ed583d2226f46cd1) làm đối chứng, tách checkout và thư mục build. Đưa cho A/B/C phiên bản SqlClient, CA tạm, danh sách kỳ vọng tạo độc lập và kết quả trang hằng. Chốt CHG-004 cùng ba bên. Kiểm tra độ nhiễu bằng hai bản G5 trước khi chấm.
2. **D6.2 · Tuần 2–3.** Thêm client trong `tests/clients/dotnet/` và bộ chạy G6 riêng. Kiểm tra mốc sau đóng reader, đổi phiên, hai chiều, trang hỏng và không tự phát lại. Viết test cho bộ chấm, in tiến độ mỗi 30 giây. Ghép hồi quy, TLS, image, ca hủy A/C và tải nhanh. Gửi một SHA sạch để cả ba luồng xác nhận.
3. **D6.3 · Tuần 4.** Dành máy riêng cho REG-06 và LOAD-06. Dừng mẫu mới, diễn tập BACK-06 trên hai cổng. Ghi bằng chứng theo SHA, số đạt/lỗi/bỏ qua, ngưỡng, hạn chế và hành động tiếp theo vào từng luồng và [bảng chung](../status.md). Khi còn thiếu bất kỳ mã nào, giữ G5. Q-01, Q-03 và Q-04 vẫn mở.

## Bàn giao G5

**23-12-2026 · D5 · Ứng viên `87487c0`.** D giữ [hồ sơ G5](../g5/results.md), [hướng dẫn chạy](../g5/benchmark.md) và [ma trận nghiệm thu](../g5/acceptance.md). Chốt kế hoạch ở [af49a02](https://github.com/OrgGem/posql/commit/af49a02eeac48136142840b63aea912c981af86d) trước khi ghép. Mốc đối chứng là [G4](https://github.com/OrgGem/posql/commit/753cbb18b086a13251af773b3f97837cd030e13e). Staging tiếp tục để mở.

1. **D5.1 · Bộ đo.** [Bộ chạy](../../tests/g5_load.py) chờ tất cả worker mở phiên, tách làm nóng khỏi đo và tách thời gian ghi kết quả. Hai client kiểm tra metadata, từng giá trị và số hàng. SqlClient ghi cả thời gian hàng đầu và phần còn lại của cùng mẫu. Có 12 test Python cho ngưỡng, số liệu thiếu hoặc sai, dừng giữa chừng, ghép cặp và cấu hình. [Đối chứng](../evidence/g5/87487c0/lab-20261223/aa02/result.json) đạt 2/3 cặp trong ±5%, tất cả trong ±10%.
2. **D5.2 · Tích hợp.** Đã đo lần lượt bản A, C và bản ghép. B giữ thuật toán vì p95 của compiler dưới 10 µs khi đo riêng. Đã chạy [48 đường phân tích](../evidence/g5/87487c0/lab-20261223/matrix/trials.jsonl), [hồi quy](../evidence/g5/87487c0/lab-20261223/checks.log) và [image](../evidence/g5/87487c0/lab-20261223/images.log). Khi đổi giới hạn, giữ kiểm tra metadata rỗng, TOP (1000), lỗi muộn và dọn cả hai đầu. Không đưa tải nền vào cửa sổ đo.
3. **D5.3 · Nghiệm thu.** Hoàn tất [27/27 đường](../evidence/g5/87487c0/lab-20261223/result.json), đạt 10/10 tiêu chí lab. Ở 10 phiên, p95 giảm 29,3–42,2%. P99 tăng 3,7% tại lượt cuối, cần theo dõi khi tăng tải. [Workflow thủ công](../../.github/workflows/g5.yml) có hạn 240 phút, tách khỏi CI nhanh. [Bộ lab](../../tests/g5_lab.py) gửi SIGTERM cho G5, kiểm tra từ chối phiên mới, đọc trên phiên còn lại rồi mở client mới về G4. Xác minh đủ 256 hàng sau 8,098 giây, dọn sạch sau 8,302 giây. Chỉ hai cổng loopback và hai role tạm. Không chuyển lưu lượng thật.

**Giao tiếp.** A nhận thống kê gói và các mốc CAN-05. B nhận kỳ vọng ROW-05, SQL-04 và APP-04. C nhận số phiên, quyền, thời gian từng bước và BACK-05. D gắn quyết định với SHA ở [bảng điều phối](../status.md). Khi thay client, compiler, executable, cấu hình hoặc công cụ đo, tạo thư mục mới và chạy lại các phần bị ảnh hưởng. D tiếp nhận Q-01, B/C tiếp nhận Q-03 và vận hành cùng D/C tiếp nhận Q-04. Không đóng 11 ca staging từ kết quả lab.

## Kế hoạch G4

1. **D4.1 · Tuần 1 · APP-04.** Nhận Q-01 từ chủ ứng dụng gồm phiên bản driver, cấu hình đã lọc, truy vấn bắt buộc và kết quả kỳ vọng. Chốt Q-04 với vận hành về tải, ngưỡng p95, ngân sách kết nối, điều kiện dừng và người có quyền dừng. Đưa mẫu ẩn danh vào `tests/clients/dotnet/`. Mỗi tác vụ phải có mã ca, kiểu dữ liệu, giá trị và lỗi mong đợi để A/B/C đối chiếu.
2. **D4.2 · Tuần 2–3 · CI-04, OPS-04.** Dùng lockfile và bộ thử D4.1 để tạo CI trong `.github/workflows/`. Đóng gói gateway bằng container, phối hợp A/C kiểm tra trạng thái sẵn sàng khi PG ngắt và phục hồi. Yêu cầu chạy lại thành công từ checkout sạch, lưu mã phiên bản image, log CI và số liệu độ trễ, lỗi, phiên đang mở đã loại bí mật.
3. **D4.3 · Tuần 4–6 · LOAD-04, BACK-04.** Sau khi ghép A4/B4/C4 và chốt Q-03, chạy toàn bộ ca bắt buộc trên staging, đo theo Q-04 và diễn tập khôi phục bản cũ. `python3 tests/load.py --full` chỉ đo trong lab. Lưu báo cáo, CSV hoặc JSON, thời gian quay lui và kết quả đọc lại vào `docs/evidence/g4/`. Chỉ đề xuất thí điểm nếu mọi ca đạt và không còn phiên thừa. Chưa triển khai cho client thật.

## Bàn giao G4

**21-12-2026 · D4 · 2da85b7 · v0.4 · Customers.** Đã ghép A4/B4/C4 và chạy từ checkout sạch. Xem [báo cáo theo từng mã ca](../g4/results.md) và các tệp trong `docs/evidence/g4/2da85b7/`. Bản bổ sung kiểm thử `f9c76b8` có thư mục riêng. Khi nhận việc, cần chạy cả `tests/g4.py` để ca Rust phụ thuộc PostgreSQL có đủ fixture. Chỉ dùng dữ liệu lab theo quyết định giữ mở staging.

1. **D4.1 · Hồ sơ client.** `tests/clients/dotnet/Program.cs` có chế độ `replay customers-v1` chỉ đọc. [Bốn biến thể bắt buộc của lab](../g4/workload.md) đã chạy với cả binary và image. B đối chiếu bind, dữ liệu, metadata và lỗi. Không trỏ các script điều khiển lab tới máy phục vụ.
2. **D4.2 · CI và vận hành.** [Cách build và kiểm tra image](../../deploy/README.md) và [quy trình vận hành](../g4/operations.md) bao gồm tệp bí mật, TLS, kiểm tra sức khỏe, số liệu và SIGTERM. Workflow `.github/workflows/gateway.yml` đã qua actionlint. Các lệnh đã chạy cục bộ. Sau khi push, tra [GitHub Actions cho G4](https://github.com/OrgGem/posql/actions/runs/51260398405). Chưa phát hành image lên registry.
3. **D4.3 · Tải và quay lui.** LOAD-01 đã đo đủ 108 phút, chênh lệch p95 của truy vấn nhỏ tối đa 2,899 ms, đỉnh RSS 12.768 KiB và 0 phiên thừa sau 18 lượt. Dùng `load.json` của `2da85b7` khi đối chiếu. LOAD-04 dành cho staging. BACK-04 đổi đường đọc giữa hai cấu hình cùng binary khi role của bản mới mất quyền đăng nhập. Đọc lại thành công sau 3,312 giây ở `2da85b7` và 1,563 giây ở `f9c76b8` kể từ lúc phát hiện lỗi, số phiên PG về 0 ở cả hai lần.
4. **Nhận tiếp.** D lấy [Q-01](../g4/inputs.md) từ chủ ứng dụng, Q-03 từ B/C và Q-04 từ C cùng vận hành. Khi mở staging, bổ sung bộ chạy có kết quả chuẩn độc lập, ghi lại digest phát hành, kiểm tra từng ca của [ma trận G4](../g4/acceptance.md), so sánh với đường ứng dụng cũ và diễn tập phục hồi khác phiên bản. Cập nhật [bảng điều phối](../status.md) sau mỗi lần ghép.

### Bàn giao G3

**21-12-2026 · D3 · Đã nghiệm thu trong lab · v0.3.** D đã ghép bốn luồng, 5 crate và bộ thử Microsoft.Data.SqlClient 6.1.8. Kết quả trên PostgreSQL 17.12 gồm 31 unit test Rust và 17/17 ca nghiệm thu. Chưa duyệt cấp lưu lượng ứng dụng thật.

1. **Tái hiện.** Dùng [README](../../README.md) và [ma trận kiểm thử](../acceptance.md). Chạy kiểm tra Rust, script PG và SQL tham chiếu, sau đó `tests/smoke.py` và `tests/load.py` lần lượt. Xem `docs/evidence/g3/` trong gói mã nguồn để tra log, phiên bản mã và từng lượt đo.
2. **Kiểm tra phiên.** `tests/clients/dotnet/Program.cs` đồng bộ với `tests/smoke.py`. Chờ xác nhận lệnh thực sự bị khóa trong PG trước khi hủy. So sánh với lệnh để hết hạn. Kiểm tra phiên sống, phiên đóng, không còn lệnh bị khóa và đúng 1.000 hàng trước lỗi 50002 ở ERR-02.
3. **Đo tải.** `tests/clients/dotnet/Load.cs` và `crates/posql-postgres/examples/pg_load.rs` kiểm tra cả dữ liệu và metadata. `tests/load.py` so sánh p50/p95, lấy RSS cao nhất của gateway, kiểm tra số phiên và lưu JSON. Khi thay cấu hình, lưu hồ sơ đo mới cùng log và mã nguồn.
4. **Quay lui.** Hàm `rollback` trong `tests/smoke.py` đã chuyển client thử giữa hai cổng của cùng binary, thu hồi SELECT của role thử, kiểm tra 50002, dừng gateway thử rồi đọc lại ba hàng qua cổng cũ. Số phiên role thử còn lại bằng 0. Chưa thử đổi phiên bản hay chuyển ứng dụng thật.
5. **Bàn giao tiếp.** D nhận Q-01 từ chủ ứng dụng và gom Q-03 của B/C, Q-04 của C/vận hành. Khi có đầu vào, thêm ca nghiệp vụ đã ẩn dữ liệu, đo tải dài trong môi trường tách biệt, chỉ định người dừng và diễn tập quay lui trên staging. Cập nhật [bảng điều phối](../status.md) trước khi cấp lưu lượng. Ở mốc G3 chưa thiết lập CI.

### Bàn giao trước

**PoC Rust v0.2.** 19 unit test và 14/17 ca đã đạt, các ca còn thiếu là SES-01, ERR-02 và LOAD-01. G3 đã bổ sung cả ba.
