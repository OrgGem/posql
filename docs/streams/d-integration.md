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
| D6 | Đã nghiệm thu trong lab | G5 trên main, mẫu A/B/C | [Kế hoạch G6](../g6.md) · Client, bộ chấm điểm và khôi phục G5 | PAGE-06, REG-06, LOAD-06, OPS-06, BACK-06 |
| D7 | Đạt 12/12 tiêu chí lab trên `f31d5a7` | Đối chứng G6, CHG-005 và bàn giao A/B/C | [G7](../g7.md) · Ghép, đo tải và quay lui | COMPAT-07, OPS-07, REG-07, LOAD-07, BACK-07 |
| D8 | Đã chấm 207 đường, còn PERF-08 | CHG-006, G7 và bàn giao A/B/C | [G8](../g8.md) · Kiểm bản ghép, chấm 207 đường, quay về G7 | COMPAT-08, OPS-08, REG-08, LOAD-08, PERF-08, BACK-08 |
| D81 | Đã kiểm chức năng trên `44854f0` | CHG-007, hồ sơ G8 và bàn giao A/B/C | [G8.1](../g8.1.md) · Tái hiện ba cặp, kiểm hồ sơ, điều phối 207 đường và chốt quyết định | PROOF-81, COMPAT-08, OPS-08, REG-08, LOAD-08, PERF-08, BACK-08 |
| D91 | Đã kiểm ứng dụng qua ba đường client | A91, B91, C91 | [Bằng chứng](../g9/results.md) · Ba nghiệp vụ đọc, lỗi và hồi quy | R01–R03 |
| D92.1–D92.4 | Đã kiểm trên bản ghép | [Hợp đồng](../decisions/0008-g92.md) và [dữ liệu chuẩn](../g9.2/cases.json) | Giao kiểu Rust, so ứng dụng, kiểm chuyển phiên bản và hồi quy | [R01–R06 và 10 nhóm kiểm riêng](../g9.2/acceptance.md) |
| D93.1–D93.4 | Đã kiểm bản ghép trong lab | SHA kế hoạch, kiểu và bàn giao A/B/C | [Core, ứng dụng và kiểm bản ghép](#bàn-giao-g93) | [R01–R14 và các nhóm kiểm riêng](../g9.3/acceptance.md) |
| D94.1–D94.5 | [Đã ghép S6](../g9.4/results.md) | Gốc `d29c78c`, chương trình đo Rust và ba client | [Core, ứng dụng, bộ đo Rust và quyết định ghép](#bàn-giao-g94) | [G9.4](../g9.4/acceptance.md) · [BENCH-94](../g9.4/performance.md) |
| D95.1–D95.5 | [Chức năng S6 đạt trong lab](../g9.5/results.md) | [CHG-012](../coordination.md#chg-012) | [Core, ứng dụng và bản ghép](#bàn-giao-g95) | [G9.5](../g9.5/acceptance.md) · [BENCH-95](../g9.5/comparisons.md) |
| D96.1–D96.5 | Đạt chức năng trên bản ghép `b33ee2c`, BENCH-96 mở | [CHG-013](../coordination.md#chg-013) | [Tích hợp và kiểm chứng](#bàn-giao-g96) | [G9.6](../g9.6/acceptance.md) · [BENCH-96](../g9.6/performance.md) |
| D97.1–D97.5 | [Ghép tại `226528c`](#bàn-giao-g97) | [ADR 0013](../decisions/0013-g97.md) và [fixture](../g9.7/cases.json) | Hợp đồng core, ma trận ứng dụng và bốn quy trình | BASE-97, APP-97, FLOW-97, REG-97 |
| D98.1–D98.5 | [Đã kiểm S0–S5](#bàn-giao-g98) | [Kế hoạch](../g9.8.md) và [đáp án](../g9.8/cases.json) | Core, ba client, ứng viên và hồ sơ độc lập | BASE-98, APP-98, GRAPH-98, FLOW-98, REG-98 |
| D99.1–D99.5 | [Đã kiểm S0–S5](#bàn-giao-g99) | Tiền kiểm trên 71f3c4b | Core, ba client và ứng viên chung | BASE-99, APP-99, FLOW-99, REG-99 |
| D910.1–D910.5 | [Kế hoạch](#kế-hoạch-g910) | SHA kế hoạch và G9.9 | Core, ba client và ghép | BASE-910, APP-910, FLOW-910, REG-910 |

Số cuối của mã việc là số mốc. Có thể chuẩn bị với dữ liệu mẫu trước khi ghép. Xem [điều kiện qua mốc](../plan.md), [hợp đồng](../contracts.md) và [mã ca G1–G3](../acceptance.md). G4 dùng [ma trận nghiệm thu riêng](../g4/acceptance.md).

## Kế hoạch G9.10

`g910/d-integration` · [Giới hạn](../g9.10.md#giới-hạn-kế-hoạch-và-review) · [D910.1–5](../g9.10.md#công-việc-theo-luồng) · [Phụ thuộc](../status.md#đồng-bộ-review-g910) · [v0.17](../contracts.md#v017--chg-017) · [Nền G9.9 đã push](../status.md#đồng-bộ-review-g99).

Giao posql-core trước. Ghim [bộ tiền kiểm](../g9.10/acceptance.md) và baseline từng client trước khi bật format 10. Nhận SHA từng luồng, kết quả TDS từ A, cây và SQL từ B, chứng cứ PG từ C. Kiểm 972 lượt đọc, 30 quy trình và 20 lượt T910, test âm, rollback, hai image và đủ 53 bước. Giữ riêng dữ liệu trước và sau, dừng công nhận toàn mốc nếu một nhóm còn thiếu. D quản lý riêng nhánh ghép g910/integration.

## Bàn giao G9.10

**Sau review · `991e94e`.** Đã ghép test format 11. BACK-05 kiểm trực tiếp ECONNREFUSED, lưu tám mốc đến khi PG hết phiên. Tách lab từ trước `g5-lab`. [Runner](../g9.10/regression.py) giữ lần lỗi và chạy tiếp các bước độc lập. [Phép đối chiếu cache](../g9.10/cache.py) dùng cùng client và tách riêng khoảng làm nóng. Xem [bản ghép sau review](../g9.10/results.md#sau-review).

**S6 · `fca88da` → `fa4b6f2`.** D đã ghép bản sửa sớm của C sau khi dừng ứng viên `ff7c628`. [Diễn tập drain](../evidence/g9/fa4b6f2/g9.10/drain910.json) kiểm F10 thay dữ liệu và quay lui trên cùng PostgreSQL. [Bộ kiểm ngoại tuyến](../g9.10/verify.py) tách tính đúng của hồ sơ khỏi kết quả [REG-910](../g9.10/results.md#hồi-quy). Giữ nguyên lần G5 vượt hạn, kể cả khi chẩn đoán riêng trên máy rỗi đạt. [Sổ nhánh và review](../status.md#đồng-bộ-review-g910) là điểm đối chiếu trước khi chuyển nguồn. Không ghi vào nhánh review. Hoãn PERF-08, staging mở 0/11.

**Phần đã ghép trước S6** · [Phạm vi](../g9.10.md#giới-hạn-kế-hoạch-và-review) · [Tiêu chí](../g9.10/acceptance.md) · [Hai bước còn mở](../g9.10/regression.md). Làm việc từ `dd4dd74`. D giao core `843cfbd` trước khi bật chức năng. Các commit riêng tiếp theo gồm `d351a75` cho ba client, `9c4df27` cho mapping và kiểm hồ sơ, `b0ff528` cho biến động dữ liệu và biên EF, `aca7e33` cho lịch hồi quy tách riêng các bước nhạy thời gian. Đã nhận catalog `398ec52`, B `2c50f7a`, C `fd384f1` và A `6d23d06`.

| Bước | Kết quả phát triển trong lab |
|---|---|
| S0 | Bản ghim G9.9, ứng viên format 9 và sau khi ghép C trên format 10 đều đạt 11/32 mỗi client, T910 đạt 4/20. Chạy trước khi ghép C trên format 10 nhận 50002 ở R73.01 vì adapter mới nhận đến format 9 |
| S1 | `b513b42` đạt 12/32 mỗi client và 8/20 T910. R75.03 gửi 30 bind |
| S2–4 | B giao cùng commit cho hai dạng mảng và JOIN. Trên `4e11410`, đối chiếu theo nhóm R73–77, R73–79 rồi toàn bộ R73–80 trong cùng báo cáo. Mỗi client đạt 20/20, 28/28, 32/32 tương ứng. T910 đạt 20/20 |
| S5 | Chạy đủ sáu quy trình bổ sung, 107 yêu cầu đổi mapping, từ chối và phục hồi. Thử riêng F09 sau khi chuyển vùng của khách 4, loại đơn 106 ở các bước sau. Thử 31–33 khóa thành 40 đối số, kiểm 50001 và đọc tiếp cùng phiên |
| S6 | Dùng SHA chung ở [sổ bàn giao](../status.md#bàn-giao-g910). Kiểm ứng dụng trên Release, đối chứng v9 và hai image, tách kết quả APP-910 khỏi REG-910 |

Giữ [bộ kiểm từng lệnh](../../tests/clients/orm/g910.py) và [kiểm chênh lệch](../../tests/clients/orm/verify_d910.py) có cùng khóa client, ID và biến thể. Không tính lại các lượt CTE, SQL, flow, ca bị chặn hoặc kiểm chẩn đoán vào tổng đọc chính. Dùng `--prepare` của [runner](../g9.10/regression.py) để dừng trước g8-quick. Khi các tác vụ khác kết thúc, gọi lại cùng tham số với `--resume` và bỏ `--prepare`. Runner giữ nguyên lệnh, dữ liệu, ngưỡng và kết quả trượt. Hoãn PERF-08 và 207 đường. Staging mở 0/11.

## Kế hoạch G9.9

`g99/d-integration` · [Giới hạn](../g9.9.md#giới-hạn-kế-hoạch-và-review) · [D99.1–5](../g9.9/acceptance.md) · [Phụ thuộc và nhánh chỉ đọc](../status.md#đồng-bộ-review-g99) · [Hợp đồng v0.16](../contracts.md#v016--chg-016).

Ưu tiên các biểu thức tính tiền, ngày và NULL trong truy vấn đọc. [Hợp đồng nghiệm thu](../g9.9/acceptance.md) tách đọc, scalar độc lập, tham số, quy trình và hồi quy. Hoãn PERF-08 và 207 đường. Staging mở 0/11.

## Bàn giao G9.9

**[Kết quả S6 trên `4d7da84`](../g9.9/results.md).** Đã kiểm 105 báo cáo ứng dụng, 18 lượt image và đủ 53 bước nền. REG-99 còn mở ở quick của G7 và LOAD-01 mặc định. Đã lưu lần g8-lab trượt và lần chạy riêng đạt. D kiểm lại hai bước còn mở cùng A/C, không dùng CI thay mặc định.

`g99/d-integration` từ `plan/g9.9@8a3941d`. D giao giao diện đầu tiên ở `dff0d84` cùng nhánh từ chối an toàn ở B/C. `a7069c7` bổ sung bộ chạy ba client, `f48f6d6` kiểm mapping độc lập, `603bbee` kiểm kết quả và đột biến. Mã dịch vụ thuộc Cargo workspace. C# chỉ là client EF Core hoặc Dapper. Tedious là driver TDS độc lập. Python chuẩn bị lab, chạy lệnh và so dữ liệu.

| Mốc ghép | Kết quả giao tại bước đó |
|---|---|
| S0 `b9e04d0` | Mỗi client qua 4/40 trên Release v8 gốc, format 8 của binary mới và format 9 trước khi bật biểu thức. Đã chạy lại 756 lượt cũ cùng 16 CTE trên format 9. Binary S0 ở `f19288f` cùng Rust, sau đó thêm công cụ D |
| S1 `67caeee` | 16/40 ở mỗi client. Ngày, hiệu ngày và truyền NULL |
| S2 `e1a336d` | 28/40 ở mỗi client. Số thập phân và COALESCE |
| S3 `55b3ec1` | 40/40 ở mỗi client, gồm JOIN có tính tiền. 24 lượt SQLBatch/RPC riêng qua hai driver |
| S4 `965f74e` | Thêm 49 lượt trên mapping khác, gồm 19 lần 50001 trước executor và 19 lệnh tốt liền sau. So 8 kết quả PG độc lập và giữ đúng số rộng trên .NET |
| S5 `25ab5e1` | Sáu quy trình mới, 24 bước và 18 liên kết, đọc lại 120 ca ở UTC+7. Dùng kết quả thật để truyền tham số |
| S6 | Từ checkout sạch ghép bốn luồng. Ghi riêng SHA, hash Release, binary quan sát, hai image, các lần trượt và trạng thái LOAD-01 vào [bảng chung](../status.md#bàn-giao-g99) |

**Kiểm chéo trước S6.** `bdb57e6` bổ sung `RelationPlan.expression_read` cho truy vấn chỉ có biểu thức ở WHERE. C phải phát hiện cả trường hợp mất toàn bộ cây kiểm chứng khi mọi cột chiếu đều lấy trực tiếp. `691387e` mở COMPOSE-99 lên 57 lượt, bao gồm 21 lần từ chối và 21 lần dùng lại phiên. Đã chạy đủ 57 trên Release `4d7da84` sau sửa B/C. Kiểm riêng `COALESCE(...) IS NULL`, cột trong ngoặc, DATEDIFF chỉ ở WHERE và phân biệt phép trừ tại SELECT với phép cộng trong điều kiện R72. Dùng [sổ chung](../status.md#bàn-giao-g99) để kiểm trạng thái từng nhóm của S6 trước khi chốt. Không cộng các lượt này vào APP-99.

**Chạy lại.** Dựng client với `dotnet restore --locked-mode tests/clients/orm/efcore` và `dotnet build --no-restore -c Release tests/clients/orm/efcore`, cài theo lockfile trong `tests/clients/orm/tedious`. Chạy `python3 -B tests/clients/orm/g99.py --binary "$RELEASE" --out "$out/matrix99.json"`. Thêm `--format8` và đổi tệp đích khi kiểm binary mới với v8 và khi quay lui binary cũ. `--focus` chỉ kiểm nhóm mới. Chạy `compose99.py` bằng cùng hai tham số chính. `verify_d99.py` so ba báo cáo. `python3 -B -m unittest discover -s tests -p test_g99.py` kiểm 5 nhóm sai lệch về ID, tham số, giá trị, metadata, loại lệnh và liên kết.

**Giao A/B/C.** Gắn lệnh thực từ interceptor vào bằng chứng RPC. So vị trí slot, nguồn và kiểu qua từng tầng. Không dùng Number cho hệ số rộng vượt 53 bit. Khi không khớp, giữ ca cùng driver, phiên bản, SHA, bước và lệnh tái hiện. D báo rõ bước còn mở. Không đếm lại lượt image và kiểm múi giờ vào 876 lượt.

## Kế hoạch G9.8

`g98/d-integration` · [Giới hạn](../g9.8.md#giới-hạn-kế-hoạch-và-review) · [D98.1–5](../g9.8.md#công-việc-theo-luồng) · [CHG-015](../coordination.md#chg-015) · [Nghiệm thu](../g9.8/acceptance.md) · [Sổ nhánh](../status.md#đồng-bộ-review-g98).

## Bàn giao G9.8

**`g98/d-integration` từ [`a5db713`](https://github.com/OrgGem/posql/commit/a5db7130dcec62b4dd35f54f2ff4a7da55ae93fd).** [Sổ nhánh và bản ghép](../status.md#bàn-giao-g98) · [Điều kiện](../g9.8/acceptance.md) · [Kiểu dùng chung](../../crates/posql-core/src/blocks.rs) · [Bộ chạy](../../tests/clients/orm/g98.py).

| Việc | Thực hiện và đầu ra |
|---|---|
| D98.1 | `d3aed8d` giao kiểu khối và xuất cột theo vị trí. A, B, C nhận cùng commit. `9e025f3` nhận lệnh và metadata của ba client. Trên v7 mỗi client qua đúng 4/32 ca R61. S0 với v8 giữ nguyên kết quả, 660 lượt cũ và 16 CTE |
| D98.2 | `9e025f3` và `dee35fc` dùng LINQ thật với DbContext riêng. Dapper 2.1.66 dùng multi-mapping có khóa đầu đoạn, Tedious giữ nguyên cột lặp. Kiểm từng ô trước khi gom, sau đó gom liên tiếp và đối chiếu từng đối tượng. A kiểm cả hàng EF chuyển qua TDS |
| D98.3 | S1–S4 cả ba client lần lượt qua 16, 24, 28, 32 ca. [Sáu câu T98](../g9.8/tsql.json) dùng 12 SQLBatch, 6 RPC. Kiểm riêng hai chiều sắp xếp theo ngày nullable trên **mỗi** driver. Có thể tái lập bằng `python3 tests/clients/orm/g98.py --focus --stage 4 --binary "$gw" --out "$out"` sau khi build client |
| D98.4 | 24 truy vấn tracking, mỗi ca tạo lại context. Kiểm cùng instance, liên kết ngược, Unchanged và số lượng entity. Mỗi quy trình F05–F06 dùng một kết nối. Mọi đối số sau bước đầu được lấy bằng JSON Pointer từ kết quả bước trước. `713afc5` và `3ea056b` kiểm sai nhãn, giá trị, liên kết, tổng hợp nhầm và sai SHA |
| D98.5 | Ứng viên sạch `71f3c4b` nhận mã D `8ac01d1`, gồm bản sửa fixture MAP-96. D kiểm [ma trận và quay lui](../../tests/clients/orm/verify_d98.py), giữ báo cáo S0–S5 riêng với S6. Đạt 16/16 ma trận image và [52/53 bước hồi quy](../g9.8/results.md#hồi-quy). Giao lại LOAD-01 mặc định cho A, C và D. Xem [bản ghép](../status.md#bàn-giao-g98). Chỉ ghi vào nhánh nguồn. Các nhánh `review/**` chỉ đọc |

Khi đổi fixture, đối chiếu [đồ thị từ dữ liệu gốc](../g9.8/lab.py) trước. Khi lệch hàng, đối chiếu lệnh EF và báo cáo observer theo client, phiên và vị trí. Phân biệt hàng phẳng với đối tượng gốc, kiểm cả tập rỗng và khách không có con. Không cộng tracking, T98 hoặc quy trình vào 756 lượt đọc. Giữ staging mở 0/11 và tiếp tục hoãn PERF-08.

## Bàn giao G9.7

**`g97/d-integration` từ [`5c7e8be`](https://github.com/OrgGem/posql/commit/5c7e8befebb7f5c84fac0aeda1c601156a644f39).** [CHG-014](../coordination.md#chg-014) · [Mục tiêu](../g9.7/acceptance.md) · [Bản ghép](../status.md#bàn-giao-g97) · [Lệnh chạy](../g9.7/runbook.md).

| Việc | Thực hiện và đầu ra |
|---|---|
| D97.1 | `b66ad4a` giao `ReadProof` và miền trang cho A/B/C. B bổ sung `ReadOp::Literal` ở `ffeaa4d`. Đối chứng G9.6 Release `b33ee2c` qua 18/48 ca mới của EF, 23/48 Dapper, 23/48 Tedious. Giữ nguyên 516 lần đọc và 16 CTE |
| D97.2 | `b9623a8`, `7a2e815`. Gọi LINQ thật, lấy lệnh EF qua interceptor, dùng SQL riêng trên Dapper và Tedious. `d82cc2a` ghim lệnh hai client này, `9744059` kiểm ánh xạ record và scalar bằng Dapper `GetRowParser<T>` |
| D97.3 | `c6eb713`, `be3d3b0`. Kiểm kiểu, nhãn, thứ tự và tập rỗng. Ghi bước lỗi và bước bị chặn vào tệp riêng, tiếp tục quy trình độc lập. Bảy unit test kiểm cả trường hợp sửa SQL, thiếu bước và đổi ô nguồn |
| D97.4 | `562846a`, `be3d3b0`. Kiểm catalog đổi tên và ID, dữ liệu phụ, thứ tự bind và cờ NULL của CASE. 12 quy trình, 51 bước, 27 liên kết, 8 lần chạy lại COUNT có điều kiện và 16 ca trên mapping thứ hai. Tất cả tách khỏi 660 lần đọc |
| D97.5 | Tại `g97/integration@226528c`, A `f92fdbb`, B `ffeaa4d`, C `58e49ca`, D `be3d3b0`. Kiểm lại đủ 660 + 16 trên bảy bảng, cùng 58 lệnh biên và 30 điểm kiểm PG. D giữ hồ sơ hồi quy và công cụ kiểm ngoại tuyến trên nhánh ghép |

**REG-97 còn mở.** Đã gọi đủ 53 bước trên cùng SHA. 51 đạt, hai bước LOAD-01 cũ có mẫu vượt ngưỡng. Lưu đầy đủ các lần thử và kết quả image độc lập. Không niêm phong hồi quy hoặc ghi nhận đã đạt hiệu năng. [Kiểm hồ sơ](../g9.7/runbook.md#kiểm-ngoại-tuyến).

**Khi tiếp tục.** Mở [sổ review](../status.md#đồng-bộ-review-g97), kiểm đúng nguồn và SHA. Dùng bản ghép để thử lab, vì D chỉ sở hữu core và client. Ứng dụng thật, đối chứng SQL Server, PERF-08 và staging chưa nghiệm thu. Không suy mức tương thích chung từ số ca lab. Công cụ thử Tedious dùng số JavaScript cho Decimal, có kiểm khứ hồi hai chữ số lẻ và số cent thực trên TDS cho R52. Chưa bảo đảm độ chính xác với mọi decimal.

## Bàn giao G9.6

**Kết quả D trên bản ghép `b33ee2c` ngày 28-12-2026.** Đạt 42 nghiệp vụ × 3 client, 516 lượt chính, 16 CTE riêng, 53 bước, 12 ma trận image. [Review D](https://github.com/OrgGem/posql/blob/0d1c4fb8042e4ca26d4b1272389deef02b9914bc/REVIEW.md) đúng `948cfef`. Tại `d21bbad`, Rust kiểm cả giá trị và số đối số từng cỡ. Tách đường kiểm S1. WALK đã đối chiếu thêm 18 lượt chèn/xóa giữa hai lần đọc. BACK băm mảng JSON có ranh giới rõ giữa các phần và đã quay lại G9.5 trên hai database.

D lưu `docs/evidence/g9/b33ee2c/g9.6/` trên nhánh tích hợp. BENCH-96 đủ 937 lượt, giữ 13 lượt khi dừng ở 21/200 và từ chối 9 bản sai. S6 có 1 ô ổn định, 1 cảnh báo R36, 47 ô nhiễu và 6 ô trùng hash. R39 cỡ M trên Dapper một phiên cũng nhiễu ở cả S5 và S6. D giữ hồ sơ này, chỉ lặp cả profile trong thư mục mới. Ưu tiên thu tập truy vấn ứng dụng đã ẩn danh và thống kê nghiệp vụ đạt, lỗi, bị chặn, chưa thử trước khi mở rộng phạm vi.

**Mã phục hồi trên `g96/d-integration` từ `plan/g9.6@1d0960a`.** [Giới hạn](../g9.6.md#giới-hạn-kế-hoạch-và-review) · [D96.1–D96.5](../g9.6.md#công-việc-theo-luồng) · [Sổ nhánh](../status.md#đồng-bộ-review-g96). D giao các kiểu [PageSpec và PageBounds](../../crates/posql-core/src/paging.rs) ở `a509cda3` cho cả ba luồng. D nhận catalog B `775532c7` và worker PG của C qua `e13095a8`. Dùng nhánh ghép `g96/integration` khi kiểm TDS.

- [CLI Rust](../../crates/posql-bench/src/workload.rs) nhận lịch `g96:` từ S0 tại `a55bc691`. Kiểm nhanh bằng `cargo run --locked -p posql-bench -- plan g96:quick 0`. Hồ sơ dùng schema 4, ghim đối chứng G9.5, kiểm tham số theo cỡ và tách phép so A/B theo mốc. Test lịch đếm 937 lượt dự kiến, gồm 601 ở S6.
- [Ma trận](../../tests/clients/orm/g96.py) có đường từ chối qua `--format5`, mở dần bằng `--stage 0` đến `--stage 6` và kiểm đổi tên vật lý qua `--remap`. [Bộ duyệt](../../tests/clients/orm/walk96.py) so các trang với kết quả đủ, kiểm riêng R40 bọc, R37 khi dữ liệu đổi và cặp R42/O42 trên ba cỡ. [Quay lui](../../tests/clients/orm/back96.py) cần đúng binary G9.5 đã ghim.
- [EF Core và Dapper](../../tests/clients/orm/efcore/PageReads.cs) là client thử bên ngoài. Bản dựng Release đã thành công. Đã chặn lệnh trước khi gửi mạng để đối chiếu 32 lệnh LINQ, 12 mẫu và 76 tham số với [SQL chốt](../g9.6/linq.md). [Tedious](../../tests/clients/orm/tedious/g94.mjs) kiểm độc lập kiểu, hàng và DONE.

**Khôi phục.** Chưa đủ chứng cứ xác định nguyên nhân mất đối tượng `150bd79` hoặc xác nhận trùng byte. Đã dựng và kiểm lại toàn bộ từ S0. Không dùng mẫu cũ. Hoãn 207 đường, staging mở 0/11.

## Bàn giao G9.5

**[Chức năng S6 đạt trong lab](../g9.5/results.md) tại `g95/integration@7aa2d04`.** Nhánh `g95/d-integration@a9f2798`. Ba client EF Core LINQ, Dapper và Tedious đạt 102/102 tổ hợp, 420/420 ca đọc. Dapper và Tedious chạy thêm 16/16 ca CTE. Đã qua 53/53 bước hồi quy, hai image × năm format và 324 ca khi quay về G9.4 trên hai database lab.

**[BENCH-95 chưa nghiệm thu](../g9.5/comparisons.md).** D giữ sổ review theo đúng SHA, kiểm lại hồ sơ từ clone sạch và giao từng mã còn mở cho A, B hoặc C kèm client, cỡ dữ liệu và cặp đo. Giữ nguyên ngưỡng và các lần thử trước. Đối chứng SQL Server thuộc G15. Tiếp tục hoãn 207 đường PERF-08. Staging mở 0/11.

[Giới hạn](../g9.5.md#giới-hạn-kế-hoạch-và-review) · [ADR 0011](../decisions/0011-g95.md) · [Chuyển bước](../g9.5.md#trình-tự-ghép) · [Sổ review](../status.md#đồng-bộ-review-g95).

**Các bước trước S6.** `g95/d-integration` từ `7ad398f` đã giao `ScopedPlan` ở `e4ff764`. Dùng [g95.py](../../tests/clients/orm/g95.py) cho ma trận và [guards95.py](../../tests/clients/orm/guards95.py) cho biên ngữ nghĩa. [CLI Rust](../../crates/posql-bench/src/workload.rs) nhận tiền tố `g95:`, giữ nguyên lịch G9.4. Đã kiểm lại 14 hồ sơ bằng cả hai CLI tại checkout `d35a2e1`.

**Bàn giao sang `g95/integration`.** Đã ghép A `2510ca1`, B `6b69389` và C `0548f77`. S0–S5 lần lượt qua 324, 372, 396, 396, 420 và 420 ca. Từ S3 có thêm 16 ca CTE mỗi lần. S4 đổi tên vật lý, thêm bảng bằng cấu hình và xác nhận quyền qua PG. S5 kiểm một lần nữa 420 ca, 16 CTE, hủy trong GROUP BY, nạp lại và quay lui 324 ca. Đã chạy 41 test Rust của adapter sau phản hồi review. Tám ca cần fixture có bộ chạy riêng.

Đã xác minh 808 lượt BENCH-95 trong 13 hồ sơ S0–S5. Ở S5 dừng sau lượt 35, giữ nguyên nhóm 1, phục hồi từ 28. Bốn bản thử thay revision, tệp thực thi, dữ liệu và mẫu đều bị từ chối. Giữ riêng cảnh báo R16 một phiên ở S4 và kết quả hiệu chuẩn R12 chưa đạt ở control S0. S6 đã kiểm đủ 681 lượt, 44/61 ô so cặp ổn định. Đo lại các nhóm hiệu chuẩn nhiễu của regression (1–5, 10) và full (1, 5, 6, 19) bằng cùng lịch và ngưỡng. Giữ nguyên mẫu ban đầu.

## Bàn giao G9.4

**Bản ghép `4183949`.** [Chức năng đạt trong lab, BENCH-94 còn mở](../g9.4/results.md). Giữ nguyên các mốc và mẫu. Theo dõi review nguồn và [chênh lệch p95](../g9.4/comparisons.md), lặp lại khi thay đổi được kiểm soát.

[Giới hạn](../g9.4.md#giới-hạn-kế-hoạch-và-review) · [CHG-011](../coordination.md#chg-011) · [ADR 0010](../decisions/0010-g94.md) · [Nghiệm thu](../g9.4/acceptance.md). Nhánh `g94/d-integration` xuất phát từ `plan/g9.4@d29c78c`. Kiểm `review/g94/d-integration` ở chế độ chỉ đọc theo [quy trình](../branch-review.md).

| Việc | Thực hiện bằng Rust và kiểm trong lab | Người nhận và điều kiện ghép |
|---|---|---|
| D94.1 · S0 · BASE-94 | Xác nhận G9.3, khóa hai bộ dữ liệu và lệnh EF rồi giao commit kiểu Rust trong `posql-core` cùng mọi thay đổi để workspace build được. | A/B/C nhận cùng SHA, digest và ca biên. Dừng khi thiếu đường lui hoặc 180 ca cũ sai. |
| D94.2 · S1–S4 · R15–R26 | Điều phối `tests/clients/orm`. Chạy LINQ thật, Dapper và Tedious qua TDS. Ghi SQL do provider sinh, bind và kết quả đã ẩn dữ liệu theo từng mã lab. | Giao lỗi đầu tiên cho đúng luồng. Các mốc lũy kế là 228, 252, 276 rồi 324 ca. Không chấp nhận tính toán phía client. |
| D94.3 · S5 · BACK-94 | Ghép ca âm, tải lại, hủy và khôi phục G9.3 bằng format 3 trên cùng DB sau khi rút hết phiên. | A/C xác nhận dọn tài nguyên. B xác nhận mapping. D đối chiếu lại 180 ca. Không chuyển bước nếu mất dữ liệu. |
| D94.4 · S6 · LAB-94 | Tại `g94/integration` ghi SHA nguồn, phụ thuộc và SHA đã đo. Chạy toàn bộ 53 bước, hai image với bốn format, ma trận và nhóm kiểm riêng. | Giao hồ sơ có thể kiểm từ clone sạch và sổ review cho cả bốn luồng. Tách commit bằng chứng khỏi mã chạy lab. Kết luận cuối ở sổ tích hợp. |
| D94.5 · S0–S6 · [BENCH-94](../g9.4/performance.md) | S0 dựng `crates/posql-bench` bằng Rust. Tái dùng cách làm nóng, hiệu chuẩn, đảo thứ tự cặp và ghi tiến độ của PERF-08. Dùng `quick` để chẩn đoán. S1–S4 thêm từng nhóm đúng qua TDS, chạy `regression` theo cặp khi ghép. S5 kiểm dừng và tiếp tục đúng SHA, S6 chạy `full` của G9.4. | Giao A/B/C báo cáo theo ca, client, SHA và dữ liệu. Tắt `POSQL_PROFILE` trong lượt đo. Tách lượt chẩn đoán, PG trực tiếp và bằng chứng chức năng. Giữ nguyên 324 ca, hoãn PERF-08, `screen`, 207 đường và giữ staging mở 0/11. |

**Bàn giao triển khai.** A nhận ma trận qua TDS, 144 RPC mới và kiểm biên [SQLBatch/RPC](../../tests/clients/orm/guards94.py). B nhận lại SQL do LINQ sinh, kiểm tên và khóa bind. C nhận [fixture](../../tests/clients/orm/fixture94.py), 14 SELECT PG cho 15 ca đo và quy tắc đối chiếu. D giữ [lệnh đo và khôi phục](../performance/README.md) và các mốc sau.

| Bước | Gateway đã dùng | Số ca dương qua ba client |
|---|---|---:|
| S0 | `cd253ed` | 180 |
| S1 | `fc84c33` | 228 |
| S2 | `38ce079` | 252 |
| S3 | `703adaa` | 276 |
| S4 | `5f7dacf` | 324 |
| S5 | `8353b3f` | 324 trên mapping thay thế và 180 sau quay lui về G9.3 |

Các bước trên dùng binary giữ riêng trong lab. Lượt phát triển có thể có tệp đang sửa. D đã kiểm lại toàn bộ ở `4183949`. Xem [hồ sơ](../evidence/g9/4183949/g9.4/manifest.json). Đã ngắt lượt nhanh S5 tại bước 4/21, từ chối đổi revision, giữ hai lượt đầu đã khóa và chạy lại từ lượt 3 đến hết 21. Cả bốn nhóm A/A ở hồi quy S0 đều nhiễu. Không nới ngưỡng theo mẫu quan sát. Luồng D phải tách kết luận chức năng, tình trạng phép đo và review nguồn.

**Mốc so sánh.** R01–R14 dùng cùng format 3 để kiểm hồi quy, chọn R06.02 và R12.04 để đo trên G9.3 và ứng viên. Các ca đo format 4, kể cả R12, lấy bản đầu tiên chạy đúng từng ca làm mốc. Không tính tỷ lệ khi chưa có đối chứng phù hợp. Không chặn ghép theo p95 của `quick`. Sai kết quả hay dọn phiên vẫn chặn.

**Theo review G9.3 `4d3d1aa` và `e8fa48b`.** Reviewer chưa chạy lại lab Docker. D cùng C tái kiểm PG-93, ba client, hai múi giờ và hai image. Tách [ca Tedious kiểm tràn ở nhánh CASE bỏ qua](../../tests/clients/orm/tedious/g93.mjs) khỏi ma trận ba client. Giữ lịch sử lần thử dừng và lý do chạy lại.

Kiểm nhanh từ gốc repo bằng `cargo test --locked -p posql-core`. Ghi kết quả riêng cho từng nhóm [ngoài ma trận](../g9.4/acceptance.md#nhóm-kiểm-bắt-buộc-ngoài-ma-trận) trước khi D xác nhận bước tương ứng. Nếu bị chặn, giữ bước đã đạt gần nhất và ghi mã ca, SHA, lỗi và người tiếp nhận vào [bảng chung](../status.md#bàn-giao-g94).

## Bàn giao G9.3

**Đã triển khai trên nền kế hoạch `ef93624`.** [Phạm vi](../g9.3.md#giới-hạn-kế-hoạch-và-review) · [Sổ nhánh](../status.md#đồng-bộ-review-g93) · [CHG-010](../coordination.md#chg-010) · [Nghiệm thu](../g9.3/acceptance.md). D phát triển trên `g93/d-integration`, ghép bốn luồng trên `g93/integration` từ cùng SHA kế hoạch. Đọc riêng `review/g93/d-integration` và `review/g93/integration` cùng các nhánh liên quan.

| Việc | Đầu vào và thay đổi dự kiến | Bàn giao và điều kiện dừng |
|---|---|---|
| D93.1 · S0 | Dùng `g92/integration@e20e141` kiểm BASE-93. Khóa [ca và băm](../g9.3/cases.json), [lệnh LINQ](../g9.3/linq.md), DDL và phiên bản driver. Chốt TypeSpec, TypedValue, Column và OutputOrigin trong `crates/posql-core`, cập nhật Cargo workspace | A/B/C nhận cùng commit thay đổi giao diện và test đường cũ. Không tách nền riêng khi một crate chưa biên dịch hoặc 84 ca cũ trượt |
| D93.2 · S1–S5 | Trong `tests/clients/orm/` thêm dữ liệu, client kiểm R07–R14 và runner `g93.py`, `pg93.py`. Chụp tham số thật, kết quả và metadata cả khi rỗng | A nhận mẫu RPC, B nhận lệnh, C nhận schema và kiểu. D so từng hàng với dữ liệu chuẩn. Dừng nếu client tự tính, mất precision, thiếu cột hoặc có ca chưa chạy trong đợt |
| D93.3 · S1–S6 | Nhận vector A, cây và SQL B, bằng chứng kiểm miền C. Dùng chung `reload.py --format3` và `overlap92.py --format3`, thử đổi tên vật lý, rút phiên và thao tác BACK-93 | Ghi lỗi với SHA, mã ca, tầng đầu tiên sai, lệnh tái hiện, chủ trì và bước kiểm lại. Chặn chuyển đợt khi còn sai lệch hoặc giao dịch treo |
| D93.4 · S6 | Cố định SHA và hash, kiểm 42 tổ hợp, 180 biến thể, các nhóm ngoài ma trận, 53 bước, `g93.py --image` với hai image và ba format | Lưu hồ sơ riêng theo SHA, kiểm từ clone sạch rồi cập nhật runbook, trạng thái và bàn giao A/B/C/D. Chưa đủ bằng chứng thì ghi phần thiếu. Hoãn PERF-08 và giữ staging mở 0/11 |

**Bàn giao từ D cho A/B/C.** Giao diện Rust ở `2d7ba6d`, DDL và dữ liệu ở `3d98282`, ba ứng dụng và bộ quan sát ở `0a9f914`, kiểm tên vật lý và giờ dân sự ở `b91e5d9`. Bộ cũ G9.2 xác nhận 84 ca đọc và 96 ca Products bị từ chối. A nhận khác biệt độ rộng NUMERICN giữa SqlClient và Tedious. B đã sửa R09 của Dapper khi không có dấu cách trước tham số. C xác nhận CHECK trên PG 17.12 và hai múi giờ. Lưu ý cho ứng dụng Node chạy UTC+7, xem phần thời gian trong hướng dẫn G9.3.

**Kết quả S6.** D bàn giao `6b21f3a` cho `g93/integration`. Trên `b439cd3`, [180/180 biến thể](../g9.3/results.md) đạt với ba client trên schema gốc và sau đổi tên vật lý. D xác nhận lại 192 tham số qua binary có chẩn đoán, thử nhánh CASE bỏ qua phép tràn, 13 NULL có kiểu và metadata ở UTC cùng UTC+7. [Bộ 53 bước](../evidence/g9/b439cd3/regression/manifest.json) và [hai image](../evidence/g9/b439cd3/g9.3/images.json) kiểm cùng SHA. Duy trì bộ kiểm trên mỗi thay đổi giao diện. [Hướng dẫn tái hiện](../g9.3/runbook.md) · [Tự kiểm hồ sơ](../g9.3/verify.py).

**Review D và bản ghép G9.2.** `b5c579f` và `03e2dae` khớp `35758ae` và `e20e141`, không có điểm chặn. Lỗi kiểm readiness image đã sửa ở `35758ae`. Reviewer thiếu Docker và PG nên D chạy lại PG-92, hai vòng reload, hai image và bộ 53 bước trên bản ghép mới. Tra kết quả đã xác minh tại [bảng chung](../status.md#bàn-giao-g93).

## Bàn giao G9.2

**[D xác nhận bản ghép `addb279`](../g9.2/results.md).** [Ma trận](../evidence/g9/addb279/g9.2/matrix.json) đạt 18/18 tổ hợp và 84/84 biến thể. D sửa lệnh gọi readiness của image ở `35758ae`, runner ghép `89870a5` giữ nguyên binary. [Lệnh chạy lại](../g9.2/runbook.md) tách kiểm cũ, kiểm mới, hồ sơ ứng dụng, PG, hai image và quan sát bổ sung. Giữ PERF-08 hoãn, staging mở 0/11.

**[Kế hoạch](../g9.2.md) · Đã giao giao diện và runner.** D quản lý `posql-core`, hồ sơ ứng dụng, integration và quy tắc đo. A giữ thay đổi ở server. Bốn luồng dùng chung kiểu Rust tại `4997017`. Đối chiếu với [mã nguồn G9.1](https://github.com/OrgGem/posql/tree/g91/integration) tại `4b541ed`. PERF-08 hoãn, staging mở 0/11.

| Mã | Việc theo ngày | Hợp đồng và cách kiểm |
|---|---|---|
| D92.1 | Ngày 1–2, thống nhất giao diện | Từ [core](../../crates/posql-core/src/lib.rs), giao `BindValue`, vị trí nguồn, `OutputOrigin` và phiên bản truy vấn cho A/B/C. Giao B bản ghi lệnh thực và C hai bộ dữ liệu. Khóa mã băm ca, dữ liệu G9.0 và G9.1. Chạy trên bản cũ bằng cấu hình format 1 để phân loại lỗi từng câu, kiểm riêng tệp format 2 bị từ chối. Không để một lỗi khởi động che hết các ca |
| D92.2 | Ngày 3–8, giao từng bộ đọc | Trong [bộ ứng dụng](../../tests/clients/orm), đã thêm `g92.py`, `efcore/RelationalReads.cs`, `tedious/g92.mjs` và tệp lab format 2. Runner đọc [cases.json](../g9.2/cases.json) cùng tệp R01–R03 tham chiếu. So kết quả, kiểu, nhãn, tham số, token và phiên. Chạy lại lệnh từ `run.py` với tệp mới qua tùy chọn riêng, giữ nguyên đường G9.1 |
| D92.3 | Ngày 9–11, cách ly và phục hồi | Trong lab, `tests/clients/orm/reload.py` phối hợp tín hiệu, đăng nhập và phiên PG đang chờ. A giao sự kiện phiên, B giao digest và thứ tự ID, C cung cấp cách quan sát khóa. Ghi kết quả theo epoch, kiểm thay đổi TOML và lịch sử ID qua nhiều bản đã duyệt. Thử khôi phục G9.1 bằng tiến trình mới |
| D92.4 | Ngày 12–14, nghiệm thu | Trên cùng ứng viên sạch chạy [toàn bộ tiêu chí](../g9.2/acceptance.md), cả `g91.py`, `images.py`, G9.2 trên hai image và 53 bước hồi quy qua `seal`. Xác minh lại bằng chứng từ bản sao sạch và cập nhật [tiến độ](../status.md#bàn-giao-g92) |

**Chuyển lỗi cho đúng luồng.** Gửi A mã gói, khai báo và metadata sai. Gửi B hình dạng AST, cột và vị trí bind sai. Gửi C loại phụ thuộc bị thay đổi, số hàng hoặc giao dịch chưa dọn. D giữ một ID tái hiện xuyên suốt. Chỉ ghi dữ liệu tổng hợp hoặc thông tin đã lọc. Thống kê đủ 18 tổ hợp, 84 biến thể, 5 lệnh LINQ lịch sử và 10 nhóm riêng. Không thay thế lỗi nghiệp vụ bằng điểm tốc độ.

## Bàn giao G9

**G9.1 · [Bản ghép `4271fb7`](../g9/results.md).** D giữ [bộ ca](../../tests/clients/orm/cases.json), [lệnh chạy](../g9/runbook.md), báo cáo khách hàng tổng hợp và kiểm hai hồ sơ cũ. Một tổ hợp chỉ đạt khi mọi biến thể đạt, kể cả metadata tập rỗng, trạng thái khởi tạo và đọc đến cuối. Đã đối chiếu 53 bước hồi quy, 51 tệp bằng chứng và kết quả `catalog-v1` trên hai image. Cùng bộ lệnh G9.0, 3/5 câu LINQ chạy đúng, hai câu còn thiếu dùng tham số chuỗi và COUNT. Theo dõi riêng `SELECT 1` không có bảng nếu ứng dụng dùng nó để kiểm tra kết nối.

| Đầu mối | Kết quả bàn giao |
|---|---|
| D → A | Tedious 18.6.1 dùng SET đầu phiên rồi RPC `@statement`. Kiểm SQLBatch Regions qua tên cột, bit, độ dài NVARCHAR và token kết thúc |
| D → B | Cả ba mẫu LINQ được EF Core 10.0.6 sinh tự động, có tham số và dấu ngoặc vuông. Ghi lại khi Skip và Take dùng chung bind |
| D → C | Kiểm quyền và OID khi đã có statement, thử ánh xạ sang schema và bảng tên có dấu chấm hoặc khoảng trắng, kiểm dọn về 0 phiên |
| D → G9.2 | Chốt chính sách collation lab cho R04, giá trị và kiểu của COUNT cho R05, NULL khi không có vùng cho R06. Chạy đủ 18 tổ hợp trên cùng ứng viên mới |

Giao thức, catalog, compiler, truy cập PG và quản lý phiên tiếp tục viết bằng Rust. C# và Node.js chỉ là ứng dụng thử bên ngoài. Giữ PERF-08 hoãn, staging mở 0/11. Không suy ra tỷ lệ tương thích tổng quát từ 9/9 tổ hợp.

## Bàn giao G8.1

**[Kết quả bản ghép `44854f0`](../g8.1/results.md).** Đã kiểm chức năng trên hai hồ sơ, khôi phục về G7, hai cách dựng image và đo chẩn đoán. Kết quả sàng lọc 8/9 thuộc `6655f71`. Bản sửa có bằng chứng chức năng riêng. Không có điểm mới cho REG-08, LOAD-08, PERF-08 và PROOF-81. Hoãn 207 đường. Giữ G7 và staging mở 0/11. Các mốc dưới đây ghi quá trình thực hiện.

**Đã ghép trên `g81/d-integration`.** D giao giao diện chung ở `c5bc82a`, cập nhật workflow thủ công và [quy trình chấm](../g8.1/runbook.md). D giữ tài liệu chung, hằng trong core, bộ chạy, client thử, mẫu cấu hình, image và CI. [G8 trên nhánh review](../g8/results.md) là nền. Chưa đổi mốc G7 hoặc trạng thái staging 0/11.

| Việc | Thao tác và phụ thuộc | Điều kiện bàn giao |
|---|---|---|
| D81.1 · Ngày 1–2 | Khóa SHA [CHG-007](../coordination.md#chg-007), ghi phiên bản đối chứng và danh mục 19 mã. Kiểm lại điểm G8 trên bản sao. Chốt `posql_core::MAX_ROWS` với B/C, kiểu sự kiện và cách nhận profile với A/C. Dựng máy đo và chạy thử chính sách TLS trên hai image | A–C nhận commit chung, tệp mẫu manifest và quy trình so kết quả. Xác nhận lại 3 cặp cũ. Ghi quyết định kỹ thuật TLS hoặc báo sớm trở ngại cho A |
| D81.2 · Ngày 3–5 và 9–10 | Thêm `tests/g81_diagnose.py` theo [hai lượt 30 đường](../g8.1/performance.md). Tách chi phí client, GC, máy, thời gian từng trang. Tổ chức thử từng thay đổi riêng theo bằng chứng | Giao A thời gian truyền, B mã mẫu, C chi phí theo trang và môi trường. Lưu cả hai thứ tự và mọi trường hợp chưa tái hiện. Lượt trước đo cần 9/9 cặp và cả hai hiệu chuẩn đạt |
| D81.3 · Ngày 6–10 | Nhận V1–V5 theo từng SHA. Mở rộng [PageChecks](../../tests/clients/dotnet/PageChecks.cs), bộ thu profile và [lab G8](../../tests/g8_lab.py). Thêm ca `g81_lab.py`, client kiểm token sau quay lui, `g81_verify.py` và test bộ chấm. Ghép việc của C vào công cụ do D giữ | Kiểm SQL hai phía, kết quả từng client, dọn và NOCOUNT. Mẫu cấu hình có đủ năm biến chú thích. Có bảng phủ CI, lệnh chạy riêng, kết quả hai image và kiểm ca thiếu chứng cứ. Khóa một SHA sạch sau khi đủ điều kiện |
| D81.4 · Ngày 11–15 | Chạy lại toàn bộ hồi quy và [BACK-08](../g8.1/acceptance.md). Ghim binary và băm, chạy 93 rồi 114 đường. Công bố tiến độ và lưu mọi lần dừng. Dùng bộ chấm độc lập trên bản sao | A/B/C xác nhận lại từng phần trước khi D tổng hợp 19 mã, lưu quyết định và [cập nhật tiến độ](../status.md#bàn-giao-g81). Nếu chưa đủ, giao việc theo mã trượt và giữ G7 |

### Phạm vi bộ chạy D81

- [Kiểm thử hiện hành](../../README.md) gồm fmt, Clippy, Rust và doc test, Python, [check.sh pg](../../.agents/skills/posql-db/scripts/check.sh), các ca PG chạy riêng, smoke G1–G3, G4–G8 đầy đủ, probe và quick. Kiểm ca bị bỏ qua trong lệnh thường theo [danh mục](../g8.1/acceptance.md). Giữ kết quả từng ca và ghi rõ thay đổi kỳ vọng giữa G8 và G8.1.
- Bổ sung vào quy trình CI thủ công việc chạy [G5 lab](../../tests/g5_lab.py) với `--g4` trên bản `753cbb1`, `measure_compile` chạy riêng và [check-image, g4_image](../../deploy/README.md) cho hai cách dựng image. Giữ CI khi push ở chế độ nhanh. Job tổng hợp kiểm mọi job con, kể cả job bị bỏ qua. Giữ hai job tải nối tiếp trên máy ổn định ngoài CI nhanh.
- Lệnh dựng và đo chung lấy từ [benchmark G8](../g8/benchmark.md#thực-thi-trên-bản-ghép). Khi triển khai, D ghi lệnh chính xác của bộ G8.1 mới, khóa SHA tiêu chí và chuẩn đầu ra trước khi chấm. Dùng lại công thức G8. Bộ chấm G8 cũ chỉ dùng để tái lập bằng chứng cũ. Nếu tách hàm đếm chung giữa G7 và G8, trước và sau phải cho cùng kết quả trên bản sao lịch sử.
- Bàn giao riêng `diagnosis/g8/`, `diagnosis/g81/`, `diagnosis/pg.json`, `functional/coverage.json`, `back/nocount.json`, `load-result.json` và `decision.md`. Không tải MSSQL hoặc đưa bộ client MSSQL Rust cục bộ vào repo.

## Bàn giao G8

**25-12-2026 · [Kết quả bản ghép b5d0933](../g8/results.md).** D đã tính lại đủ 69 đường REG-08, 24 đường LOAD-08 và 114 đường PERF-08 theo [kế hoạch](../g8/benchmark.md). Hai nhóm đầu đạt. [Báo cáo từng cặp](../g8/results.md) ghi cả cặp vượt ngưỡng. Giữ G7 `f31d5a7`. Cả hai hồ sơ đều đọc lại thành công sau SIGTERM. Không dùng CI của kế hoạch để xác nhận mã ứng viên.

**D → A/B/C.** Tách phép tái hiện khỏi số liệu đã chấm. Ưu tiên Customers cỡ 1.000 ở một phiên và Sales cỡ 256 ở một, mười phiên. Giữ cả thứ tự G7 trước và G8 trước. Bàn giao phân vị từng trang và tải máy tại mỗi khoảng cho C, hàng đầu và phần ghi cho A, mẫu SQL cho B. Đổi bản ghép phải kiểm chức năng, hai image và chấm lại toàn bộ. Xem [cách review trên máy khác](../g8/scope.md#review-độc-lập).

### Phạm vi và các bước kiểm thử

**[G8](../g8.md) · Đã chạy D8.1–D8.4 theo lịch khóa trước.** D giữ tài liệu chung, client, lab, image, CI và quyết định theo SHA. G7 đã vào [main tại 11a4113](https://github.com/OrgGem/posql/commit/11a41134e0aed00b19d4de41fc2f0f4116603788). So với [bản đã chấm](../g7/results.md) `f31d5a7`, chỉ đổi tài liệu. Giữ staging mở 0/11.

| Việc | Đầu vào và thao tác | Điều kiện bàn giao |
|---|---|---|
| D8.1 · Tuần 1 | Khóa [CHG-006](../coordination.md), ba SHA đối chứng G5–G7 và quy tắc chốt G8, phiên bản công cụ, băm và lịch. Nhận bảng lỗi, hạn và metric của A, SQL của B, công thức M của C | Ghi SHA tiêu chí trước khi triển khai. Có mẫu manifest, danh sách ca, trạng thái chưa chạy, công thức kiểm độc lập và quy tắc dừng |
| D8.2 · Tuần 2 | Ghép client trong [tests/clients/dotnet](../../tests/clients/dotnet) và `tests/g8_lab.py`. Đối chiếu 50002 khi đầy S, đọc tiếp sau khi có chỗ, TLS và SIGTERM. Bỏ hai chỉ mục riêng trong bài hủy đồng thời với thay đổi SQL | Giao A chênh lệch số liệu từng pha, B sai khác dữ liệu và metadata, C số phiên, khóa, tên trang và dấu kiểm. Giữ riêng lỗi dự kiến của ca phủ định |
| D8.3 · Tuần 3 | Ghép số liệu và phục hồi của A, xác nhận kết quả C. Chạy [hồi quy](../../README.md), image, các ca G8, [BACK-08](../g8/acceptance.md) và kiểm công cụ chấm. Cập nhật [hướng dẫn vận hành](../../deploy/README.md) cho cấu hình và ý nghĩa gauge | Hai hồ sơ đạt chức năng trên checkout sạch. Thử ngắn đi được tất cả loại đường, unit test phát hiện thiếu trang, sai SHA, sai trung vị và ngưỡng. Khóa SHA ứng viên |
| D8.4 · Tuần 4 | Điều phối [207 đường](../g8/benchmark.md) trên máy tách biệt, nhận xác nhận A/B/C. Lưu cả phiên bị dừng và ca chưa đạt | Cập nhật [bảng tiến độ](../status.md), báo cáo từng mã và quyết định trên cùng SHA. Nếu chưa đủ 13/13, giữ G7 và nêu mã việc cần xử lý lại |

**Công cụ của bản ghép.** D bổ sung `tests/g8_lab.py` nhận đường dẫn G7 và nơi ghi hồ sơ. Script dùng PG tạm, thử hai hồ sơ, đối chiếu với công thức riêng trong client .NET và diễn tập quay lui. Sau khi ghép, chạy [phần C](../g8/plans.md) rồi các bước dưới đây. Dùng biến `g7` trỏ đến binary Release của `f31d5a7`, `out` là thư mục mới ngoài repo.

```bash
python3 -m unittest discover -s tests
python3 tests/g8_lab.py --g7 "$g7" --out "$out/functional"
python3 tests/g8_load.py quick --g7 "$g7" --out "$out/quick"
```

Giữ các lệnh chấm lịch sử của [G7](../g7/benchmark.md) để đo 93 đường, thay đúng vị trí ứng viên bằng G8. D lưu riêng SHA tiêu chí cũ trong từng nhóm và SHA tiêu chí G8 trong manifest tổng. Ở phần mới chạy `python3 -u tests/g8_load.py perf --g7 "$g7" --out "$out/perf"` để đo đủ 114 đường gồm hiệu chuẩn. Hai chế độ `quick` và `perf` dùng cùng bộ kiểm dữ liệu. Chỉ `perf` xét ngưỡng. Bổ sung `tests/test_g8.py` và workflow thủ công, kiểm bằng actionlint. Không đưa 207 đường vào CI mỗi lần push.

**Khi bàn giao kết quả.** D ghi ca mô phỏng và ca thật tách biệt, phiên bản PG, băm chương trình, lịch, lượt hoàn tất, p95 và nguyên nhân dừng. Lưu liên kết từ mã việc tới hồ sơ đã lọc theo [quy ước](../coordination.md). Duy trì [Q-01, Q-03 và Q-04](../g4/inputs.md) ở trạng thái mở. Loại bộ thử MSSQL Rust cục bộ khỏi Git, CI và hồ sơ.

## Bàn giao G7

**24-12-2026 · D7 · `f31d5a7`.** [Kết quả và quyết định](../g7/results.md) áp dụng cho PostgreSQL 17.12 tạm và SqlClient 6.1.8. [Staging](../g4/acceptance.md) vẫn mở 0/11. Không đưa client MSSQL Rust local vào repo hay artifact.

### D7.1 · Hợp đồng và phiên bản

Giữ G5 `316658d` cho phép đo lịch sử, G6 `22b6e86` cho cùng RPC và quay lui. So khớp mã băm với [hồ sơ G6](../evidence/g6/22b6e86/lab-20261223/lab.json). Kế hoạch `7e0c527` chốt [ma trận](../g7/acceptance.md) và [ngưỡng](../g7/benchmark.md). D ghép kiểu core và [hợp đồng v0.6](../contracts.md) tại `1bb2b9a`. Bản `519a6cc` đồng bộ client sau S3 và kiểm độ rộng cột. D đo lại toàn bộ trên bản tối ưu `f31d5a7` với cùng client.

### D7.2 · Client và kết quả

[Sales.cs](../../tests/clients/dotnet/Sales.cs) giữ danh sách kỳ vọng riêng. [g7_lab.py](../../tests/g7_lab.py) thử cả khi thiếu Orders và khi có hai bảng. Mỗi lần mở gateway đặt hồ sơ cố định. D đối chiếu kết quả từng ô, kiểu và chiều dài, mốc sau khi đóng reader, bộ đếm và mã lỗi. Trong REJ-07 chỉ đo sau S3. Có 24 từ chối, hai lần đọc đối chứng, bốn hàng và không có lệnh phiên hay lỗi thực thi trong cửa sổ này.

### D7.3 · Công cụ và quay lui

Chạy [hồi quy](../../README.md), hai cấu hình của [image](../../deploy/README.md), [test bộ chấm](../../tests/test_g7.py), rồi [quy trình theo SHA](../g7/benchmark.md). D chủ trì BACK-07. Khi dừng, client ngừng S/J/K, bỏ trang dở, dùng phiên mới trên G6 để đọc Customers. Giữ độc lập mốc từ chối kết nối, mốc khôi phục 256 hàng và mốc rút hết phiên. Kiểm lại 11 RPC trên 2.501 khách, từ chối mẫu mới và dọn cả hai role.

### D7.4 · Chấm và bàn giao

[Workflow thủ công](../../.github/workflows/g7.yml) chạy các phép đo dài nối tiếp. D lưu [hồ sơ](../evidence/g7/f31d5a7/lab-20261224/decision.md), công bố mọi vi phạm và kiểm mã băm lần cuối trước khi ghi [trạng thái](../status.md). G7 là mốc lab mới. Giữ G6 `22b6e86` để quay lui. A nhận các ca token và hủy, B nhận corpus truy vấn, C nhận cây EXPLAIN và số liệu dùng lại statement. Bất kỳ thay đổi binary nào đều cần một lần đo mới.

### Tối ưu và kiểm tra lại trên `f31d5a7`

- [Chẩn đoán](../../tests/g7_diagnose.py) so với [lần đầu](../g7/results-519a6cc.md) ở bốn tải, tách khỏi chấm điểm. Chỉ lưu thống kê, mã băm và số đếm cgroup. [Unit test](../../tests/test_g7_diagnose.py) bắt cả trang rỗng, mẫu thừa, mẫu thiếu và trường thời gian sai.
- [Quy trình đo](../g7/benchmark.md) giữ đối chứng G5/G6 và ngày chốt ngưỡng. Chạy tuần tự trên checkout sạch. Không dùng kết quả profile, quick hay probe để duyệt hồi quy. Giữ cả các lần hiệu chuẩn nhiễu. Đổi binary cần đo lại đủ 93 đường.
- Bàn giao A kiểm thời điểm có hàng đầu và dọn ghi dở, B giữ bộ âm tính và bảng bind, C giữ kiểm quyền, OID và khóa khi hủy. D tiếp tục giữ Q-01, Q-03, Q-04 cùng [phiếu staging](../g4/inputs.md) ở trạng thái mở.

[Chẩn đoán](../../tests/g7_diagnose.py) thử thêm một phiên trang 256 với chín trang đầy, một trang 197 và một trang rỗng. Khi chấm vẫn dùng cùng bộ chạy không bật profile. Giữ nguyên cả [lần đầu](../g7/results-519a6cc.md) và [lần tối ưu thứ nhất](../g7/results-a839330.md). Nếu một cặp vi phạm, lưu tất cả đường của bản đó và chuyển cho cả bốn luồng cùng phân tích.

**[Kết quả trên `f31d5a7`](../g7/results.md).** Đã kiểm 90 test Rust thường, 6 ca riêng, 33 test Python và đủ 93 đường. Đạt 9/9 bộ ba, 12/12 cặp phân trang, 3/3 cặp cùng RPC, 12/12 cặp đơn hàng. G7 là mốc lab mới. Giữ G6 `22b6e86` để quay lui.

## Bàn giao G6

**23-12-2026 · D6 · Đã ghép trong lab trên `22b6e86`.** [Kế hoạch trên main](https://github.com/OrgGem/posql/commit/14f35f40ef40eead74587e075cf4c401c0c87ccc) và [CI của kế hoạch](https://github.com/OrgGem/posql/actions/runs/51385082488) tách biệt với [bản kiểm thử trong lab](../g6/results.md). D dùng G5 `316658d` làm đối chứng, v0.5 cho G6, mapping `customers-v1` chung. Staging vẫn mở.

### D6.1 · Khóa mẫu và bản đối chứng

Dựng G5 và ứng viên trong hai checkout riêng. [Client](../../tests/clients/dotnet/Pages.cs) tạo kỳ vọng từ dãy số và ba tên chuẩn trước khi truy vấn. Mỗi trang kiểm tra tên, kiểu, nullability, chiều dài, từng cặp Id/Name, số hàng và kết quả thừa. Chỉ thay mốc sau khi đóng reader thành công. G5 phải từ chối TOP tham số rồi đọc lại TOP hằng ngay trên phiên đó. A và B giữ [mẫu chuẩn](../g6/workload.md), C xác minh SQL có kiểu.

### D6.2 · Ghép client và kiểm thử

- [Bộ tích hợp](../../tests/g6_lab.py) kiểm tra phân trang cả hai chiều, thay cỡ giữa chừng, kết nối lại sau trang đầu, hai client độc lập và cập nhật có commit giữa hai trang. Chạy cả khóa rời rạc, hai biên int32 và trang cuối vừa đầy.
- [Bộ kiểm lỗi](../../tests/clients/dotnet/PageChecks.cs) cùng bộ đếm gateway xác nhận 22 câu bị từ chối, chỉ hai câu đối chứng tạo ba hàng. Kiểm tra không tiến mốc khi trang thứ hai có lỗi, đóng kết nối sau 50002. A kiểm tra byte và hủy cùng C.
- [Bộ đo G6](../../tests/g6_load.py) dùng phép đo từng đường G5 cho REG-06 và client riêng cho LOAD-06. [Unit test](../../tests/test_g6.py) kiểm tra đủ lượt, số hàng, mã phiên bản, độ trễ, phiên PG, ngưỡng chính xác và báo cáo dở dang. So thông lượng theo số mẫu và thời lượng đo, tránh làm tròn hai tốc độ trước khi so sánh.
- [Workflow thủ công](../../.github/workflows/g6.yml) chạy khi chọn revision có mã G6. Workflow push vẫn dùng kiểm tra tải nhanh. Không chạy hai phép đo dài đồng thời trên cùng máy.

### D6.3 · Nghiệm thu và quay lui

**Kết quả.** [Đã chốt 10/10 mã trong lab](../evidence/g6/22b6e86/lab-20261223/decision.md). REG-06 đạt 9/9 cặp sau 162,6 phút. LOAD-06 đạt 12/12 cặp trong 30,4 phút với 240.963 lượt duyệt qua hai bản. Trên SHA ghép, G5 đọc lại đủ 256 hàng sau 357,8 ms và G6 dọn xong sau 373,9 ms. Đã xác nhận mã băm và chấm lại từ dữ liệu từng lượt.

[Hướng dẫn chạy](../g6/benchmark.md) ghi cách tái hiện, lịch, thời gian dự kiến và ý nghĩa từng tệp. So mã băm gateway giữa lượt chức năng và hai bài tải. Client chức năng dùng Debug, client đo dùng Release. Giữ cả kết quả không đạt. Khi đổi binary cần hồ sơ mới.

**BACK-06.** Dừng phát TOP tham số, rút phiên G6 bằng SIGTERM, kiểm tra readiness 503, từ chối kết nối mới và cho phiên cũ đọc nốt. Tạo client G5 mới, đối chiếu 256 hàng, đo riêng thời gian phục hồi và dọn G6. Dùng TOP hằng trên G5 để duyệt độc lập 2.501 hàng đến trang rỗng. Kiểm tra số phiên và khóa về 0. Không phát lại lệnh dở.

**Người nhận.** A theo dõi p99 và thời gian hàng đầu. B giữ tập truy vấn chấp nhận và lỗi trước PG. C xác nhận quyền, thứ tự và ngân sách phiên. D đối chiếu [ma trận](../g6/acceptance.md) với [kết quả](../g6/results.md) trước khi đề nghị mốc lab tiếp theo. Q-01, Q-03 và Q-04 cần đầu vào của chủ ứng dụng và vận hành.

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
