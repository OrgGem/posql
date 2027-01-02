# Bảng điều phối PoSQL

**02-01-2027 · [G9.10 đã ghép](g9.10/results.md)**. Ở `e5f193e`, APP-910 đạt 972/972, trong đó có 63 lượt trước đây bị từ chối. Ba client chạy 30 quy trình. Dapper và Tedious kiểm riêng 20 lượt T910. [REG-910 đạt 52/53](g9.10/results.md#sau-review). BACK-05 và hai cấu hình LOAD-01 đạt. Đối chứng G7 trả 50002 ở lượt 24 của `quick`. [Review](#đồng-bộ-review-g910) · [Bàn giao bốn luồng](#bàn-giao-g910). Hoãn PERF-08 và 207 đường. Staging mở 0/11.

**01-01-2027 · [G9.9](g9.9/results.md)**. Bốn luồng Rust đã ghép format 9 ở `4d7da84`. APP-99 đạt 876/876, REG-99 còn mở ở 51/53. Mỗi client qua 40/40 lệnh mới, tăng từ 4/40 ở v8. [Review và SHA](#đồng-bộ-review-g99) · [Bàn giao và hồi quy](#bàn-giao-g99).

**31-12-2026 · [G9.8 đã tích hợp, còn mở REG-98](#bàn-giao-g98).** Đã [push kế hoạch](#đồng-bộ-review-g98) và xử lý năm điểm trước khi tách nhánh. [S6 trên `71f3c4b`](g9.8/results.md) đạt 756/756 lượt đọc, 16 CTE, 18 quy trình và 24 ca tracking. Ba client cùng tăng từ 4 lên 32 ca bổ sung. Đã kiểm quay lui về v7. [Tái lập](g9.8/runbook.md) · [Phạm vi](g9.8/acceptance.md). [REG-98 đạt 52/53](g9.8/results.md#hồi-quy). LOAD-01 cấu hình CI đạt nhưng cả ba lần mặc định đều vượt ngưỡng. Hoãn PERF-08, 207 đường và giữ staging mở 0/11.

**28-12-2026 · [Đã push G9.7](#đồng-bộ-review-g97) và [đề xuất G9.8](g9.8.md).** Năm đầu nhánh trên GitHub khớp local. [Tiền kiểm](g9.8/acceptance.md) trên G9.7 cho kết quả 4/32 ca EF bổ sung qua TLS, đủ 32 đáp án và 6 đối chứng SQL trên PG. [Bốn luồng](#bàn-giao-g98) sẽ xử lý Include, trang cha, lọc con và scalar tương quan. [Sổ nhánh](#đồng-bộ-review-g98). Chưa triển khai format 8. REG-97 mở, hoãn PERF-08 và 207 đường, staging mở 0/11.

**28-12-2026 · [G9.7 trong lab](g9.7/results.md).** Từ [kế hoạch trên GitHub](https://github.com/OrgGem/posql/tree/plan/g9.7), bốn luồng Rust đã ghép `226528c`. Đã kiểm qua EF Core LINQ, Dapper và Tedious với 54 nghiệp vụ, 660 lần đọc, 16 CTE riêng và 12 quy trình. [Hướng dẫn kiểm](g9.7/runbook.md) · [Review](#đồng-bộ-review-g97) · [Bàn giao](#bàn-giao-g97). **REG-97 còn mở** do hai bước LOAD-01 vượt ngưỡng. BENCH-96 vẫn mở, 207 đường hoãn, staging mở 0/11.

**28-12-2026 · [G9.6 đạt chức năng đọc trong lab](g9.6/results.md).** `b33ee2c` đạt 42 nghiệp vụ qua ba client, 516 + 16 CTE, 53/53 bước và hai image × sáu format. [Phạm vi còn thiếu](g9/coverage.md) · [Kiểm từ clone sạch](g9.6/runbook.md) · [Review theo SHA](#đồng-bộ-review-g96) · [Bàn giao bốn luồng](#bàn-giao-g96). [BENCH-96](g9.6/comparisons.md) đủ 937 lượt, S6 có 1/55 ô ổn định. PERF-08 và 207 đường hoãn. Staging mở 0/11.

**27-12-2026 · [G9.5 đã push](#đồng-bộ-review-g95) và [kế hoạch G9.6](g9.6.md).** Năm SHA trên GitHub khớp A/B/C/D và bản ghép `0d711ea`. [Tiền kiểm](g9.6/acceptance.md#tiền-kiểm-trên-nền-g95) đã tái hiện 32 lệnh EF, kết quả PG và 31 trang bổ sung. Chưa có code v6, kết quả TDS hoặc tải G9.6. [Sổ nhánh](#đồng-bộ-review-g96).

**27-12-2026 · [G9.5 trong lab](g9.5/results.md).** Bản ghép Rust `7aa2d04` đạt 102 tổ hợp, 420 biến thể, 16 lần CTE, 53 bước hồi quy và hai image × năm format. [BENCH-95](g9.5/comparisons.md) đã chạy 1.489 lượt. Tại S6 có 44/61 ô ổn định, 17 ô A/A nhiễu nên chưa nghiệm thu. [Bàn giao từng luồng](#bàn-giao-g95). Hoãn 207 đường. Staging mở 0/11.

**26-12-2026 · [Kết quả G9.4](g9.4/results.md).** Bốn luồng Rust đã ghép. Chức năng lab đạt 324/324 biến thể trên sáu bảng, 53/53 bước và hai image × bốn format. Xem [BENCH-94](g9.4/results.md#bench-94), [bàn giao](#bàn-giao-g94) và [sổ nhánh](#đồng-bộ-review-g94). Đã push bốn luồng và bản ghép lên GitHub. Cả năm review đúng SHA, không có nhận xét chặn. Hoãn PERF-08, staging mở 0/11.

**26-12-2026 · [G9.3 trong lab](g9.3/results.md)**. Đã push [kế hoạch](https://github.com/OrgGem/posql/tree/plan/g9.3). Bản ghép Rust `b439cd3` đạt 42/42 tổ hợp, 180/180 biến thể và 53/53 bước hồi quy. Đã kiểm khôi phục G9.2, ba format trên hai image và dữ liệu khi đổi ánh xạ vật lý. [Bàn giao](#bàn-giao-g93) · [Review](#đồng-bộ-review-g93) · [Chạy lại](g9.3/runbook.md). PERF-08 tiếp tục hoãn, staging mở 0/11.

**26-12-2026 · [G9.2 trong lab](g9.2/results.md)** — Bản ghép Rust `addb279` đạt 18/18 tổ hợp và 84/84 biến thể qua EF Core LINQ, Dapper và Tedious. Đã kiểm 5/5 câu LINQ lịch sử, thêm cột, đổi tên và khôi phục từ binary G9.1. Đạt 53/53 bước hồi quy. [Bàn giao từng luồng](#bàn-giao-g92) · [Đồng bộ review](#đồng-bộ-review-g92) · [Chạy lại](g9.2/runbook.md). PERF-08 hoãn, staging mở 0/11.

**26-12-2026 · [Kết quả G9.1](g9/results.md).** [Kế hoạch đã push](https://github.com/OrgGem/posql/tree/plan/g9) tại `2898cf4`. Rust tại `03c73f6`, bản ghép kiểm ứng dụng `4271fb7`. Hồ sơ mới đạt 9/9 tổ hợp R01–R03 và 30/30 biến thể. Đã kiểm 53/53 bước hồi quy và cả hai image. Cùng bộ 5 câu LINQ từ [G9.0](g9/baseline.md), hồ sơ mới đạt 3/5, hai hồ sơ cũ giữ nguyên 0/5. [Mở G9.2](g9.md) cho tham số chuỗi, phép nối, COUNT và đổi cấu hình có phiên cũ. Tạm hoãn PERF-08 và giữ staging mở 0/11.

**25-12-2026 · [G8.1 · 53/53 bước lab](g8.1/results.md).** Trên `44854f0` đã kiểm khối chức năng cho 15 mã. Tạm hoãn 207 đường, chưa chốt REG-08, LOAD-08, PERF-08 và PROOF-81 trên bản này. Giữ G7 trong lab. Staging mở 0/11.

**25-12-2026 · [G8 đạt 12/13 tiêu chí lab](g8/results.md).** [Bản review](https://github.com/OrgGem/posql/tree/review/g8-order-admission) chứa ứng viên `b5d0933` và bằng chứng. REG-08, LOAD-08 đạt. PERF-08 còn mở. [Mức đáp ứng yêu cầu ban đầu](g8/scope.md) phân biệt phạm vi chỉ đọc, độ phủ ứng dụng và staging. Giữ G7 `f31d5a7` làm mốc lab.

**24-12-2026 · Ghép G7 và công bố kế hoạch G8.** Đã ghép `review/g7-performance` vào `main` theo fast-forward, 11 commit từ `595b5f3` đến [11a4113](https://github.com/OrgGem/posql/commit/11a41134e0aed00b19d4de41fc2f0f4116603788). So với `f31d5a7`, các commit sau chỉ cập nhật tài liệu và bằng chứng. [GitHub Actions trên main](https://github.com/OrgGem/posql/actions/runs/51646339243) đạt 3/3 job `verify`, `image` và `load`. Khi push, LOAD-01 làm nóng 3 giây và đo 8 giây mỗi đường. [93 đường đã chấm](g7/results.md) thuộc kết quả G7 riêng. [Kế hoạch G8](https://github.com/OrgGem/posql/commit/f8a4a66073f72bd949982721ad41db5ec5fe468c) đã lên main, [CI đạt 3/3](https://github.com/OrgGem/posql/actions/runs/51650163435). Staging giữ mở 0/11.

**24-12-2026 · [G7](g7/results.md) · Đạt 12/12 tiêu chí lab trên `f31d5a7`.** Nền phát triển `595b5f3`, kế hoạch `7e0c527`, ghép mã `1bb2b9a`, [lần đo đầu](g7/results-519a6cc.md) trên `519a6cc`, tối ưu và đo lại trên `f31d5a7`. Hợp đồng v0.6 giữ Customers mặc định. Bật `sales-v2` riêng cho bộ S/J/K. Hồ sơ này dùng lab cục bộ, tách khỏi [CI cũ](https://github.com/OrgGem/posql/actions/runs/51482929821). Staging mở ở 0/11.

**[G5 đã lên main tại 316658d](https://github.com/OrgGem/posql/commit/316658d64fc55ce024c7e118ed583d2226f46cd1).** [GitHub Actions ngày 23-12-2026](https://github.com/OrgGem/posql/actions/runs/51380052244) đạt cả ba job `verify`, `image`, `load`. Job tải khi push là LOAD-01 nhanh, làm nóng 3 giây và đo 8 giây. [Phép đo G5 dài](g5/results.md) có hồ sơ lab riêng trên `87487c0`. Phần mã, test và workflow của hai SHA trùng nhau.

**[Kế hoạch G6 trên main](https://github.com/OrgGem/posql/commit/14f35f40ef40eead74587e075cf4c401c0c87ccc) và [kết quả CI](https://github.com/OrgGem/posql/actions/runs/51385082488).** Ba job `verify`, `image` và `load` đều đạt trên `14f35f4`. Commit này chứa kế hoạch. Mã G6 ghép tại `22b6e86`, kiểm thử trong lab từ checkout sạch riêng. [Báo cáo G6](g6/results.md) tách riêng kết quả của ứng viên và kết quả CI của kế hoạch. Staging vẫn mở. Q-01, Q-03 và Q-04 chưa có xác nhận.

## Các lần ghép trước

**[Kế hoạch G5](https://github.com/OrgGem/posql/commit/af49a02eeac48136142840b63aea912c981af86d) đã lên GitHub.** Bốn luồng đã ghép trên `49339e0`. Sau khi sửa cảnh báo Clippy của client đo bảng rỗng, D chạy lại trên checkout sạch `87487c0`. [Kết quả G5](g5/results.md) dùng PostgreSQL 17.12 tạm và Customers tổng hợp. Staging vẫn mở, chưa cấp lưu lượng thật.

[GitHub Actions trên kế hoạch](https://github.com/OrgGem/posql/actions/runs/51262163892) đạt `verify`, `image`, `load`. Mã và test G5 được xác minh tại lab. [G4](https://github.com/OrgGem/posql/commit/753cbb18b086a13251af773b3f97837cd030e13e) tại `753cbb1` là bản đối chứng và đích quay lui.

[Kế hoạch G4 trên GitHub](https://github.com/OrgGem/posql/commit/8051fc822e52878742a4214cb65549b46969392f) nằm sau [G3](https://github.com/OrgGem/posql/commit/e462e7e4340c3d2e7aafcd88ec6d55a6b15742fa). Hai commit triển khai là `aeb5921` và `2da85b7`. Commit `f9c76b8` chỉ bổ sung kiểm thử CAN-04. Dùng [kết quả theo mã ca](g4/results.md) để tra bằng chứng, giới hạn và cách chạy lại.

[GitHub Actions ngày 23-12-2026](https://github.com/OrgGem/posql/actions/runs/51260398405) xác nhận cả ba job `verify`, `image` và `load` thành công trên `753cbb1`. Job tải dùng cấu hình nhanh 3 giây làm nóng và 8 giây đo. Đã xác minh trạng thái trên GitHub. Máy cloud nhận HTTP 403 khi tải artifact và nhật ký chi tiết, nên báo cáo dùng các số đo lab riêng của ngày 21-12.

Hồ sơ G4 ngày 21-12-2026 · Rust 1.95.0 · hợp đồng v0.4 · mapping `customers-v1` · Microsoft.Data.SqlClient 6.1.8 · PostgreSQL 17.12.

## Tiến độ

| Mốc | Kết quả | Bằng chứng và giới hạn |
|---|---|---|
| G0 · Phạm vi và hợp đồng | Đủ cho lab | 5 crate, hồ sơ client và [mẫu RPC](contracts.md). Chỉ dùng Customers |
| G1 · TDS tới PG | 6/6 đạt lại | TLS, từ chối sai thông tin, đọc lại Huế → Hà Nội và báo lỗi khi dừng PostgreSQL |
| G2 · RPC và kiểu | 7/7 đạt lại | Bind int kể cả NULL, TOP và thứ tự NULL. COUNT và ISNULL được từ chối đúng |
| G3 · Hủy, truyền hàng, tải | 4/4 đạt lại trong lab | SES-01, SES-02, ERR-02 và LOAD-01. [Báo cáo gốc](acceptance.md) |
| G4 · Customers | Đã ghép A4/B4/C4/D4 | 50/50 unit test Rust, CAN-04 với PG thật, 17/17 ca G1–G3, TLS hai chặng, image, sức chứa và quay lui. [9/9 cặp đo đạt](g4/results.md), chênh lệch p95 truy vấn nhỏ cao nhất 2,899 ms |
| G4 · Staging | Chưa nghiệm thu | 0/11 ca được ký xác nhận. [Phiếu đầu vào](g4/inputs.md) và [ma trận](g4/acceptance.md) |
| G5 · Hiệu năng | Đạt 10/10 tiêu chí lab | [Bản chốt](g5/results.md) đạt 57 test Rust thường, 2 ca chạy riêng, 12 test Python và 27/27 đường đo. Ở 10 phiên p95 giảm 29,3–42,2%, p99 tăng 3,7% trong một lượt. [Giữ ứng viên trong lab](evidence/g5/87487c0/lab-20261223/decision.md) |
| G6 · Phân trang | Đạt 10/10 tiêu chí lab | [12 đầu việc](g6.md) · [ADR 0002](decisions/0002-pagination.md), [CHG-004](coordination.md) và [bản chốt](g6/results.md). Ứng viên `22b6e86`, đích quay lui G5 `316658d` |
| G7 · Phiên và đơn hàng | Đạt 12/12 tiêu chí lab trên `f31d5a7` | [16 đầu việc](g7.md), [CHG-005](coordination.md), [ADR 0003](decisions/0003-sales.md), [ma trận](g7/acceptance.md). Dùng PG tạm |
| G8 · ORDER BY và tiếp nhận | [12/13 tiêu chí lab](g8/results.md), giữ G7 | [16 đầu việc](g8.md), [CHG-006](coordination.md), [ADR 0004](decisions/0004-g8.md), [ma trận](g8/acceptance.md). Giữ G7 trong lab |
| G8.1 · Review và PERF-08 | [Đã kiểm chức năng, hoãn chấm](g8.1/results.md) | [16 đầu việc](g8.1.md), [CHG-007](coordination.md#chg-007), [ADR 0005](decisions/0005-g8.1.md), [tiêu chí](g8.1/acceptance.md). Giữ G7 |
| G9 · Đọc qua ORM | [G9.2 đạt 18/18 tổ hợp trong lab](g9.2/results.md) | [Kế hoạch](g9.md), [ma trận](g9/coverage.md), [ca thực tế trong lab](g9/baseline.md) |
| G9.3 · Kiểu và biểu thức | [Kế hoạch bốn luồng](g9.3.md) | [Đã kiểm 42 tổ hợp, 180 biến thể](g9.3/results.md) qua ba client. Chỉ đọc trong lab |
| G9.4 · Nhiều nguồn, nhóm và tập hợp | [Bốn luồng](g9.4.md) | [Đạt 78/78 và 324/324](g9.4/results.md) · [Đo hiệu năng riêng](g9.4/results.md#bench-94) |
| G9.5 · Truy vấn lồng và CTE | [Bốn luồng Rust](g9.5.md) | [Đã kiểm TDS 420/420 và 16/16](g9.5/results.md) · [Cách kiểm ngoại tuyến](g9.5/runbook.md) |
| G9.6 · Phân trang nhiều bảng | [Kết quả đọc qua TDS](g9.6/results.md) | [516 + 16 đã đạt](g9.6/results.md#kết-quả-từng-nghiệp-vụ), [BENCH-96 mở](g9.6/comparisons.md), hoãn 207 đường và staging mở 0/11 |
| G9.7 · ORM và T-SQL | [Bốn luồng](g9.7.md) | [Kết quả chức năng, 51/53 bước hồi quy](g9.7/results.md) · [Ma trận trên format 7](g9/coverage.md) |
| G9.8 · Tải quan hệ và scalar có thứ tự | [Kế hoạch](g9.8.md) | [62 nghiệp vụ, 186 tổ hợp, 18 quy trình](g9.8/results.md) · [REG-98 còn mở ở LOAD-01 mặc định](g9.8/results.md#load-01) |
| G9.9 · Biểu thức ngày và số tiền | [Format 9](g9.9.md) | [APP-99 đạt 876/876, REG-99 đạt 51/53](g9.9/results.md). R64–72 thêm 108 lượt đọc |
| G9.10 · Danh sách khóa | [Format 10 đã ghép](g9.10.md) | [80 nghiệp vụ, 972 lượt, 30 quy trình, 20 lượt T910. REG-910 còn mở](g9.10/results.md) |

**Quyết định phạm vi.** Giữ gateway chỉ đọc, một phiên TDS gắn với một kết nối PG. Mặc định dùng loopback trong lab. Đã thử chế độ yêu cầu TLS ở cả hai chặng trên máy tạm. Không tải SQL Server và chưa đối chiếu với SQL Server. Không dùng số liệu lab để cam kết SLA.

## Đồng bộ review G9.10

[Giới hạn](g9.10.md#giới-hạn-kế-hoạch-và-review) · [Quy ước](branch-review.md) · Nền [`g99/integration@ed4d537`](https://github.com/OrgGem/posql/commit/ed4d5373934ca8faa05f862a6027c42cc7270921). [Kế hoạch trên GitHub](https://github.com/OrgGem/posql/tree/plan/g9.10) ở `dd4dd74`. Bảng ghi riêng SHA trên GitHub đã được review và bản sửa cục bộ, cùng nền kế hoạch. Mỗi báo cáo chỉ áp dụng cho SHA ở cột GitHub.

| Nguồn | Nhánh chỉ đọc | GitHub đã review | Đầu báo cáo | Bản sửa cục bộ |
|---|---|---|---|---|
| `plan/g9.10` | `review/plan/g9.10` | `dd4dd74` | `16d9a42` | Không đổi |
| `g910/a-tds` | `review/g910/a-tds` | `d5a6176` | `454b2d7` | `2eda126` |
| `g910/b-compiler` | `review/g910/b-compiler` | `1d08604` | `d23db81` | Không đổi |
| `g910/c-postgres` | `review/g910/c-postgres` | `916755d` | `9488d2b` | `3fa2961` |
| `g910/d-integration` | `review/g910/d-integration` | `fca88da` | `4a7a557` | `991e94e` |
| `g910/integration` | `review/g910/integration` | `e48a37c` | `1b10ea6` | Ứng viên `e5f193e`, sau đó thêm hồ sơ |

**Review code.** Sáu dấu nhánh và SHA đều khớp. A, C và D đã nhận thay đổi mở format 10 nhưng thiếu test đồng hành `f8266d5` của B. Ca `invalid_graph_edits_never_produce_an_approved_paged_statement` phải dùng format 11 để kiểm từ chối. Đã ghép đúng commit này vào A `2eda126`, C `335fb7e`, D `60a19db`. B và bản ghép đã có sẵn. Các lần `cargo fmt --all --check` và `cargo test --locked --offline --workspace` sau khi dựng lại các crate nội bộ cho từng đầu nhánh đạt A 434, B 433, C 438, D 432. Mỗi nhánh có 8 ca cần lab riêng. Theo số test thực thi, B cũng qua độc lập. Phân biệt các tổng này với `--all-targets` ở S6.

**Review kế hoạch.** Báo cáo [`16d9a42`](https://github.com/OrgGem/posql/commit/16d9a4235bbf9284d8d69ce5095319af2f039635) đúng `plan/g9.10@dd4dd74`. Đã đối chiếu hai góp ý với Rust và bổ sung [ví dụ nullable T910.09](decisions/0016-g910.md#cờ-nullable-của-bộ-lọc) cùng [công thức slot và ví dụ vượt trần](decisions/0016-g910.md#ngân-sách-slot-trên-cả-câu) trên nhánh tích hợp. Review này chỉ áp dụng cho thiết kế.

Trong phiên hoạt động D kiểm cả sáu cặp G9.10 và sáu cặp G9.9 khi bắt đầu, mỗi 15 phút, trước và sau push, trước ghép và trước bàn giao. Khi có phản hồi, đối chiếu SHA của báo cáo và SHA nguồn rồi xử lý trên nhánh nguồn. Chưa có báo cáo không có nghĩa là đạt.

## Bàn giao G9.10

**Sau review.** [Ứng viên `e5f193e`](g9.10/results.md#sau-review) đạt 443 test Rust mặc định, 451 đủ feature và 100 Python. Giữ 972 lượt đọc, 30 quy trình, 16 CTE, 20 T910 và hai image × 10 format. BACK-05 dọn phiên trong 1,16 giây. LOAD-01 CI và mặc định đều đạt 9/9. REG-910 chưa niêm phong vì lỗi 50002 khi làm nóng đối chứng G7 ở lượt 24 của `quick`. D giữ lịch lỗi, phối hợp A/C thu mã lỗi PG trong lần chấm kế tiếp. B giữ nguyên SQL. Hoãn 207 đường và giữ staging mở 0/11.

**Lần đầu ở `fa4b6f2`.** 441 test Rust mặc định, 449 đủ feature, 97 Python. Cả hai image đều qua 10 format. Đã xác nhận quay lui về v9 trên cùng PG. Hai bước còn mở từ G9.9 đã qua trên `fa4b6f2`, gồm `quick` 32/32 và LOAD-01 mặc định 9/9. Lần này `g5-lab` vượt hạn dọn 10 giây và LOAD-01 CI đạt 8/9, đỉnh chênh p95 15,623 ms. Không niêm phong REG-910. A/D tách thời gian probe khỏi dọn phiên. A/C/D điều tra đỉnh p95, B giữ cặp SQL đối chứng. [Hồ sơ, giới hạn và điều kiện chốt](g9.10/results.md#hồi-quy).

[20 việc](g9.10.md#công-việc-theo-luồng) · [CHG-017](coordination.md#chg-017) · [v0.17](contracts.md#v017--chg-017) · [Các bước ghép](g9.10.md#thứ-tự-ghép). Bàn giao tại [S6](g9.10/results.md). Xem [runbook](g9.10/runbook.md) để kiểm hồ sơ hoặc chạy lại trên checkout sạch.

| Luồng | Đầu ra cần giao | Phần việc sau G9.9 |
|---|---|---|
| [A910](streams/a-tds.md#kế-hoạch-g910) | RPC, metadata, giới hạn, hủy và dọn phiên | Ghép lỗi TDS với trạng thái PG tại bước 20 G7, đo thời gian chờ và ghi |
| [B910](streams/b-compiler.md#kế-hoạch-g910) | Phân giải IN, NOT IN, OPENJSON và EXISTS giới hạn | Giữ SQL tĩnh của Sales.First và NoTable để đối chứng |
| [C910](streams/c-postgres.md#kế-hoạch-g910) | int4[], nguồn ẩn, quyền, vòng đời và cache | Ghi PID và lỗi PG đầu tiên, đo chi phí chuẩn bị câu nhỏ |
| [D910](streams/d-integration.md#kế-hoạch-g910) | Kiểu dùng chung, baseline, APP, FLOW, T910, kiểm chứng, hồ sơ | Cô lập hai lịch tải cũ, giữ ngưỡng và lịch sử, kiểm quay lui |

## Đồng bộ review G9.9

[Giới hạn](g9.9.md#giới-hạn-kế-hoạch-và-review) · [Quy ước](branch-review.md) · Nền [`g98/integration@278d42c`](https://github.com/OrgGem/posql/commit/278d42c3d705f7eb1d6cfd6b6fd980cb219fb92d). Đã push [`plan/g9.9@8a3941d`](https://github.com/OrgGem/posql/commit/8a3941d5f40a4b7530a546b4856f6c9014294303) và kiểm SHA trước khi tách năm nhánh local. [Review `1207e5f`](https://github.com/OrgGem/posql/blob/1207e5f6145cbcc8fcd3edc7b64810c96965c61d/REVIEW.md) khớp nhánh và SHA của kế hoạch. Đã push đồng thời bốn nhánh phát triển và nhánh tích hợp ngày 02-01-2027. Đối chiếu sau push lúc `2027-01-02T06:40:08Z` và kiểm lại lúc `2027-01-02T06:55:44Z`, cả năm SHA khớp local. Đến `2027-01-02T10:29:18Z`, đã đọc đủ năm báo cáo code. Tên nhánh và SHA được review khớp cả năm đầu nhánh trên GitHub. Giữ nguyên hồ sơ S6 tại `4d7da84`.

| Nhánh G9.9 | Commit trên GitHub | Review khớp SHA |
|---|---|---|
| `g99/a-tds` | [`0fae183`](https://github.com/OrgGem/posql/commit/0fae1834cc543fc33d0b2f628ee63d1e2cf896f6) | [`06336a2`](https://github.com/OrgGem/posql/blob/06336a2f97b30ae2aef845dae715e6209ca4466c/REVIEW.md) |
| `g99/b-compiler` | [`661f834`](https://github.com/OrgGem/posql/commit/661f834792487218493163b5f77ea4ee8a47a20b) | [`13c958e`](https://github.com/OrgGem/posql/blob/13c958edd74c96018369af4e535f4fb317fe4a62/REVIEW.md) |
| `g99/c-postgres` | [`b273418`](https://github.com/OrgGem/posql/commit/b273418a763df3bfb5dfe17503c4cd58aab8910d) | [`44a81ec`](https://github.com/OrgGem/posql/blob/44a81ecffac1adeef640637eda2f6db300163259/REVIEW.md) |
| `g99/d-integration` | [`f1617c9`](https://github.com/OrgGem/posql/commit/f1617c9c12c9c83c0b216e87baec160c99172efe) | [`367a607`](https://github.com/OrgGem/posql/blob/367a60742bd5b7cab50baa3e81a792e37dadef9f/REVIEW.md) |
| `g99/integration` | [`ed4d537`](https://github.com/OrgGem/posql/commit/ed4d5373934ca8faa05f862a6027c42cc7270921) | [`a083030`](https://github.com/OrgGem/posql/blob/a083030ba3a0bf8d316dd979b92709f8ff5e883c/REVIEW.md) |

**Review sau push.** Không có lỗi chức năng mới được báo cáo. B/C đã có test cho R72, COALESCE, cột trong ngoặc, chứng cứ khi chỉ WHERE có biểu thức và thứ tự nguồn ẩn. D giữ 57 lượt COMPOSE-99. Đối chiếu lại [hồ sơ G9.9](g9.9/results.md) xác nhận APP-99 đạt 876/876, REG-99 còn 51/53. Giữ [kế hoạch xử lý quick và LOAD-01](g9.10/regression.md). Cấu hình LOAD-01 CI có 0/9 lượt vượt ngưỡng, tức đạt 9/9. Ca sai số của Tedious là [W73](g9.9/tds.md) ngoài ma trận. [R68](g9.9/commands.jsonl) loại sản phẩm 5.

**A1 còn thiếu bằng chứng GitHub Actions.** API trả 0 lượt chạy trên từng SHA trong bảng. [Workflow](../.github/workflows/gateway.yml) chỉ tự chạy khi push lên main. Job `rust-all-features` cũng có thể chạy qua PR hoặc kích hoạt thủ công, không chạy theo lịch. A/D cần ghi URL và kết quả job khi có lần chạy phù hợp. Kết quả lab đủ feature và cấu hình LOAD-01 CI không xác nhận job này.

**Xử lý phản hồi.** Đối chiếu [lệnh R72](g9.9/commands.jsonl) cho thấy phép cộng ở WHERE và phép trừ ở SELECT độc lập. Cả hai phép tính dùng hai cột (12,2). Giữ miền số đã thử, từ chối trừ (13,2) cho (12,2). [ADR 0015](decisions/0015-g99.md) ghi quy tắc chọn một đường xử lý cho cả câu và dừng khi bị từ chối. Kiểm chéo còn thấy lỗi ở COALESCE trong IS NULL, cột có ngoặc và kiểm chứng khi chỉ WHERE có biểu thức. D, C, B sửa ở `bdb57e6`, `0bf882b`, `1d870d3`. D thêm hồi quy ở `691387e`. Dừng S6 cũ tại `843ffb3` và chạy lại từ đầu tại `4d7da84`.

| Chủ trì | Nguồn | Nhánh chỉ đọc | Phụ thuộc và phần cần kiểm |
|---|---|---|---|
| D cùng A/B/C | `plan/g9.9` | `review/plan/g9.9` | Từ `278d42c`. Thiết kế, các ca tiền kiểm, ranh giới và cách tính |
| A | `g99/a-tds` | `review/g99/a-tds` | SHA kế hoạch chốt + D core, B snapshot và scalar. TDS, phiên, job CI |
| B | `g99/b-compiler` | `review/g99/b-compiler` | SHA kế hoạch chốt + D core. Catalog, phép toán và emitter |
| C | `g99/c-postgres` | `review/g99/c-postgres` | SHA kế hoạch chốt + D core và B. Kiểu, nguồn, quyền, cache và dọn PG |
| D | `g99/d-integration` | `review/g99/d-integration` | SHA kế hoạch chốt. Core trước, ứng dụng và bộ kiểm sau |
| D ghép | `g99/integration` | `review/g99/integration` | Cùng SHA kế hoạch + commit A/B/C/D đã kiểm. Đối chiếu lệnh, dữ liệu và hồi quy trên một SHA |

D kiểm đủ sáu cặp cùng G9.8 theo [lịch](branch-review.md#kiểm-tra-từ-github). Khi có báo cáo, so cả SHA được review và SHA đầu báo cáo. Ghi quyết định và test trên nhánh nguồn. Không ghi vào `review/**`.

## Bàn giao G9.9

[20 việc và thứ tự ghép](g9.9.md#công-việc-theo-luồng) · [CHG-016](coordination.md#chg-016) · [v0.16](contracts.md#v016--chg-016) · [Các việc sau review](g9.9.md#việc-còn-lại-sau-review-g98).

| Luồng | Mốc ghép và tài liệu bàn giao | Phần cần giữ khi phát triển tiếp |
|---|---|---|
| [A99](streams/a-tds.md#bàn-giao-g99) | `6759061`, tài liệu `0fae183`. [TDS, ordinal, hủy, giới hạn driver](g9.9/tds.md) | Kiểm lại DONE_ATTN và W73 khi đổi driver. Job Rust đủ feature đã chạy lệnh tương ứng trong lab. Chưa có kết quả Actions cho code |
| [B99](streams/b-compiler.md#bàn-giao-g99) | `1d870d3`, tài liệu `661f834`. [Resolver, kiểu và SQL](decisions/0015-g99.md) | Giữ kiểm tra cả WHERE và SELECT, đối chứng COUNT, T98 và các profile cũ. Thêm ca từ chối khi mở miền số |
| [C99](streams/c-postgres.md#bàn-giao-g99) | `7a842d7`, tài liệu `b273418`. [Nguồn ẩn, kiểu, khóa và rollback](g9.9/postgres.md) | Giữ kiểm tra cờ trước BEGIN và kiểm chứng dưới khóa trên cả cache nóng và tập rỗng. Đo theo chốt đồng bộ khi thay vòng đời |
| [D99](streams/d-integration.md#bàn-giao-g99) | `691387e`, tài liệu `f1617c9`. [Bộ lệnh và cách chấm](g9.9/acceptance.md) | D giữ đối chứng v8, hồ sơ S0–S5, ứng viên S6 và kết quả review riêng. Không tính lượt image, CTE hay lần thử lại vào APP-99 |

**[S6 trên `4d7da84`](g9.9/results.md).** APP-99 đạt 876/876, 16 CTE, 24 quy trình, 24 lượt T99 và 57 lượt đổi mapping. Hai image qua cả chín format. Đã qua 418 test Rust mặc định, 424 khi bật đủ feature và 91 test Python. [REG-99 còn mở ở 51/53](g9.9/results.md#hồi-quy). `quick` dừng ở ca 20/32 trên G7 dù chạy riêng. [LOAD-01 mặc định](g9.9/results.md#load-01) có 1/9 lượt vượt 10 ms. CI đạt 9/9. D giữ bằng chứng và lịch sử thất bại. A/C cần xác định nguyên nhân mất phiên G7 và chênh p95 của profile tĩnh trước khi kiểm lại. [Lệnh tái lập](g9.9/runbook.md) · [Manifest](evidence/g9/4d7da84/g9.9/manifest.json).

REG-98 vẫn 52/53. Không chạy 207 đường hoặc PERF-08. Staging mở 0/11.

## Đồng bộ review G9.8

[Giới hạn](g9.8.md#giới-hạn-kế-hoạch-và-review) · [Quy ước](branch-review.md) · Nền [`g97/integration@72b5b58`](https://github.com/OrgGem/posql/commit/72b5b5832fe7b7ee5be17846c7b627b80b24faa4). Đã push [`plan/g9.8@a5db713`](https://github.com/OrgGem/posql/commit/a5db7130dcec62b4dd35f54f2ff4a7da55ae93fd) và kiểm SHA GitHub trước khi tách A, B, C, D và nhánh tích hợp. Nhánh kế hoạch giữ mốc gốc. Đã push năm nhánh triển khai, kiểm lại GitHub lúc `2027-01-01T02:53:25Z`. Tất cả báo cáo khớp đúng nguồn và SHA. Không phát hiện lỗi chức năng mới chặn ghép. [Bảng phân việc còn lại cho G9.9](g9.9.md#việc-còn-lại-sau-review-g98).

| Phụ trách | Nguồn | Nhánh chỉ đọc | Trạng thái và đầu vào |
|---|---|---|---|
| Chung | `plan/g9.8` | `review/plan/g9.8` | `a41478b` đánh giá đúng `a5db713`, không có điểm chặn |
| A | `g98/a-tds` | `review/g98/a-tds` | `7905f1c`, mã `a7aa955`. Nhận D và B. Metadata, RPC, hủy và kết thúc phiên · [`6e70757`](https://github.com/OrgGem/posql/blob/6e7075753eed18b1c6bcf5fd96e6cd62dcbb27b1/REVIEW.md) · A1–2 |
| B | `g98/b-compiler` | `review/g98/b-compiler` | `d16d52f`, mã `6787b9a`. Nhận D, thêm catalog và phân giải khối · [`46d4e8a`](https://github.com/OrgGem/posql/blob/46d4e8a1c9180fb6ed9f458faff172539d99a5c7/REVIEW.md) · B1–2 |
| C | `g98/c-postgres` | `review/g98/c-postgres` | `0f37ed1`, mã `a461c71`. Nhận B và D, kiểm quyền, nguồn vật lý và cache · [`cf8d9d1`](https://github.com/OrgGem/posql/blob/cf8d9d10a14171bcc65ac3e221bee31d71135240/REVIEW.md) · C1–2 |
| D | `g98/d-integration` | `review/g98/d-integration` | `8ac01d1` gồm core `d3aed8d`, ba client, bộ kiểm và sửa fixture MAP-96 · [`edd9ba7`](https://github.com/OrgGem/posql/blob/edd9ba775524c2c44e7c1ef3ed8d1048cc043e02/REVIEW.md) · D1–2 |
| Ghép | `g98/integration` | `review/g98/integration` | `278d42c` công bố kết quả. Ứng viên sạch `71f3c4b` chứa cả bốn đầu nhánh · [`4c5e770`](https://github.com/OrgGem/posql/blob/4c5e77050f4c33d8054ff0523327f6cb289d4c42/REVIEW.md) · I1–3 |

D kiểm sáu cặp G9.7 và sáu cặp G9.8 theo [lịch đồng bộ](branch-review.md#kiểm-tra-từ-github). Năm điểm tự kiểm trước push được ghi trong [hồ sơ tiền kiểm](g9.8/acceptance.md#sửa-sau-review-ngày-31-12-2026). [Review tự động](https://github.com/OrgGem/posql/blob/a41478b32db45c1ea6077f718b04be43f557c55b/REVIEW.md) đề nghị hai ca hồi quy. B đã kiểm [bảng phân tuyến v7 và v8](../crates/posql-compiler/src/catalog/block_tests/dispatch.rs). C đã kiểm [đếm theo cha xen kẽ COUNT toàn câu](../crates/posql-postgres/src/catalog_lab/blocks.rs) trong cùng phiên, số hàng lần lượt 6, 6, 1, 6, 6. `Checked.scoped_counts` đã có ở nền `a5db713`. Phạm vi cần kiểm là việc dùng lại cho scalar trong khối mới.

## Bàn giao G9.8

[20 việc](g9.8.md#công-việc-theo-luồng) · [CHG-015](coordination.md#chg-015) · [v0.15](contracts.md#v015--chg-015) · [Điều kiện nghiệm thu](g9.8/acceptance.md).

| Luồng | Bàn giao cho | Phần kiểm liên luồng |
|---|---|---|
| [A98](streams/a-tds.md#bàn-giao-g98) | B, C, D | Gói RPC, thứ tự khai báo, NULL, số hàng thật, kết thúc khi lỗi hoặc hủy |
| [B98](streams/b-compiler.md#bàn-giao-g98) | A, C | Phân giải tên, khóa, phạm vi, thứ tự slot toàn câu và SQL tham số hóa |
| [C98](streams/c-postgres.md#bàn-giao-g98) | A, D | Quyền, cột ẩn, nguồn và kiểu dưới khóa, cache, giới hạn sau JOIN, rollback |
| [D98](streams/d-integration.md#bàn-giao-g98) | A, B, C và tích hợp | Kiểu dùng chung, đối tượng ORM và liên kết, kiểm độc lập từ fixture, hai image và hồ sơ hồi quy |

**D98.5 còn mở phần LOAD-01 mặc định.** D giữ hồ sơ ba lần mặc định và một lần CI, giao A và C phân tích độ trễ. Đã kiểm đúng 16 tổ hợp image và format. B giữ đối chứng compiler cho 38 lệnh.

[Kết quả theo từng bước](g9.8/results.md#các-bước-ghép) · [Hồ sơ S6](evidence/g9/71f3c4b/g9.8/manifest.json) · [Hồi quy](g9.8/results.md#hồi-quy) · [Quay lui](g9.8/runbook.md#dựng-và-chạy-trên-một-sha). Khi mở rộng truy vấn, A và D đối chiếu nhãn theo vị trí, B kiểm khóa của từng khối cùng bảng slot toàn câu, C kiểm nguồn và quyền trên cả trang rỗng. Giữ các ca từ chối và kiểm thêm phiên còn dùng được sau lỗi trước executor.

## Đồng bộ review G9.7

[Phạm vi](g9.7.md#giới-hạn-kế-hoạch-và-review) · [Quy ước](branch-review.md) · Nền [`g96/integration@4d6ab34`](https://github.com/OrgGem/posql/commit/4d6ab34b71041737d5d5320b342c854b5b8d3ee8). Đã push [`plan/g9.7@5c7e8be`](https://github.com/OrgGem/posql/commit/5c7e8befebb7f5c84fac0aeda1c601156a644f39) trước khi tách bốn luồng. **Đã push cả năm nhánh trong cùng một giao dịch Git**. Lúc `2026-12-28T18:56:18Z`, năm SHA đầy đủ trên GitHub khớp máy làm việc. Nhánh ghép chứa cả bốn đầu nhánh. Đối chiếu `2026-12-31T01:03:45Z`, đủ năm báo cáo code đúng SHA, không có điểm chặn. D giữ REG-97 ở 51/53.

| Luồng | Nguồn | Nhánh chỉ đọc | Mã và phụ thuộc |
|---|---|---|---|
| Chung | `plan/g9.7` | `review/plan/g9.7` | [ff7e936](https://github.com/OrgGem/posql/blob/ff7e936ad05cda8edc548932297dad68b105b088/REVIEW.md) khớp `5c7e8be`. Ba góp ý đã đối chiếu ở nhánh nguồn |
| A | `g97/a-tds` | `review/g97/a-tds` | [`9a42049`](https://github.com/OrgGem/posql/commit/9a42049c79779942f5ffe1f75a3d6cf073a0529b). Quan sát `f92fdbb` nhận lệnh D `be3d3b0` |
| B | `g97/b-compiler` | `review/g97/b-compiler` | [`c1d54fa`](https://github.com/OrgGem/posql/commit/c1d54fab74f2c4202f35ea373a5f6455693d151b). D `b66ad4a`, snapshot `db55bc7`, compiler `ffeaa4d` |
| C | `g97/c-postgres` | `review/g97/c-postgres` | [`8d24525`](https://github.com/OrgGem/posql/commit/8d245257ffb9c89c0b6cdc77b281f6eeed32a3c9). Xác minh `58e49ca` nhận B `ffeaa4d` qua `0181637` |
| D | `g97/d-integration` | `review/g97/d-integration` | [`3c62e6d`](https://github.com/OrgGem/posql/commit/3c62e6d95c25eee6c9de650ef293533c42b0d84d). Core `b66ad4a`, ba client và bộ kiểm tới `be3d3b0` |
| Ghép | `g97/integration` | `review/g97/integration` | [`72b5b58`](https://github.com/OrgGem/posql/commit/72b5b5832fe7b7ee5be17846c7b627b80b24faa4). Ứng viên `226528c7160b77ceb41da6c3e57de531cf5cb4db`. Sau S6 chỉ ghép tài liệu, công cụ kiểm độc lập và bằng chứng |

**Góp ý trên mã G9.7.** A tiếp tục tách observer bằng feature `catalog-lab`. B phân tuyến theo AST và kiểu catalog tĩnh, không phụ thuộc giá trị bind. C giữ kiểm trần trước khi truy cập hai mảng 128 phần tử, bổ sung ca hai nút cha dùng chung một nút con ngoài `Op::And(1, 1)` đã có. D đối chiếu bảng bước với tập ID và tách target Cargo giữa các worktree. Theo dõi lại tại S0–S6. Báo cáo chỉ đọc [A 94525d2](https://github.com/OrgGem/posql/blob/94525d23580e3ac75ca7dc3e54122b1e3d1c2d00/REVIEW.md) · [B e6a4523](https://github.com/OrgGem/posql/blob/e6a45238fe85ca29ab0c22bda5b3f73c81fb04b3/REVIEW.md) · [C 73a98d1](https://github.com/OrgGem/posql/blob/73a98d1c73a44d156c6942890c05ab7b9236f68f/REVIEW.md) · [D cc27836](https://github.com/OrgGem/posql/blob/cc27836a038b126b3f607b41a50fa939a6d560b1/REVIEW.md) · [Ghép 9799d91](https://github.com/OrgGem/posql/blob/9799d91b3c8901e3b1a9d49b2f42606e4a5e3c95/REVIEW.md).

**Xử lý review kế hoạch.** [ADR 0013](decisions/0013-g97.md) phân biệt vị trí của ba dạng EXISTS và ghi phiên bản provider sinh 20 tham số. [Kiểm Rust ngoài bộ chính](g9.7/dispatch.rs) đối chiếu ba nhánh trên cùng snapshot. C tự kiểm hai miền trang và thử thay miền, thiếu khóa và sửa slot trong [test PostgreSQL](../crates/posql-postgres/src/catalog/read/tests.rs). Không ghi lên nhánh review. [Chi tiết phản hồi](g9.7/results.md#review-và-giới-hạn).

## Bàn giao G9.7

[CHG-014](coordination.md#chg-014) · [20 việc](g9.7.md#công-việc-theo-luồng) · [Ứng dụng và hồi quy](g9.7/results.md) · [Kiểm chứng từ checkout sạch](g9.7/runbook.md)

| Luồng | Đã giao | Khi tiếp tục |
|---|---|---|
| [A97](streams/a-tds.md#bàn-giao-g97) | 142 RPC và 2 SQLBatch mỗi format, metadata, lỗi, hủy và vòng đời | Giữ kiểm kiểu thật trên dây khi đổi provider hoặc thêm kiểu |
| [B97](streams/b-compiler.md#bàn-giao-g97) | Biểu thức có kiểu, tiền tố, EXISTS, PK, nhóm và trang, CASE ổn định khi rebind | Xác định dạng lệnh còn thiếu từ Include, truy vấn lồng và tập bind lớn |
| [C97](streams/c-postgres.md#bàn-giao-g97) | Kiểm độc lập nguồn, quyền, khóa, slot và cache trên PG 17.12 | Giữ ràng buộc chứng cứ khi hợp nhất các loại kế hoạch, kiểm biến đổi dữ liệu sau prepare |
| [D97](streams/d-integration.md#bàn-giao-g97) | 660 + 16, 12 quy trình, 8 lần đếm lại, 16 ca đổi mapping, 58 lệnh biên | Đọc hồ sơ ngoại tuyến, kiểm lại giới hạn theo app thật khi có Q-01, Q-03, Q-04 |

Khi tiếp tục G9.8, kiểm cả sáu cặp G9.7 và sáu cặp G9.8 theo [lịch đồng bộ](branch-review.md#kiểm-tra-từ-github). Mỗi luồng cập nhật trên nhánh nguồn của mình.

## Đồng bộ review G9.6

**Đã push cả năm nhánh trong cùng một giao dịch Git ngày 28-12-2026.** Đã đối chiếu lại năm SHA đầy đủ trên GitHub với local. Nhánh tích hợp chứa cả bốn đầu nhánh phát triển. Đã nhận đủ năm báo cáo khớp SHA lúc triển khai G9.7. Không có điểm chặn mới. Bảng bên dưới tiếp tục giữ lịch sử xử lý ở các phiên bản trước.

| Nhánh GitHub | Commit đã push | Tình trạng review sau push |
|---|---|---|
| [`g96/a-tds`](https://github.com/OrgGem/posql/tree/g96/a-tds) | [`b8dbf0ac25418b40015fcfb00753352987215388`](https://github.com/OrgGem/posql/commit/b8dbf0ac25418b40015fcfb00753352987215388) | [9b1a219](https://github.com/OrgGem/posql/blob/9b1a219beaf4422329770101793f1e2dd2299d63/REVIEW.md) khớp SHA |
| [`g96/b-compiler`](https://github.com/OrgGem/posql/tree/g96/b-compiler) | [`9cf5df1536b149e779e3160bebd859d71de65bcc`](https://github.com/OrgGem/posql/commit/9cf5df1536b149e779e3160bebd859d71de65bcc) | [5327246](https://github.com/OrgGem/posql/blob/532724667f5f71b8d4fb386e295df73fbe913be2/REVIEW.md) khớp SHA |
| [`g96/c-postgres`](https://github.com/OrgGem/posql/tree/g96/c-postgres) | [`4d8d61a23eb2f60a4d8d63907ef827f08eeff1aa`](https://github.com/OrgGem/posql/commit/4d8d61a23eb2f60a4d8d63907ef827f08eeff1aa) | [0c75073](https://github.com/OrgGem/posql/blob/0c750736237c0864a45ddc5bc227a8e51d0f401f/REVIEW.md) khớp SHA |
| [`g96/d-integration`](https://github.com/OrgGem/posql/tree/g96/d-integration) | [`708978fb6a198d34ff10e6dd745d7d921db43ccd`](https://github.com/OrgGem/posql/commit/708978fb6a198d34ff10e6dd745d7d921db43ccd) | [39712c4](https://github.com/OrgGem/posql/blob/39712c4bee4167dedff02e3fb13bb2dd0f2bbd5b/REVIEW.md) khớp SHA |
| [`g96/integration`](https://github.com/OrgGem/posql/tree/g96/integration) | [`4d6ab34b71041737d5d5320b342c854b5b8d3ee8`](https://github.com/OrgGem/posql/commit/4d6ab34b71041737d5d5320b342c854b5b8d3ee8) | [972806c](https://github.com/OrgGem/posql/blob/972806c407b8824f787130cda4838d9a81f98524/REVIEW.md) khớp SHA |

[Giới hạn kế hoạch](g9.6.md#giới-hạn-kế-hoạch-và-review) · [Quy trình chỉ đọc](branch-review.md). Nền [`g95/integration@0d711ea712d346c0d7938a35cc01c695c5eaac91`](https://github.com/OrgGem/posql/commit/0d711ea712d346c0d7938a35cc01c695c5eaac91). Đã push [kế hoạch](https://github.com/OrgGem/posql/tree/plan/g9.6) tại `1d0960a`. [Báo cáo `d1343dd`](https://github.com/OrgGem/posql/blob/d1343ddfa544ddf52cc9d99deff4a440c08aef57/REVIEW.md) khớp SHA kế hoạch. B bổ sung [test phân luồng DISTINCT, CTE và EXISTS](../crates/posql-compiler/src/catalog/paging_tests/dispatch.rs). C kiểm lại cấu trúc EXISTS lồng. D bổ sung [ca đổi ID và thử sau lỗi](../tests/clients/orm/map96.py) cùng [bốn RPC bọc DISTINCT](../tests/clients/orm/walk96.py). Đã kiểm đồng thời các nhánh nguồn và review định kỳ trong phiên, trước ghép và trước bàn giao. [Manifest](evidence/g9/b33ee2c/g9.6/manifest.json) ghi SHA đầy đủ. Các review hiện có không chặn SHA được review. Các commit xử lý tiếp đã lên GitHub, chờ review đúng SHA mới. Không ghi nhánh `review/**`.

| Nhánh nguồn | SHA GitHub đã review | Review chỉ đọc | Xử lý ở bản ghép |
|---|---|---|---|
| `plan/g9.6` | `1d0960a` | [d1343dd](https://github.com/OrgGem/posql/blob/d1343ddfa544ddf52cc9d99deff4a440c08aef57/REVIEW.md) | Chốt thứ tự, giới hạn lớp bọc, ca âm và kiểm ID |
| `g96/a-tds` | `dbffbc6` | [ddfa011](https://github.com/OrgGem/posql/blob/ddfa01113b20d5294a368089225e3c9d0df1d4f4/REVIEW.md) | `ce9d7a5` xác nhận tách quan sát lab, thử hủy khi reload và dừng |
| `g96/b-compiler` | `82e2762` | [4d653a8](https://github.com/OrgGem/posql/blob/4d653a82657e41eb0d630b99244757548792fe0c/REVIEW.md) | `bfc4999`, `88b0e7e` kiểm khóa thứ chín và đối chiếu quy tắc ở C |
| `g96/c-postgres` | `f3aee9e` | [44a2f88](https://github.com/OrgGem/posql/blob/44a2f888a5094205d659d7b1e0bdf5a3b7d63b34/REVIEW.md) | `e515155` tách thay đổi kiểu, OID và vị trí cột trên cache nóng |
| `g96/d-integration` | `948cfef` | [0d1c4fb](https://github.com/OrgGem/posql/blob/0d1c4fb8042e4ca26d4b1272389deef02b9914bc/REVIEW.md) | `d21bbad` ghim đối số theo cỡ, tách SEEK và băm rõ từng phần khi quay lui |
| `g96/integration` | `6fd1c0b` | [de55e35](https://github.com/OrgGem/posql/blob/de55e354a1b185945a48a086ace4266cf5f4fe50/REVIEW.md) | Đo lại từ S0 trên mã khôi phục. SHA chức năng S6 là `b33ee2c` |

## Bàn giao G9.6

[CHG-013](coordination.md#chg-013) · [20 việc](g9.6.md#công-việc-theo-luồng) · [Ma trận ứng dụng](g9.6/results.md#kết-quả-từng-nghiệp-vụ) · [Kết luận theo ô](g9.6/comparisons.md)

| Luồng | Kết quả tại `b33ee2c` | Việc tiếp theo |
|---|---|---|
| [A96](streams/a-tds.md#bàn-giao-g96) | 236 bind, 528 ca biên và vòng đời TLS qua TDS | Giữ metadata và lỗi khi mở thêm kiểu. Đo phía client ở R36 |
| [B96](streams/b-compiler.md#bàn-giao-g96) | 129 test compiler, 15 catalog, R35–R42 qua ba client | Phân loại truy vấn ORM chưa hỗ trợ. Đối chiếu SQL và slot R36 với C |
| [C96](streams/c-postgres.md#bàn-giao-g96) | 23 điểm đồng bộ, 16 cây kế hoạch, không còn phiên PG | Kiểm kế hoạch LEFT JOIN và thời gian chờ PG riêng R36 |
| [D96](streams/d-integration.md#bàn-giao-g96) | 516 + 16, WALK, BACK, 53 bước, 12 ma trận image và 937 lượt | Thu luồng đọc đã ẩn danh để đánh giá theo nghiệp vụ. Giữ 47 ô nhiễu, 6 ô trùng hash và cảnh báo R36 mở |

**Khôi phục.** Sau khi Cloud kết nối lại, kho cục bộ thiếu đối tượng `150bd79` và GitHub không có SHA đó. Chưa đủ dữ liệu xác định nguyên nhân hay khẳng định trùng byte. Không nối mẫu cũ. [Dữ liệu của sáu commit tạm](evidence/g9/b33ee2c/g9.6/development/merges.json) cho phép dựng lại S0–S4 từ lịch sử đầy đủ. [Cách kiểm](g9.6/runbook.md).

G9 tiếp tục mở. BENCH-95 vẫn còn 17 ô chưa kết luận. Chưa có phần trăm tương thích SQL Server hay ứng dụng thật. Hoãn 207 đường và giữ staging mở 0/11.

## Đồng bộ review G9.5

[Giới hạn kế hoạch](g9.5.md#giới-hạn-kế-hoạch-và-review) · [Quy trình](branch-review.md). Nền `g94/integration@d35a2e1bc1f74f4ac5e5a527595983339562c518`. Đã kiểm 12 cặp nguồn và báo cáo G9.4–G9.5. Đã đẩy `plan/g9.5@7ad398f6c5d7ca17002fb31611923258a8e39000` lên GitHub và đẩy đủ năm nhánh triển khai cùng gốc lên GitHub. Báo cáo [`review/plan/g9.5@d7d9263`](https://github.com/OrgGem/posql/blob/d7d9263b1ab8037b86ddac8324dda3ff022c714c/REVIEW.md) khớp nhánh và SHA kế hoạch. Đã đối chiếu báo cáo A `97ee7e0`, B `e4f7545`, C `63dd520`, D `4d99754` và bản ghép `7731bc3` với đúng năm SHA nguồn G9.5 trong bảng dưới.

**Xử lý review kế hoạch.** Reviewer xác nhận parser nhận 10 câu và format 4 từ chối cả 10. Đã kiểm tra rủi ro chọn nhầm kế hoạch. `valid_plan` kiểm phiên bản, đồ thị và loại trừ `join` lẫn `relation` khi có `scoped`. Sau khi khóa nguồn, adapter chỉ chấp nhận đúng một trong hai mô hình có occurrence. C bổ sung [kiểm tra tổ hợp và nguồn gốc cột](../crates/posql-postgres/src/catalog/scoped/tests.rs) tại `0548f77`. D giữ từng mốc S0–S6 và báo cáo số lượt đo thực tế. Ước tính 25 ngày trong kế hoạch dùng để phân việc, không quyết định nghiệm thu.

| Chủ trì | Nguồn | Review chỉ đọc | Nền và nội dung |
|---|---|---|---|
| D cùng A/B/C | `plan/g9.5` | `review/plan/g9.5` | Từ `d35a2e1`. Hợp đồng, dữ liệu, việc và điều kiện nghiệm thu |
| A | [`g95/a-tds`](https://github.com/OrgGem/posql/tree/g95/a-tds) | `review/g95/a-tds` | `2510ca1`. RPC, metadata và vòng đời |
| B | [`g95/b-compiler`](https://github.com/OrgGem/posql/tree/g95/b-compiler) | `review/g95/b-compiler` | `6b69389`. Format 5, phạm vi tên và SQL |
| C | [`g95/c-postgres`](https://github.com/OrgGem/posql/tree/g95/c-postgres) | `review/g95/c-postgres` | `0548f77`. Xác minh từng tầng, cache và giao dịch |
| D | [`g95/d-integration`](https://github.com/OrgGem/posql/tree/g95/d-integration) | `review/g95/d-integration` | `a9f2798`. Core, client, điều phối và BENCH-95 |
| D | [`g95/integration`](https://github.com/OrgGem/posql/tree/g95/integration) | `review/g95/integration` | `0d711ea`, ứng viên đã kiểm `7aa2d04`. Ghép A–D theo SHA, kiểm từng bước và quay lui |

## Bàn giao G9.5

**Trước S0.** [Rust](g9.5/preflight.rs) nhận 10/10 câu tại parser, v4 với bảy bảng từ chối đủ 10 ở compiler. [EF Core](g9.5/linq.md) tạo 32 lệnh ngoại tuyến. [PostgreSQL](g9.5/fixture.md) khớp 32/32 ca và 8/8 CTE. [Dữ liệu đo](g9.5/performance.md) đã kiểm 39 phép đọc trên PG. [Kết quả BENCH-95](g9.5/results.md#bench-95) tách khỏi BENCH-94. Cả hai còn mở.

**S6.** [Hồ sơ chức năng](g9.5/results.md#hồ-sơ-chức-năng) và [số đo](g9.5/comparisons.md) dùng mã `7aa2d04`. Ngày 27-12-2026 đã push cùng lúc bốn nhánh phát triển và nhánh tích hợp. Bản ghép `0d711ea` kèm hồ sơ đã kiểm từ clone sạch. Đã đối chiếu đủ năm SHA với remote. Mỗi cây mã tương ứng đã qua `cargo check --offline --locked --workspace --all-targets --all-features` riêng cho bảy crate Rust. [Trình kiểm G9.5](g9.5/verify.py) đọc lại được cả 17 hồ sơ BENCH-95. Trạng thái xuất bản và kết luận review được theo dõi riêng.

| Luồng | Kết quả | Việc còn lại |
|---|---|---|
| [A95](streams/a-tds.md#bàn-giao-g95) | 112 bind RPC, metadata, DONE, hủy và truyền hàng | Theo dõi thời gian đến hàng đầu, áp lực ghi và TLS |
| [B95](streams/b-compiler.md#bàn-giao-g95) | Phạm vi tên, FK, slot, schema và SQL từ cây đã phân giải | Giữ từ chối ngoài phạm vi và đo riêng chi phí dịch |
| [C95](streams/c-postgres.md#bàn-giao-g95) | Kiểm nguồn, OID, cache, RowDescription và dọn sau lỗi | Đối chiếu vòng lặp PG và phương án generic, custom khi đo lại |
| [D95](streams/d-integration.md#bàn-giao-g95) | Ghép S0–S6, ma trận, hồi quy, hai image và BENCH-95 | Giữ mốc, phân loại từng ô đo và đồng bộ review theo SHA |

D giữ [hợp đồng bàn giao](coordination.md#chg-012). A, B và C dùng chung giao diện Rust ở `e4ff764`. Release S0 `d7f0b54` đã qua 324 ca trên cả v4 và v5. Với v4 bảy bảng, cả G9.4 và S0 đều chặn đúng 96 ca mới và 16 ca CTE trước PG. Nếu nhận review mới, kiểm đúng tên và SHA, giao luồng sở hữu và chốt cách kiểm lại trước khi ghép.

## Đồng bộ review G9.4

[Phạm vi](g9.4.md#giới-hạn-kế-hoạch-và-review) · [Quy trình](branch-review.md). Nền `g93/integration@1ebeec6`. Gốc cả năm nhánh code là `plan/g9.4@d29c78c`. Đã push đồng thời năm nhánh tại các SHA bên dưới và kiểm từ remote. Cả năm báo cáo code đều khớp đầu nguồn, không nêu lỗi chặn. Đọc theo SHA và tên nhánh. Thời điểm trong dấu báo cáo không quyết định hiệu lực.

| Chủ trì | Nguồn trên GitHub | Báo cáo chỉ đọc | Nội dung đối chiếu |
|---|---|---|---|
| D cùng A/B/C | [`plan/g9.4@d29c78c`](https://github.com/OrgGem/posql/tree/plan/g9.4) | [`review/plan/g9.4@1bdf141`](https://github.com/OrgGem/posql/blob/1bdf1419b5de19705ce69cf7e5d938a5a8533c3d/REVIEW.md) | Thiết kế và lịch đo |
| A | [`g94/a-tds@e63791c`](https://github.com/OrgGem/posql/tree/g94/a-tds) | [`review/g94/a-tds@0a63444`](https://github.com/OrgGem/posql/blob/0a634440de3d473c66fa985481eec05ef66d5a63/REVIEW.md) | [TDS, phiên và lưu ý build](streams/a-tds.md#bàn-giao-g94) |
| B | [`g94/b-compiler@17df874`](https://github.com/OrgGem/posql/tree/g94/b-compiler) | [`review/g94/b-compiler@5d7af14`](https://github.com/OrgGem/posql/blob/5d7af14e8327b09d8b32ae70e016afecd44de626/REVIEW.md) | [Compiler và lưu ý build](streams/b-compiler.md#bàn-giao-g94) |
| C | [`g94/c-postgres@2186f6c`](https://github.com/OrgGem/posql/tree/g94/c-postgres) | [`review/g94/c-postgres@c742508`](https://github.com/OrgGem/posql/blob/c742508ecdae88dad850481ea52a5667b07f6c0f/REVIEW.md) | [Kiểm kiểu, cache và nguồn](streams/c-postgres.md#bàn-giao-g94) |
| D | [`g94/d-integration@4183949`](https://github.com/OrgGem/posql/tree/g94/d-integration) | [`review/g94/d-integration@ba244e6`](https://github.com/OrgGem/posql/blob/ba244e629dd3e9cce030185080c050f3fac4e8f0/REVIEW.md) | [Core và BENCH-94](streams/d-integration.md#bàn-giao-g94) |
| D | [`g94/integration@d35a2e1`](https://github.com/OrgGem/posql/tree/g94/integration) | [`review/g94/integration@4ceb1ca`](https://github.com/OrgGem/posql/blob/4ceb1cab835c9266e77604a4d1f58b29cd249b1f/REVIEW.md) | Hồi quy Rust và hồ sơ. Không có lượt đối chứng tải độc lập của reviewer |

## Bàn giao G9.4

**Phản hồi sau push.** A và B ghi nhận lưu ý của reviewer về build từng luồng. Từ `git archive` của đúng từng đầu nhánh, cả năm cây qua `cargo check --offline --locked --workspace --all-targets --all-features`. Chạy test riêng ở A được 52 TDS và 53 server, B được 13 catalog và 86 compiler, C được 34 postgres với mọi tính năng, D được 5 core và 7 bench. Lượt này bỏ qua lần lượt 3, 1, 7, 0 test cần điều kiện riêng. Không tái hiện lỗi build khi giữ các phụ thuộc đã ghép. G9.5 yêu cầu ghi riêng commit phụ thuộc và kiểm đầu nhánh trước mỗi lần ghép.

**Giới hạn review.** `cargo test --offline --locked --workspace` trên `d35a2e1` đạt 250 test ở cấu hình mặc định, 8 test có điều kiện riêng bị bỏ qua trong lượt này. C và D giữ các kiểm tra độc lập về kiểu, nguồn, khóa cache và cách lưu mốc. Reviewer không chạy lại lab đầy đủ. Đã dùng `docs/g9.4/verify.py` trên bản trích `d35a2e1` để kiểm hồ sơ gồm 324 ca, 53 bước, hai image và 14 lịch BENCH-94. Đây là xác minh bằng chứng có sẵn. Giữ nguyên trạng thái BENCH-94 và các lần thử ban đầu.

**Chức năng.** [Hồ sơ đã khóa](evidence/g9/4183949/g9.4/manifest.json) · [Kết quả và lần thử](g9.4/results.md) · [Cách chạy](g9.4/runbook.md). Đã kiểm S0–S4 theo từng nhóm rồi kiểm lại toàn bộ với S6. S5 xác nhận đọc chậm, quay lui, reload, hủy và tiếp tục đo. [CHG-011](coordination.md#chg-011) áp dụng cho format 4. Trở về G9.3 cần cùng lúc đổi binary và catalog về format 3.

**Xử lý góp ý kế hoạch.** C kiểm riêng đổi từng thành phần của khóa cache và từ chối hình dạng cũ trên format 4. D lưu mốc, thời gian thực và các nhóm A/A chưa đủ ổn định theo [BENCH-94](g9.4/results.md#bench-94). Không dùng tốc độ để thay thế kết luận chức năng. Khi có review mới, đối chiếu đúng SHA trên nhánh nguồn và kiểm lại phần bị ảnh hưởng. Không ghi vào `review/**`.

## Đồng bộ review G9.3

[Giới hạn](g9.3.md#giới-hạn-kế-hoạch-và-review) · [Quy trình](branch-review.md). Đã xác nhận một lần push đồng thời cả năm nhánh `g93/*` lúc **2026-12-26T12:36:21Z**. Nhánh kế hoạch đã có từ trước. Đã đối chiếu lại sáu cặp lúc **2026-12-26T13:39:57Z**. Bản ghép bao gồm [mã chạy lab `b439cd3`](g9.3/results.md), bàn giao và bằng chứng. Cả sáu báo cáo khớp SHA nguồn. Không có điểm chặn mới.

| Chủ trì | Nguồn GitHub | SHA đã xác nhận | Review chỉ đọc | Báo cáo |
|---|---|---|---|---|
| D cùng A/B/C | [`plan/g9.3`](https://github.com/OrgGem/posql/tree/plan/g9.3) | [`ef93624`](https://github.com/OrgGem/posql/commit/ef93624169b96b6d6eb88852cd3f826038a6595f) | `review/plan/g9.3` | [`88f1eed`](https://github.com/OrgGem/posql/blob/88f1eeda6d776ceec91f1551ec5fc60c9c0c284c/REVIEW.md) khớp SHA |
| A | [`g93/a-tds`](https://github.com/OrgGem/posql/tree/g93/a-tds) | [`4875771`](https://github.com/OrgGem/posql/commit/487577179ea991a67cd5ca9d664e7f501625cad6) | `review/g93/a-tds` | [`7b0663e`](https://github.com/OrgGem/posql/blob/7b0663e3272db027aac90aa6265a4a66cfdb7d29/REVIEW.md) khớp SHA |
| B | [`g93/b-compiler`](https://github.com/OrgGem/posql/tree/g93/b-compiler) | [`9079542`](https://github.com/OrgGem/posql/commit/9079542600d01c42c313c6644c80ddf61cb2886c) | `review/g93/b-compiler` | [`c0b2358`](https://github.com/OrgGem/posql/blob/c0b2358502dcb4de288c6537c47db8e39bf7dfc7/REVIEW.md) khớp SHA |
| C | [`g93/c-postgres`](https://github.com/OrgGem/posql/tree/g93/c-postgres) | [`bb9747b`](https://github.com/OrgGem/posql/commit/bb9747b59a96ce0db83cd501c1012f19d69d473d) | `review/g93/c-postgres` | [`d64e264`](https://github.com/OrgGem/posql/blob/d64e26427cc210eb42facf424260b8a21caec9d8/REVIEW.md) khớp SHA |
| D | [`g93/d-integration`](https://github.com/OrgGem/posql/tree/g93/d-integration) | [`6b21f3a`](https://github.com/OrgGem/posql/commit/6b21f3a5ecb43bf96a332c2b4e427dfedcf4269e) | `review/g93/d-integration` | [`4d3d1aa`](https://github.com/OrgGem/posql/blob/4d3d1aa89c0b7676e43a0978633d02ecfcf45b97/REVIEW.md) khớp SHA |
| D | [`g93/integration`](https://github.com/OrgGem/posql/tree/g93/integration) | [`1ebeec6`](https://github.com/OrgGem/posql/commit/1ebeec6912fb1601194eb8da31416d68d2a21f8b) | `review/g93/integration` | [`e8fa48b`](https://github.com/OrgGem/posql/blob/e8fa48ba2e16e44fe26a9f67d14edaa614572733/REVIEW.md) khớp SHA |

Báo cáo `88f1eed` chỉ đánh giá kế hoạch `ef93624`. Không có điểm chặn. Xử lý ba lưu ý trong tài liệu kế hoạch kế tiếp, giữ nguyên năm SHA đã push.

| Ghi nhận | Luồng và quyết định |
|---|---|
| Khối lượng và độ chính xác decimal, datetime2 | D giữ nghiệm thu từng bước và [phạm vi codec G9.3](g9.3/results.md). Tách SUM khỏi AVG tại S2 và S3, kiểm decimal 38 chữ số ở Rust, PG và byte TDS. Không suy rộng miền giá trị của client |
| Hằng âm ngoài int | B đối chiếu [test Rust](../crates/posql-compiler/src/catalog/typed_tests.rs). [ADR 0009](decisions/0009-g93.md) xác nhận `-2147483649` bị từ chối cả khi so với Sku. Dùng bind bigint |
| Điều kiện CASE có thể NULL | B và A giữ kiểu của hai nhánh. R12 trả State bắt buộc, điều kiện UNKNOWN chọn ELSE. Đã bổ sung ví dụ vào ADR 0009 |

**Đối chiếu năm review code.** Giữ nguyên các SHA G9.3. Ghi các ca cần bảo toàn trong bàn giao G9.4.

- A/B giữ vector GUID độc lập, tách digest nvarchar cũ và kiểm lại Dapper `Updated<@before`. Các sửa lỗi đã nằm trong G9.3. Khi ghép chéo ghi rõ SHA từng phụ thuộc và phạm vi đã kiểm riêng.
- C/D kiểm lại CHECK trên PG 17.12 và xác minh trước khi đổi phiên bản. [Hồ sơ PG-93](evidence/g9/b439cd3/g9.3/pg93.json) có 10 ca làm sai rồi khôi phục. Giữ kiểm bind chọn ít và nhiều hàng, nhánh CASE bỏ qua phép tràn của Tedious và ca thời gian UTC+7. Không suy rộng kết quả của một driver sang cả ba.
- Reviewer bản ghép chưa tái chạy lab với PG, Docker, .NET và Node. D vẫn phải kiểm đủ client, hai image và hồ sơ từ checkout sạch. Đối chiếu dung lượng Docker trước lượt dài.

Kiểm lại các cặp G9.3 cùng G9.4 khi tiếp tục, mỗi 15 phút trong phiên, trước và sau push, trước ghép và bàn giao. Ghi SHA báo cáo và SHA được đánh giá riêng. Không ghi lên `review/**`.

## Bàn giao G9.3

[CHG-010](coordination.md#chg-010) · [S0–S6](g9.3.md#trình-tự-ghép) · [Kết quả](g9.3/results.md) · [Manifest](evidence/g9/b439cd3/g9.3/manifest.json). Bốn luồng cùng xuất phát từ `ef93624`. Core `2d7ba6d`, fixture `3d98282` và catalog `99e98eb`. SHA gateway và runner `b439cd317a5bc35feec65fae0b802e215885a976`. Các bộ quan sát bổ sung lưu riêng mã băm trong manifest.

| Luồng | Đã kiểm khi ghép | Việc cần giữ khi mở rộng |
|---|---|---|
| [A93.1–4](streams/a-tds.md#bàn-giao-g93) | [192 tham số](evidence/g9/b439cd3/g9.3/types.json), 13 NULL có kiểu, metadata rỗng, NOCOUNT và lỗi muộn | Tách độ rộng token đầu vào của từng driver khỏi độ rộng đầu ra. Không suy scale 7 từ datetime2(3) |
| [B93.1–4](streams/b-compiler.md#bàn-giao-g93) | [42 tổ hợp](evidence/g9/b439cd3/g9.3/matrix.json), R09 dạng `<@`, tên vật lý có chấm và khoảng trắng, biểu thức theo ba giá trị logic | Giữ chữ ký slot, nguồn, NULL và chính sách chuỗi khi mở rộng nhiều bảng. Đối chiếu lịch sử tên trong Git khi khởi động lại |
| [C93.1–4](streams/c-postgres.md#bàn-giao-g93) | [PG-93 và CACHE-93](evidence/g9/b439cd3/g9.3/pg93.json), 10 ca làm sai rồi phục hồi, CASE không tính trước nhánh bỏ qua | Mẫu CHECK gắn với PG 17.12. Kiểm phiên bản đích và kế hoạch chung nếu độ chọn lọc thay đổi theo bind |
| [D93.1–4](streams/d-integration.md#bàn-giao-g93) | [Hồi quy](evidence/g9/b439cd3/regression/manifest.json), [hai image](evidence/g9/b439cd3/g9.3/images.json), reload và quay lui. Kiểm hồ sơ bằng `python3 docs/g9.3/verify.py` | Giữ 180 ca làm nền. Tách số ca lab khỏi độ phủ ứng dụng. Tiếp nhận review theo đúng SHA, giữ PERF-08 hoãn và staging 0/11 |

## Đồng bộ review G9.2

[Quy tắc và cách kiểm GitHub](branch-review.md) · [Giới hạn review](g9.2.md#giới-hạn-kế-hoạch-và-review). Ngày 26-12-2026 đã push đồng thời bốn nhánh phát triển cùng bản ghép và kiểm SHA trên GitHub lúc 10:52:43 UTC. Nền kế hoạch `6c91e36`, giao diện chung `4997017`. Đầu nhánh tích hợp chứa gateway `addb279`, bổ sung quan sát `ef311aa`, runner image `89870a5` và [hồ sơ kiểm](g9.2/results.md). Chưa ghép vào `main`.

| Nguồn GitHub | Nhánh đọc báo cáo | SHA nguồn | Trạng thái |
|---|---|---|---|
| [`plan/g9.2`](https://github.com/OrgGem/posql/tree/plan/g9.2) | `review/plan/g9.2` | [`6c91e36`](https://github.com/OrgGem/posql/commit/6c91e369ce1d76b615f045b80fa88892c5298aff) | [`45236ca`](https://github.com/OrgGem/posql/blob/45236caeee85348da79ded3f609320c1013b134c/REVIEW.md) khớp `6c91e36`, không có điểm chặn |
| [`g92/a-tds`](https://github.com/OrgGem/posql/tree/g92/a-tds) | `review/g92/a-tds` | [`7e3a882`](https://github.com/OrgGem/posql/commit/7e3a8826672a0bc9980db12b4e285ffcaa955faf) | [`8394ead`](https://github.com/OrgGem/posql/blob/8394ead70c5bede258bafc56b8a4986921d3a937/REVIEW.md) khớp, giữ opt-in và ưu tiên hạn rút phiên |
| [`g92/b-compiler`](https://github.com/OrgGem/posql/tree/g92/b-compiler) | `review/g92/b-compiler` | [`aaaf091`](https://github.com/OrgGem/posql/commit/aaaf091453fd638015c5c828cab42681ad6f52ec) | [`aef9001`](https://github.com/OrgGem/posql/blob/aef9001bd0c93de75e6ce5decf006893d28e47d7/REVIEW.md) khớp, ghi giới hạn lịch sử tên và digest trong hướng dẫn |
| [`g92/c-postgres`](https://github.com/OrgGem/posql/tree/g92/c-postgres) | `review/g92/c-postgres` | [`2e535fb`](https://github.com/OrgGem/posql/commit/2e535fb3cd97602ee48ad848b74b210fb78195f7) | [`353a2b4`](https://github.com/OrgGem/posql/blob/353a2b446f3f610d69e3f0bb5447f5d82c3c2763/REVIEW.md) khớp, đã bỏ kiểm encoding lặp mỗi bảng ở `553ce04`, kiểm LATIN1 |
| [`g92/d-integration`](https://github.com/OrgGem/posql/tree/g92/d-integration) | `review/g92/d-integration` | [`35758ae`](https://github.com/OrgGem/posql/commit/35758ae7bf0f824fea3aec2d633b25e1bc288cbc) | [`b5c579f`](https://github.com/OrgGem/posql/blob/b5c579faf8cdace7966f87ac1fb09ae0c76f5f57/REVIEW.md) khớp, giữ sửa kiểm readiness `35758ae`, kiểm hai image |
| [`g92/integration`](https://github.com/OrgGem/posql/tree/g92/integration) | `review/g92/integration` | [`e20e141`](https://github.com/OrgGem/posql/commit/e20e141e522e614944cc1b1bc2b7eddb0a43efdd) | [`03e2dae`](https://github.com/OrgGem/posql/blob/03e2dae0e6b858caa7795c72b33a090141f82bea/REVIEW.md) khớp, chạy lại PG, Docker, reload và hồi quy tại lab |

**Đã đối chiếu cả sáu báo cáo G9.2.** [Hướng dẫn G9.3](g9.3/runbook.md#trước-khi-bật-format-3) bổ sung điều kiện vận hành từ các luồng. Không có góp ý chặn trong phạm vi đã review. Khi có review mới, cần đối chiếu lại cả nhánh và SHA. Không chuyển kết luận của bản kế hoạch sang mã thực thi.

| Mục | Xử lý và giới hạn |
|---|---|
| G92-REV-1 · Collation | B và D kiểm mười biến thể R04 trên từng client. [Hướng dẫn](g9.2/runbook.md) và [README](../README.md) nêu rõ chính sách phân biệt hoa thường và dấu, chỉ mở so bằng khi đã duyệt. Chưa đối chiếu collation đích |
| G92-REV-2 · Thời gian cho reload | A/C/D giữ RELOAD-92 riêng. Đã kiểm [đổi catalog](evidence/g9/addb279/g9.2/reload.json) và [phiên còn đọc](evidence/g9/addb279/g9.2/overlap.json) trên cùng binary. Không bỏ ca để tính đạt |
| G92-REV-3 · Tràn COUNT | PG cô lập trả 22003. Mô phỏng lỗi phản hồi kiểm 50002 và kết thúc thất bại trên SQLBatch lẫn RPC. Đối chứng mã lỗi thật thuộc [G10 và G15](roadmap.md#g10--tính-đúng-của-giao-dịch) |
| G92-REV-4 · Nhịp kiểm GitHub | Góp ý không chặn trên `45236ca`. D cập nhật [quy trình](branch-review.md#kiểm-tra-từ-github) tại `plan/g9.3`, bỏ vòng lặp chạy vô thời hạn. Kiểm theo sự kiện và mỗi 15 phút trong phiên hoạt động. Giữ quyền ghi báo cáo cho hệ thống tự động |

## Bàn giao G9.2

[Hợp đồng v0.9](contracts.md#v09--chg-009) · [ADR 0008](decisions/0008-g92.md) · [Mười nhóm kiểm](g9.2/results.md#mười-nhóm-ngoài-ma-trận) · [Hồ sơ](evidence/g9/addb279/g9.2/manifest.json)

| Chủ trì | Đã kiểm | Bàn giao tiếp |
|---|---|---|
| [A92.1–4](streams/a-tds.md#bàn-giao-g92) | TDS int và NVARCHAR có kiểu, BIT bắt buộc và nullable, lỗi COUNT, nạp lại và đóng phiên trong lúc truyền | Giữ test sự kiện sau DONE. Khi mở kiểu mới phải kiểm metadata cả tập rỗng, NULL, độ dài và hành vi hai driver |
| [B92.1–4](streams/b-compiler.md#bàn-giao-g92) | Format 2, bind theo vị trí, nguồn cột, lọc tên, COUNT, INNER và LEFT JOIN có FK, lịch sử đổi tên | Chốt ngữ nghĩa từng kiểu và phép ép trước khi mở thêm AST. Tiếp tục từ chối mọi phép ngoài danh sách |
| [C92.1–4](streams/c-postgres.md#bàn-giao-g92) | Kiểm hai OID, FK, collation, quyền, khóa, cache và giới hạn trong PG 17.12 | Gắn kiểu và giới hạn với bind và kiểm nguồn. Phân biệt tràn số với lỗi PG khác khi chốt ánh xạ lỗi |
| [D92.1–4](streams/d-integration.md#bàn-giao-g92) | 84 biến thể, 5 câu LINQ lịch sử, ca từ chối, quay lui, kiểm liên luồng và [hồi quy](g9.2/results.md#hồi-quy-và-image) | Giữ ma trận G9.2 làm mốc. Khi mở G9.3, thêm ca dương, âm, biên kiểu, NULL và dữ liệu ORM tự sinh. Không suy ra độ phủ ứng dụng từ lab |

Các bảng sau là lịch sử của từng mốc. G9.2 không mở quyền ghi, không chạy PERF-08 và không chuyển trạng thái staging.

## Bàn giao G9

**Bản ghép `4271fb7` · [CHG-008](coordination.md#chg-008) · [Hướng dẫn lab](g9/runbook.md).** Ba nghiệp vụ trên ba đường client đã đạt ở hồ sơ mới. R04–R06 chưa được nghiệm thu. [Bộ thử G9.0](g9/baseline.md) dùng mẫu số khác.

| Luồng | Đã giao G9.1 | Trước khi mở G9.2 |
|---|---|---|
| [A · TDS](streams/a-tds.md#bàn-giao-g9) | Nhận đúng khởi tạo Tedious, cả RPC theo tên lẫn vị trí. Kiểm metadata khi rỗng và NULL | Kiểu NVARCHAR có độ dài, khai báo và giá trị NULL trên dây. Chốt hợp đồng với B/C |
| [B · Compiler](streams/b-compiler.md#bàn-giao-g9) | Catalog theo vai trò, alias, tham chiếu, bind int, TOP và OFFSET/FETCH có thứ tự | Luật so sánh chuỗi, phạm vi hai bảng, NULL từ LEFT JOIN và COUNT đúng kiểu |
| [C · PostgreSQL](streams/c-postgres.md#bàn-giao-g9) | Xác minh quyền và cấu trúc ở khởi động, readiness và từng lần đọc. Chuẩn bị lại sau đổi OID | Khóa nhiều nguồn theo một thứ tự, xác minh collation, giữ snapshot và kiểm chuyển phiên bản |
| [D · Ứng dụng](streams/d-integration.md#bàn-giao-g9) | Khóa [10 biến thể](../tests/clients/orm/cases.json), kiểm kết quả, kiểu và lỗi, đối chiếu hồi quy hai hồ sơ cũ | Giữ 9 tổ hợp đã đạt. Khóa thêm 9 tổ hợp ứng với R04–R06 trước khi phát triển. Tách độ phủ và tải |

**Điểm chưa chốt.** Không suy ra tương thích SQL Server toàn diện từ lab. Chưa xác nhận collation của ứng dụng, [Q-01/Q-03/Q-04](g4/inputs.md) hoặc kết quả thực trên SQL Server. [11 ca staging](g4/acceptance.md) vẫn mở.

## Bàn giao G8.1

**Nền `eaa4db2` · Kế hoạch `d601ffd` · Bản GitHub [`6655f71`](https://github.com/OrgGem/posql/tree/review/g8.1-performance) · Bản sửa cục bộ `44854f0`.** Đã tính lại hồ sơ G8, lưu hai lượt sàng lọc riêng và chốt [hồi quy chức năng](g8.1/results.md). Chưa có kết quả chấm 207 đường của G8.1.

| Chủ trì | Đã giao | Phần còn mở |
|---|---|---|
| [A81.1–4](streams/a-tds.md#bàn-giao-g81) | `51dbecb`, hàng đợi log, nhận phiên, IP, TLS, sau đó tách đếm cooldown và I/O | So tải trên bản chốt khi tiếp tục |
| [B81.1–4](streams/b-compiler.md#bàn-giao-g81) | `6dbe903`, hai nhánh Customers, bảng SQL, bind, mã băm | REG-08 và PERF-08 trên cùng SHA |
| [C81.1–4](streams/c-postgres.md#bàn-giao-g81) | `929e09c`, dữ liệu, giới hạn, rollback, SQL trực tiếp và kế hoạch M | LOAD-08 và PERF-08 trên cùng SHA |
| [D81.1–4](streams/d-integration.md#bàn-giao-g81) | Điều phối 53 bước, hai image, xác minh khối chức năng và quay về G7 | PROOF-81 cần đầy đủ 207 đường và xét lại tất cả 19 mã |

[Quy tắc cập nhật và bàn giao](coordination.md#điều-phối-g81) · [19 tiêu chí](g8.1/acceptance.md) · [11 ca staging chờ riêng](g4/acceptance.md).

## Bàn giao G8

**Bốn luồng đã đối chiếu cùng mã `b5d0933`.** [Mười ba mã](g8/results.md) dùng tiêu chí `f8a4a66` và [lịch 207 đường](g8/benchmark.md). G7 `f31d5a7` là đối chứng và đích quay lui.

| Luồng | Đã kiểm | Việc tiếp theo |
|---|---|---|
| [A8.1–A8.4](streams/a-tds.md#bàn-giao-g8) | ADM, PEER, LIFE, CAN. Hết chỗ phiên trả 50002, hai hồ sơ đều dọn hết | Giữ hạn mức và cách đếm phiên. Tách thời gian chờ ghi TLS khi D tái hiện các lượt chậm |
| [B8.1–B8.4](streams/b-compiler.md#bàn-giao-g8) | ORD, DATA. Đúng hai khóa, giữ SortKey và 46 ca từ chối G6/G7 | Đóng băng SQL và bind để C đo phần PG. Mọi thay đổi phải kiểm lại nullability và thứ tự |
| [C8.1–C8.4](streams/c-postgres.md#bàn-giao-g8) | DATA, PLAN, CAN. Cả bốn cây M hết Sort, kiểm 2.512 hàng | Đo lại riêng truy vấn nhỏ, phân biệt thời gian PG, kế hoạch, đọc bộ đệm và chờ khóa |
| [D8.1–D8.4](streams/d-integration.md#bàn-giao-g8) | COMPAT, OPS, REG, LOAD, BACK đạt. PERF còn mở | Giữ dữ liệu gốc, tái hiện từng cặp ngoài kỳ chấm. Khóa lại SHA khi sửa và chấm trọn lịch |

**Chờ riêng cho staging.** Vẫn thiếu [Q-01, Q-03 và Q-04](g4/inputs.md). D và vận hành cần đối chiếu thêm số client sau NAT, thời gian bắt tay và ngân sách tài nguyên trước khi đề xuất bất kỳ giới hạn nào cho môi trường thật. Giữ [0/11](g4/acceptance.md).

## Bàn giao G7

**G7 là mốc lab mới. Giữ G6 `22b6e86` để quay lui.** Đã chạy đủ 93 đường. [Hồ sơ theo SHA](evidence/g7/f31d5a7/lab-20261224/manifest.json) ghi từng nhóm và số lượt hiệu chuẩn. [Vòng tối ưu đầu](g7/results-a839330.md) còn một cặp vi phạm.

| Chủ trì | Đã giao trên `f31d5a7` | Điểm cần giữ khi thay đổi |
|---|---|---|
| [A7.1–A7.4](streams/a-tds.md) | DONE, BITN và nhóm tối đa tám hàng, giữ gửi ngay hàng đầu | Kiểm byte cả hai trạng thái NOCOUNT, giữ phiên độc lập, đóng khi gói dở |
| [B7.1–B7.4](streams/b-compiler.md) | Phân loại S, sinh SQL vào một bộ đệm, 32 vị trí bind và 24 ca từ chối | Giữ TOP trước WHERE và mốc OrderId. Mẫu mới phải kèm kiểm thử âm tính |
| [C7.1–C7.4](streams/c-postgres.md) | Gộp BEGIN và LOCK, giữ kiểm hai OID, quyền và rollback trước khi dùng lại phiên | Không lưu kết luận về quyền. Đổi OID hoặc nguồn phải kiểm lại cache |
| [D7.1–D7.4](streams/d-integration.md) | Chẩn đoán riêng, [93 đường đo và diễn tập G6](g7/results.md) | G7 là mốc lab mới. Giữ G6 `22b6e86` để quay lui. |

[Đối chiếu review](g7/review.md) ghi kế hoạch trên một triệu đơn, quyết định giữ cache và phần quản lý kết nối cần đánh giá trước staging. Bản thử ORDER BY không thay đổi mốc lab.

**Còn mở.** Q-01, Q-03 và Q-04 cần dữ liệu ứng dụng đã ẩn thông tin, quyền và schema thực, cùng ngân sách vận hành có xác nhận. [Ma trận staging](g4/acceptance.md) giữ nguyên 0/11. Bài đối chiếu MSSQL Rust local nằm ngoài repo và CI.

## Bàn giao G6

**Quyết định ngày 23-12-2026 UTC.** Giữ `22b6e86` trong lab theo [hồ sơ G6](evidence/g6/22b6e86/lab-20261223/decision.md). 64 test Rust thường, 4 ca chạy riêng, 21 test Python, 27/27 đường REG-06 và 24/24 đường LOAD-06 đều đạt. Ở 10 phiên, p95 duyệt 2.501 hàng theo trang 1.000 là 35,262–36,112 ms. Giữ quyền dừng và quay lui G5 khi cần.

| Luồng | Đã giao trên `22b6e86` | Người nhận và việc tiếp theo |
|---|---|---|
| [A6.1–A6.3 · TDS](streams/a-tds.md) | Khớp byte SQLBatch và RPC, xử lý trang dở và hủy khi có khóa PG | D giữ kiểm tra EOM, ACK, mốc cuối đã xác nhận. C đối chiếu trạng thái PG khi thay truy vấn hoặc cách ghi |
| [B6.1–B6.3 · Compiler](streams/b-compiler.md) | TOP int tham số 0–1.000, LIMIT có kiểu, từ chối trước executor | A giữ phân biệt 50001 và 50002. C xác minh SQL và kiểu bind. B chờ Q-03 trước khi đổi mapping |
| [C6.1–C6.3 · PostgreSQL](streams/c-postgres.md) | Kiểm tra quyền dù trang rỗng, statement theo phiên, dữ liệu mới giữa hai trang, 6 EXPLAIN | D đo chi phí từng trang và cả lượt. B/C cần xem lại kế hoạch thực thi khi thay khóa hoặc thứ tự |
| [D6.1–D6.3 · Tích hợp](streams/d-integration.md) | Client kiểm chứng hai chiều, mốc sau đóng reader, bộ đo, CI thủ công và diễn tập quay lui | A/B/C đối chiếu [kết quả từng mã](g6/results.md). D giữ liên hệ chủ ứng dụng và vận hành cho Q-01, Q-03 và Q-04 |

Xem [mẫu dữ liệu và truy vấn](g6/workload.md), [quy trình chạy lại](g6/benchmark.md) và [tiêu chí](g6/acceptance.md). Không dùng kết quả trên máy lab để đóng [11 ca staging](g4/acceptance.md).

## Bàn giao G5

| Luồng | Đã giao | Người nhận và kiểm tra tiếp |
|---|---|---|
| [A5.1–A5.3](streams/a-tds.md) | Gói TDS, đo thời gian ghi, mã hóa UTF-16 một lần, xử lý đồng thời ghi chậm và hủy | C và D giữ test CAN-04 ở cả hai tình huống. Khi đổi kích thước gói, đối chiếu lại byte SQLBatch và RPC, hàng đầu và thời hạn dọn |
| [B5.1–B5.3](streams/b-compiler.md) | Fixture 0–1.001 hàng, SQL, metadata, thứ tự bind, đo riêng compiler và từ chối ngoài phạm vi | A, C và D dùng cùng fixture. Trước khi mở thêm kiểu, chốt mapping theo Q-03 và bổ sung test tập rỗng, bind lặp, NULL |
| [C5.1–C5.3](streams/c-postgres.md) | EXPLAIN, so năm cách thực thi, câu lệnh theo phiên, kiểm lại quyền và OID sau đổi bảng | A và D theo dõi chờ kênh, hủy và ngân sách kết nối. Nếu thêm ánh xạ, đối chiếu khóa statement và giới hạn theo phiên |
| [D5.1–D5.3](streams/d-integration.md) | Bộ chạy ba đường, đối chứng, kiểm tra ngưỡng, TLS hai chặng, image, diễn tập quay lui và hồ sơ kết quả | A/B/C đọc [bằng chứng](g5/results.md). D tiếp nhận Q-01, phối hợp B/C về Q-03 và vận hành về Q-04 trước khi xét staging |

Đọc [CHG-003](contracts.md) khi thay bộ ghi. Giữ nguyên tiêu chí của lần chạy. Nếu đổi binary hoặc bộ đo, làm lại đối chứng và loạt bị ảnh hưởng, lưu thư mục mới.

## Bàn giao G4

| Luồng | Đã thực hiện trên Customers | Điểm tiếp nhận khi mở staging |
|---|---|---|
| [A4 · TDS và phiên](streams/a-tds.md) | Giới hạn LOGIN7, xử lý hủy và mất kết nối khi ghi TLS chờ, dừng nhận phiên bằng SIGTERM | A4.1 nhận driver Q-01 từ D. A4.3 cùng C đo hủy trong lúc có tải và đường ghi bị chặn với PG thật |
| [B4 · Compiler](streams/b-compiler.md) | AND, lọc theo khoảng với hai bind, SortKey IS NULL và IS NOT NULL, từ chối ngoài phạm vi | B4.1 lấy kỳ vọng độc lập từ D. B4.2 chốt kiểu với C, B4.3 so từng bước với tác vụ thật |
| [C4 · PostgreSQL](streams/c-postgres.md) | Xác minh TLS cho đọc, probe và hủy. Giới hạn bảng gốc, kiểm tra quyền, khóa và kiểu. Chạy hai instance | C4.1 chốt Q-03 và Q-04. C4.3 đo chi phí catalog, độ mới dữ liệu và ngân sách với tải đích |
| [D4 · Tích hợp và vận hành](streams/d-integration.md) | Client replay, workflow CI, image không đặc quyền, Prometheus và kịch bản quay lui | D4.1 nhận Q-01. D4.2 đối chiếu CI và chính sách image. D4.3 đo LOAD-04 và diễn tập BACK-04 với vận hành |

[12 đầu việc](g4.md) có cùng mã trong bốn tệp bàn giao. Mỗi luồng lấy `2da85b7` làm bản mã đối chiếu và `f9c76b8` làm mốc bộ thử. Đọc [CHG-002](coordination.md) trước khi sửa giao diện. D giữ trách nhiệm chạy lại bộ tích hợp và lưu kết quả theo revision. Các ca staging còn lại không yêu cầu mở mạng hay cấp thông tin đăng nhập cho lab.

## Lịch sử bàn giao G3

| Luồng và tệp bàn giao | Đã giao | Việc nhận tiếp theo và đầu mối |
|---|---|---|
| [A3 · TDS và phiên](streams/a-tds.md) | ROW theo từng gói, DONE_ATTN, lỗi giữa luồng và đóng đúng phiên | A nhận cấu hình client từ D. Xác nhận reset và hủy khi thao tác ghi TLS bị chặn trước khi mở rộng |
| [B3 · Biên dịch](streams/b-compiler.md) | Plan gắn phiên bản, giới hạn cột dùng chung và 35 truy vấn phủ định | B nhận mẫu SQL từ D. Phân loại theo tác vụ, duyệt kiểu và mapping với C |
| [C3 · PostgreSQL](streams/c-postgres.md) | Kênh 8 hàng, token hủy, kiểm tra schema có khóa, đối chứng trực tiếp | C đối chiếu schema thật với B, kiểm tra TLS hai đường đọc và hủy, đo chi phí catalog với D |
| [D3 · Tích hợp](streams/d-integration.md) | Hồi quy, JSON tải, diễn tập hai cấu hình và [cách chạy lại](../README.md) | D làm việc với chủ ứng dụng và vận hành để có dữ liệu thật đã ẩn thông tin, ngưỡng tải và người quyết định quay lui |

## Quyết định còn phụ thuộc bên ngoài lab

| ID | Phụ trách và đầu vào | Điều kiện đóng | Phạm vi khi chưa đóng |
|---|---|---|---|
| Q-01 · Mở | D và chủ ứng dụng | Xác nhận driver, kiểu đăng nhập, cấu hình, mẫu tác vụ bắt buộc và kết quả mong đợi đã ẩn dữ liệu | Customers và SqlClient đã ghim |
| Q-02 · Đã đóng 21-12-2026 | A và D | Codec TDS Rust, mssql-mock-tds chỉ tham khảo, CA và PKCS#12 dùng một lần | [ADR 0001](decisions/0001-gateway.md) |
| Q-03 · Mở | B và C | Chốt schema, collation, kiểu, quyền và phiên bản mapping cho từng tác vụ đích | Từ chối ngoài ánh xạ cố định |
| Q-04 · Mở | C, D và vận hành | Chốt ngân sách PG, ngưỡng thực tế, thời gian đo dài, người vận hành và người có quyền dừng | Áp dụng ngưỡng kỹ thuật trong lab. Chưa cho thí điểm bên ngoài |

## Điều kiện ra khỏi lab

D chỉ đề nghị thí điểm sau khi Q-01, Q-03 và Q-04 đóng, toàn bộ tác vụ bắt buộc qua kiểm tra dữ liệu và metadata, TLS đến PG được xác minh, tải đạt mục tiêu đã duyệt và quay lui được diễn tập trong staging. BACK-05 dùng hai binary khác nhau và hai role trên dữ liệu tạm. Hệ thống đích chưa có xác nhận phục hồi. Xem [kế hoạch](plan.md) để đối chiếu tiêu chí từng luồng.

Mỗi luồng ghi thay đổi và kết quả vào mục bàn giao của mình. D cập nhật bảng này và lưu log sau mỗi lần ghép theo [quy ước phối hợp](coordination.md). Khi đóng một Q, ghi ngày và quyết định để người nhận có thể tra cứu.
