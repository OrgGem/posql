# Luồng B · Biên dịch T-SQL

**Phụ trách** `crates/posql-compiler`, mô hình của `crates/posql-catalog` và các ca kiểm thử liên quan. Người nhận việc ghi tên và mã việc ở mục bàn giao.

**Đầu vào** A truyền hồ sơ SQL đã chọn khi khởi động, loại gói, câu lệnh và tham số. Hai hồ sơ tĩnh và format 1 nhận số nguyên. Format 2–10 nhận giá trị có kiểu, kể cả NULL. B dùng `sqlparser` 0.64 với `MsSqlDialect`. Mặc định là `customers-v1`. Chỉ bật mẫu Sales khi chọn `sales-v2`. Đường `catalog-v1` nhận thêm ảnh chụp catalog đã được C xác minh và A ghim suốt phiên.

**Đầu ra** B trả `Command` cho A. C nhận `QueryPlan` gồm nguồn, phiên bản ánh xạ, SQL PostgreSQL, tham số theo thứ tự sử dụng và kiểu cột. D nhận các mẫu đối chiếu và danh sách ca từ chối.

## Hàng đợi

| Việc | Trạng thái | Đầu vào cần có | Đầu ra nghiệm thu | Ca liên quan |
|---|---|---|---|---|
| B0 | Đạt trong lab | Mẫu hợp đồng | P2 · Chốt AST cho phép, mapping và quy tắc lỗi. Viết mẫu plan và ca cần từ chối trước thực thi | RPC-01, REJ-02 |
| B1 | Đạt trong lab | B0, D0 | P2/P4/P5 · Biên dịch một SELECT, literal int, đọc Id/Name, alias và ORDER BY. Phân giải tên chưa ánh xạ thành lỗi | SEL-01–03 |
| B2 | Đạt trong lab | B1, snapshot của C0 | Bind theo tên, TOP, NULLS FIRST, tham số lặp. Từ chối hint, hàm và kiểu chưa chứng minh | RPC-01, RPC-02, ORD-01, REJ-01, REJ-02, TYPE-01, TYPE-02 |
| B3 | Đạt trong lab | B2, bộ Customers từ D | Gắn phiên bản ánh xạ cho từng plan, kiểm tra tác vụ đọc dài và ca bị từ chối. Chờ mẫu thực tế để đánh giá ứng dụng | SES-02, ERR-02, LOAD-01 |
| B4 | Đã ghép trong lab, chờ Q-01 và Q-03 | Dữ liệu Customers, mẫu từ D và ánh xạ cùng C | Đối chiếu từng tác vụ và hành vi từ chối theo [Kế hoạch G4](../g4.md) | APP-04, SQL-04, MAP-04 |
| B5 | Đã ghép và kiểm tra trong lab | Ánh xạ customers-v1, truy vấn chuẩn D5.1 | [Kế hoạch G5](../g5.md) · Khóa ngữ nghĩa, thử giảm chi phí compile theo số liệu | ROW-05, PLAN-05, BASE-05, TDS-05 |
| B6 | Đã nghiệm thu trong lab | Parser 0.64 và CHG-004 | [Kế hoạch G6](../g6.md) · TOP int, LIMIT có kiểu và trường hợp từ chối | PLAN-06, REJ-06, PAGE-06 |
| B7 | Đã ghép và kiểm tra compiler tại `f31d5a7` | AST mẫu, kiểu của D, mapping của C | [G7](../g7.md) · Phân loại, JOIN, COUNT và ISNULL | SES-07, JOIN-07, TYPE-07, REJ-07 |
| B8 | Đạt ORD và DATA trên `b5d0933` | CHG-006, khóa chính C xác minh, mẫu G6/G7 | [G8](../g8.md) · Bỏ chỉ định vị trí NULL trên hai khóa chính, giữ thứ tự SortKey | ORD-08, DATA-08, PLAN-08 |
| B81 | Đã kiểm chức năng trên `44854f0` | CHG-007, hằng chung do D giữ, ca biên của C | [G8.1](../g8.1.md) · Giới hạn số hàng PG trả về cho Customers và đối chiếu SQL trong PERF-08 | LIMIT-81, ORD-08, DATA-08, PROOF-81, PERF-08 |
| B91 | Đã kiểm bản ghép `4271fb7` | [Catalog](../decisions/0006-catalog.md), [kế hoạch đã phân giải](../decisions/0007-resolved-plan.md) | Một bảng bất kỳ, bí danh, so sánh int, phân trang theo khóa, metadata ngay cả khi rỗng | R01–R03 và Regions |
| B92.1–B92.4 | Đã kiểm hai crate Rust và bản ghép | [ADR 0008](../decisions/0008-g92.md), hợp đồng Rust của D và mẫu truy vấn do client sinh | Bind có kiểu, so sánh chuỗi theo chính sách, COUNT, JOIN và kiểm thay đổi catalog | [R01–R06 và nạp nóng](../g9.2/acceptance.md) |
| B93.1–B93.4 | Đã kiểm hai crate Rust | [ADR 0009](../decisions/0009-g93.md), kiểu của D và bind của A | Catalog format 3, cây biểu thức, SQL và nguồn cột | [R01–R14, MAP-93, EXPR-93, LIMIT-93](../g9.3/acceptance.md) |
| B94.1–B94.5 | Đã kiểm hai crate Rust tại `b97d787` | [ADR 0010](../decisions/0010-g94.md), core của D, bind của A | [Catalog, phân giải và phát SQL](#bàn-giao-g94) | [G9.4](../g9.4/acceptance.md) · [BENCH-94](../g9.4/performance.md) |
| B95.1–B95.5 | [Chức năng S6 đạt trong lab](../g9.5/results.md) | [CHG-012](../coordination.md#chg-012) | [Catalog và phân giải tên](#bàn-giao-g95) | [G9.5](../g9.5/acceptance.md) · [BENCH-95](../g9.5/comparisons.md) |
| B96.1–B96.5 | Đạt chức năng trên bản ghép `b33ee2c`, BENCH-96 mở | [CHG-013](../coordination.md#chg-013) | [Khóa và phân trang](#bàn-giao-g96) | [G9.6](../g9.6/acceptance.md) · [BENCH-96](../g9.6/performance.md) |
| B97.1–B97.5 | [Đã kiểm tại `ffeaa4d`](#bàn-giao-g97) | D97.1, [lỗi v6](../g9.7/compiler-v6.jsonl) và bind A97.1 | Biểu thức, nguồn, vai trò slot và khóa trang | R43–R54, COMPOSE-97, REJ-97 |
| B98.1–B98.5 | [Đã kiểm compiler tại `6787b9a`](#bàn-giao-g98) | D98.1 và [mốc v7](../g9.8/compiler-v7.jsonl) | Nguồn, khối, thứ tự, SQL có bind | R55–R62, SQL-98, REJ-98 |
| B99.1–B99.5 | [Đã kiểm compiler tại `1d870d3`](#bàn-giao-g99) | D99.1 và đối chứng v8 | Cây, SQL, nguồn và slot | DATE-99, NUM-99, JOIN-99, SQL-99 |
| B910.1–B910.5 | [Đã kiểm compiler tại `40064e1`](#bàn-giao-g910) | D910.1 và nền v9 | AST, slot và SQL | REJ-910, SQL-910, COMPOSE-910 |

Số cuối của mã việc là số mốc. Có thể chuẩn bị với dữ liệu mẫu trước khi ghép. Xem [điều kiện qua mốc](../plan.md), [hợp đồng](../contracts.md) và [mã ca G1–G3](../acceptance.md). G4 dùng [ma trận nghiệm thu riêng](../g4/acceptance.md).

## Kế hoạch G9.10

`g910/b-compiler` · [Giới hạn](../g9.10.md#giới-hạn-kế-hoạch-và-review) · [B910.1–5](../g9.10.md#công-việc-theo-luồng) · [Phụ thuộc](../status.md#đồng-bộ-review-g910) · [v0.17](../contracts.md#v017--chg-017) · [Nền G9.9 đã push](../status.md#đồng-bộ-review-g99).

Nhận core từ D, giữ [phân tuyến v9](../decisions/0015-g99.md). Giao A snapshot 10 và C cây typed cùng ví dụ sai. Kiểm danh sách rời và JSON theo [ADR 0016](../decisions/0016-g910.md) trên một bảng trước khi ghép JOIN. Cùng D đối chiếu SQL và bind của 32 lệnh cùng T910, đặc biệt phủ định với phần tử NULL. Giao C SQL đối chứng của profile tĩnh để điều tra hai lỗi cũ. Quay lui phải khôi phục chính xác kết quả compiler v9.

## Bàn giao G9.10

**Sau review · `1d08604`.** Bản sửa test format 11 tại `f8266d5` đã có ở cả A/C/D. B giữ nguyên SQL, tên và kiểu của cặp đối chứng. C chỉ tái sử dụng statement với nguồn NoTable tĩnh ở đúng phiên bản mapping theo [ADR 0017](../decisions/0017-static-select.md).

**S6 · `1d08604` → `fa4b6f2`.** [R73–80, T910 và FLOW](../evidence/g9/fa4b6f2/g9.10/matrix910.json) qua đủ 96 lượt đọc, 20 lệnh T-SQL và sáu quy trình mới. [COMPOSE/REJ](../evidence/g9/fa4b6f2/g9.10/compose910.json) kiểm lại trên mapping tám bảng. Review kế hoạch `16d9a42` đã được phản ánh trong [ADR 0016](../decisions/0016-g910.md#cờ-nullable-của-bộ-lọc). Cờ của điều kiện WHERE tách khỏi metadata đầu ra. Ví dụ 30 hằng + 1 của EXISTS + 1 mảng đã hết ngân sách. Giữ giới hạn khi mở thêm dạng AST. B đã chuyển cho C ca cần bác trước BEGIN, xác nhận thay đổi trong `916755d`.

**02-01-2027 · Luồng B trên `g910/b-compiler`.** Từ `plan/g9.10@dd4dd74`, nhận core `843cfbd`. Đã kiểm bằng Rust trên nhánh này. D giữ kết quả ứng dụng, SQL qua TDS và hồi quy S6 trên SHA ghép riêng.

| Việc | Commit | Đầu ra cho A, C và D |
|---|---|---|
| B910.1 | `398ec52` | [Catalog format 10](../../crates/posql-catalog/src/lab-v10.toml) có digest riêng. Chỉ đổi format của mẫu bảy bảng, giữ FK. Bác reload 9↔10 và format lạ 11 |
| B910.2 | `359b86b` | [Phân giải danh sách](../../crates/posql-compiler/src/catalog/resolve/relational/read/collection.rs) tối đa 32 mục và 32 slot cả câu. IN trên 20 mục, phủ định trên 16 mục, hoặc 17–20 mục chứa hằng NULL đi vào đường mới. Giữ số lần lặp, slot đã đặt tên và hằng NULL riêng |
| B910.3–4 | `2c50f7a` | [Nguồn OPENJSON](../../crates/posql-compiler/src/catalog/resolve/relational/read/collection/packed.rs) dùng tối đa hai lần, mỗi mảng 0–256 phần tử. Giữ phép NOT và OR IS NULL của T-SQL. Chỉ dùng IS NOT DISTINCT FROM khi có đủ cả hai vế bù NULL và cùng tham chiếu trong EXISTS. Một INNER/LEFT JOIN theo FK, kiểm đủ khóa phân biệt hàng |
| B910.5 | `f8266d5`, `40064e1` | [Kiểm cú pháp, bind, alias và mapping khác](../../crates/posql-compiler/src/catalog/collection_tests.rs) cùng [42 lệnh cố định](../../crates/posql-compiler/tests/collections.rs). Dùng serde_json chỉ trong test, không thêm phụ thuộc cho gateway |

- **Cây gửi C.** Trên đường mới, `collection_read=true`, `expression_read=false`. `In` dùng lá int `Slot`, `Literal` hoặc `NullInt`. Với `IntList`, `one=None` biểu thị ANY có thể UNKNOWN. `one=Some(k)` biểu thị EXISTS luôn xác định, slot hằng int 1 trước slot mảng trong thứ tự T-SQL. Đưa biến mảng sang C ở kiểu NVARCHAR gốc. C tự kiểm lại trước khi bind int4[]. Nguồn ẩn và cột trực tiếp theo lần gặp đầu trong SELECT, ON, WHERE, ORDER BY. Đã đối chiếu với mã C `fd384f1` về giới hạn, thứ tự, vai trò, cache và khóa khi JOIN.
- **Bộ kiểm.** Chạy `cargo test --offline --locked -p posql-catalog -p posql-compiler --all-targets --all-features`. Qua 19 test catalog, 191 test compiler và 2 test fixture, bỏ qua đúng một chẩn đoán tốc độ đã đánh dấu ignored. Format và Clippy cùng phạm vi với `-D warnings` đạt. Ở compiler, 32 lệnh LINQ tăng từ 11 lên 32 và 10 câu T-SQL tăng từ 2 lên 10. Đã đảo thứ tự RPC, so slot, SQL và metadata của 13 lệnh cũ. Kết quả này không đo số lượt trả đúng ở client.
- **Hồi quy.** Giữ nguyên [đối chứng tĩnh](../../tests/g81_sql.py). Câu nhỏ thuộc NoTable, không có bind. J1 thuộc CustomersOrders, `@take` ở vị trí 1 kiểu int4. [Probe độc lập](../g9.10/quick.py) ở `22291c4` dùng đúng hai bước quick 19–20 trên loopback. Chạy `python3 -B docs/g9.10/quick.py --g7 "$G7_BINARY" --candidate "$gw" --out "$out/quick-diagnostic.json"` sau khi dựng client và binary. Ghi PID, TLS, wait event, bộ đếm và lỗi đã lọc trước khi dọn tiến trình. Client gốc chỉ báo một lỗi sau Task.WhenAll, nên không gán lỗi cho một worker cụ thể. D chạy riêng và vẫn cần nguyên [lịch REG-910](../g9.10/regression.md).
- **Quay lui.** Chỉ chuyển về Release và catalog v9 sau drain. Giữ kiểm 13 ca compiler đúng và 29 lần từ chối trên bộ 42, không sửa lệnh khi bị từ chối. Hoãn 207 đường, staging mở 0/11.

## Kế hoạch G9.9

`g99/b-compiler` · [Giới hạn](../g9.9.md#giới-hạn-kế-hoạch-và-review) · [B99.1–5](../decisions/0015-g99.md) · [Phụ thuộc và nhánh chỉ đọc](../status.md#đồng-bộ-review-g99) · [Hợp đồng v0.16](../contracts.md#v016--chg-016).

Khóa 48 kết quả compiler v8 trước khi mở format 9. Phân giải đệ quy cùng bộ toán tử cho SELECT và hai vế WHERE. Chốt DATEDIFF theo thứ tự cây, so sánh hai precision cùng scale, PK đủ phân biệt sau JOIN. Giao A snapshot và ca scalar, C chứng cứ cùng SQL. Giữ B1–2 bằng bảng phân tuyến và kiểm COUNT/First trên dây khi ghép với A.

## Bàn giao G9.9

**[Kết quả S6 trên `4d7da84`](../g9.9/results.md).** Cả ba client đạt 40/40 nhóm bổ sung và hai driver qua 24 lượt T99. Giữ giới hạn phép toán R72 và các ca chỉ có biểu thức ở WHERE. LOAD-01 chạy customers-v1, không dùng compiler format 9.

**01-01-2027 · Mã B tại `1d870d3`, đã ghép vào `g99/integration@4d7da84`.** Nền `plan/g9.9@8a3941d`. Đã nhận [kiểu chung của D](../../crates/posql-core/src/read.rs) từ `dff0d84` trước S1. Giữ [hợp đồng CHG-016](../coordination.md#chg-016). Hoãn PERF-08 và 207 đường. Staging mở 0/11.

| Việc | Commit | Đã kiểm trong Rust |
|---|---|---|
| B99.1 · S0 | `4bc7c8f` | [Catalog v9](../../crates/posql-catalog/src/lab-v9.toml) kế thừa bảy bảng và FK, có digest riêng, từ chối reload chéo format. Giữ các đường cũ |
| B99.2 · S1 | `9df2ab1` | [Phân giải](../../crates/posql-compiler/src/catalog/resolve/relational/read/computed.rs) DATEPART, CAST và CONVERT về date, DATEDIFF(day) trong SELECT và WHERE. Gặp nguồn và slot ngày đầu trước ngày cuối, kể cả khi [phát SQL](../../crates/posql-compiler/src/catalog/resolve/relational/read/emit.rs) theo thứ tự ngược |
| B99.3 · S2 | `7d73670` | [Số học chính xác](../../crates/posql-compiler/src/catalog/resolve/relational/read/computed/decimal.rs) ép kiểu mỗi kết quả theo precision và scale. Phép cộng, trừ cho (13,2). R70 dùng `$1` cho hằng numeric(1,1), `$2` cho n |
| B99.3 · S3 | `8dd9ea4` | Một INNER hoặc LEFT JOIN theo FK. R69 ép int thành decimal(12,2) trước phép nhân nên nhận (25,4). T99.04 nhân trực tiếp nhận (23,2). R71 có PaymentId nullable và Net luôn có giá trị. R72 giữ tổng (13,2) khi so với cột (12,2) |
| B99.4–5 · S4–S5 | `45c9f6e` | [Tám câu T99, bốn RPC, đổi tên và ID](../../crates/posql-compiler/src/catalog/computed_tests/composition.rs), [biên từng tầng](../../crates/posql-compiler/src/catalog/computed_tests/limits.rs) và [bảng phân tuyến v7–9](../../crates/posql-compiler/src/catalog/block_tests/dispatch.rs). Trên v1–8 cả tám câu T99 đều bị chặn |
| Kiểm chéo B/C | `1d870d3` | [Ba test hồi quy](../../crates/posql-compiler/src/catalog/computed_tests.rs) kiểm nhánh mới khi chỉ WHERE có DATEDIFF, tách hai phép tính R72, kiểm COALESCE trong điều kiện và giữ nhãn cột có ngoặc |

[Review kế hoạch 1207e5f](https://github.com/OrgGem/posql/blob/1207e5f6145cbcc8fcd3edc7b64810c96965c61d/REVIEW.md) khớp `plan/g9.9@8a3941d`. [Lệnh R72](https://github.com/OrgGem/posql/blob/8a3941d5f40a4b7530a546b4856f6c9014294303/docs/g9.9/commands.jsonl#L37-L40) chỉ cộng hai giá trong WHERE. SELECT trừ `LineTotal - Price`, hai toán hạng (12,2) cho (13,2). Biến thể `(Price + Price) - LineTotal` bị từ chối. [ADR 0015](../decisions/0015-g99.md#chọn-đường-xử-lý) ghi cách chọn một nhánh cho cả câu và kiểm cờ `expression_read` trên bản ghép.

Kiểm chéo tái hiện hai lỗi tại `5135493`. B bỏ sót `COALESCE(Amount,Amount) IS NULL` và phân giải lại cột còn ngoặc. Sau sửa, cả hai ca đạt. B giữ đường cũ cho so sánh COALESCE với cột đã được v8 nhận. So sánh chỉ dùng tham số decimal qua COALESCE đi theo nhánh mới.

Tại `45c9f6e`, `cargo test --offline --locked -p posql-catalog -p posql-compiler` đạt 18 test catalog và 178 test compiler. Tại `1d870d3`, chạy lại `cargo test --offline --locked -p posql-compiler --lib` trong thư mục build riêng đạt **181 test compiler**. Một ca chẩn đoán `measure_compile` của G5 mang `#[ignore]`. Cả hai mốc đạt `cargo fmt -p posql-catalog -p posql-compiler --check` và `cargo clippy --offline --locked --all-targets --all-features -p posql-catalog -p posql-compiler -- -D warnings`.

Đã kiểm hai phía ngưỡng 8.192 byte, 256 token có nghĩa, 32 tham số, 32 slot, 32 cột, 8 khóa thứ tự, sâu 16 và 128 nút. C kiểm trần 256 phụ thuộc ở tầng nội bộ vì giới hạn số nút chặn trước.

Trong phép kiểm Rust ngoại tuyến tạm, format 8 khớp 48 trạng thái [tiền kiểm](../g9.9/compiler-v8.jsonl). Format 9 dịch được 40 [lệnh EF](../g9.9/commands.jsonl) và 8 [câu T99](../g9.9/tsql.json). Với 40 đầu vào tương ứng, SQL của Dapper và Tedious do D giao tại `a7069c7` cho cùng schema như EF. Phép kiểm này chỉ xét compiler, không đi qua TDS hay PostgreSQL.

- **Giao A** kiểm metadata theo vị trí, cả khi không có hàng. R68 ở EF đặt n trước hằng 5. SQL của Dapper và Tedious đặt hằng 5 trước n. T99.08 có hai slot riêng cho hằng 0.0. Kiểm lại R61/R62 và T98.02 theo review B2.
- **Giao C** kiểm lại cây, quyền, typmod, nguồn ẩn, bù NULL và slot khi trúng cache. Chặn thiếu LineNo ở R69, thiếu khóa phải ở R71 và ép tổng R72 về miền cột gốc. Giữ khóa gốc khi khóa phía nối cho kết quả duy nhất.
- **Giao D** đối chiếu [từng ca](../g9.9/acceptance.md) trên một SHA tích hợp, gồm R63 đối chứng, T99, F07–08, đổi mapping, hồi quy và quay lui v8. Đánh giá riêng chức năng, LOAD-01 và trạng thái CI.

## Kế hoạch G9.8

`g98/b-compiler` · [Giới hạn](../g9.8.md#giới-hạn-kế-hoạch-và-review) · [B98.1–5](../g9.8.md#công-việc-theo-luồng) · [CHG-015](../coordination.md#chg-015) · [Nghiệm thu](../g9.8/acceptance.md) · [Sổ nhánh](../status.md#đồng-bộ-review-g98). Đã tách từ `plan/g9.8@a5db713`.

Giữ riêng đường DISTINCT, CTE, scalar cũ, EXISTS và trang ở gốc. Thêm format 8 và kiểm FETCH ở đúng độ sâu. Giao C bảng nguồn theo occurrence, cột xuất và các tham chiếu của từng khối vào **một bảng slot cho toàn câu**. R59 cấp `@floor → $1` ở khối con rồi `@n → $2` ở khối ngoài, kể cả khi đảo khai báo RPC. Kiểm phản ví dụ đặt lại số slot từ đầu khi đổi khối. Chứng minh thứ tự trước và sau khi mở rộng collection. Phân biệt nhãn lặp theo vị trí với tên mơ hồ khi phân giải.

Giao A/D từng nhóm R55–R62 và [T98](../g9.8/tsql.json) kèm lệnh, kiểu, trật tự tham số, SQL PG, giới hạn và phản ví dụ. Kiểm mapping độc lập trước ghép cuối.

## Bàn giao G9.8

**31-12-2026 · Compiler Rust trên `g98/b-compiler@6787b9a`.** Nền `plan/g9.8@a5db7130dcec62b4dd35f54f2ff4a7da55ae93fd`. Nhận [kiểu chung của D](../../crates/posql-core/src/blocks.rs) và các điểm khởi tạo liên crate tại `d3aed8d` trước S0. C kiểm độc lập dưới khóa. A và D đối chiếu kết quả TDS và ứng dụng trên bản ghép.

| Bước | Commit B | Kết quả giao |
|---|---|---|
| B98.1 · S0 | `412b079` | [Catalog v8](../../crates/posql-catalog/src/lab-v8.toml) cùng bảy bảng và bảy FK với v7. Tách miền digest, giữ chính sách prefix, cấm reload chéo phiên bản |
| B98.2 · S1 | `06b67ab` | [Phân giải tên và khóa](../../crates/posql-compiler/src/catalog/resolve/blocks/names.rs) theo từng lần xuất hiện của bảng. R55/56/60 và T98.03/.06 giữ từng vị trí Id, kiểu và cờ NULL sau LEFT |
| B98.3 · S2 | `2c7ecf6` | [Kiểm FETCH](../../crates/posql-compiler/src/catalog.rs) theo độ sâu và vị trí SELECT trong AST. R57 đặt LIMIT trong khối cha. R58 và T98.01 phát `LIMIT $2 OFFSET $1` trước JOIN và kiểm lại thứ tự cha ở ngoài |
| B98.4 · S3 | `8ba2160` | [Khối dẫn xuất](../../crates/posql-compiler/src/catalog/resolve/blocks.rs) chỉ để lộ cột đã xuất. R59 giữ bộ lọc trong nguồn phải và cấp `$1` cho floor, `$2` cho n. T98.04 cấp lần lượt skip, take rồi ngưỡng dù hai khối cùng dùng alias x |
| B98.5 · S4 | `cfb2230` | [Scalar](../../crates/posql-compiler/src/catalog/resolve/blocks/scalar.rs) R62 dùng `$1` cho hằng 1 và `$2` cho n. T98.02 chỉ có một slot TOP. T98.05 dùng LineNo vì OrderId đã cố định trong nhóm. COUNT đứng riêng ở R61 vẫn qua scoped |
| B98.5 · S5 | `6787b9a` | [Biên theo tầng](../../crates/posql-compiler/src/catalog/block_tests/limits.rs) và [sáu cặp truy vấn đúng/sai trên mapping khác](../../crates/posql-compiler/src/catalog/block_tests/mapping.rs). Kiểm cả nút, độ sâu và slot dùng chung giữa các khối |

**Review kế hoạch [a41478b](https://github.com/OrgGem/posql/blob/a41478b32db45c1ea6077f718b04be43f557c55b/REVIEW.md) khớp `a5db713`, góp ý 1.** B đã thêm [một bảng phân tuyến](../../crates/posql-compiler/src/catalog/block_tests/dispatch.rs) tại `6787b9a`. Trong 35 câu, 17 câu cũ giữ đúng đường, SQL PG, metadata và chứng cứ. Có đủ R35–38, COUNT R31/R61, DISTINCT phẳng và bọc, CTE, EXISTS, CASE không FROM, TOP(2) và phép tập hợp. Chín câu mới chỉ qua blocks trên v8. Chín phản ví dụ bị từ chối ở cả hai format. Góp ý 2 thuộc C, kiểm đếm trong cùng phiên.

**Kiểm tại đầu nhánh B.** Đạt 9 test core, 17 test catalog và 159 test compiler. Giữ một phép đo chẩn đoán G5/G8.1 ở trạng thái bỏ qua. Chạy lại từ gốc checkout bằng ba lệnh sau.

```bash
cargo fmt --all -- --check
cargo clippy --offline --locked -p posql-core -p posql-catalog -p posql-compiler --all-targets --all-features -- -D warnings
cargo test --offline --locked -p posql-core -p posql-catalog -p posql-compiler --all-features --quiet
```

Một phép thử Rust riêng gọi `compile_catalog_typed` trên [32 lệnh EF](../g9.8/commands.jsonl) với danh sách tham số đảo chiều và [6 lệnh T98](../g9.8/tsql.json). Cả 38 lệnh trên v8 khớp tên, kiểu, cờ NULL và giá trị từng slot. Trên v7 chỉ bốn R61 dịch được và 34 lỗi khớp đối chứng. [Bộ test Rust](../../crates/posql-compiler/src/catalog/block_tests.rs) kiểm thêm sắp xếp T98.02 theo DeliveredDay cả hai chiều với Id phân xử hòa. Đầu ra SQL dùng `ASC NULLS FIRST` hoặc `DESC NULLS LAST`. Kết quả ở đây chỉ xác minh compiler. Kết quả PG, TLS và đối tượng do từng luồng báo riêng theo [nghiệm thu](../g9.8/acceptance.md).

## Bàn giao G9.7

**Review kế hoạch [ff7e936](https://github.com/OrgGem/posql/blob/ff7e936ad05cda8edc548932297dad68b105b088/REVIEW.md), ý 1 và 3.** [Probe Rust](../g9.7/dispatch.rs) đã chạy trên `226528c` bằng `bash docs/g9.7/dispatch.sh`. CASE/EXISTS không FROM dùng `read` và `relation`, WHERE EXISTS dùng `scoped`, chỉ miền trang ngoài lấy `PageDomain::Exists`. Hai dạng trộn sai bị từ chối. Kiểm đủ 20 slot khác tên khi tám giá trị cuối lặp lại. 12 → 20 là dữ liệu quan sát của EF Core 10.0.6, cần ghi nhận lại sau khi đổi provider.

**Đối chiếu ở S6.** C đã nhận `ffeaa4d` tại `0181637`. Trên bản tích hợp `226528c`, kiểm qua Tedious với CASE và cùng khai báo `@v int` lần lượt nhận 7, NULL và 0. Cột `Band` có thể NULL cả ba lần, giá trị thay đổi đúng. Tất cả 16 lần kiểm trên catalog phụ đã đạt, gồm tra cứu PK ghép và từ chối khi thiếu khóa. Kiểm tiếp ở nhánh B nếu [sổ review](../status.md#đồng-bộ-review-g97) có phản hồi đúng SHA.

**Đã kiểm compiler Rust trên `g97/b-compiler@ffeaa4d` ngày 28-12-2026.** Tách từ [`plan/g9.7@5c7e8be`](https://github.com/OrgGem/posql/commit/5c7e8befebb7f5c84fac0aeda1c601156a644f39), nhận giao diện D `b66ad4a` qua `97cd819`. [Phạm vi](../g9.7.md#giới-hạn-kế-hoạch-và-review) · [ADR 0013](../decisions/0013-g97.md) · [CHG-014](../coordination.md#chg-014) · [Sổ nhánh](../status.md#đồng-bộ-review-g97).

| Bước | Commit B | Chức năng và điểm giao |
|---|---|---|
| B97.1 · S0 | `db55bc7`, `c041c55` | [Format 7](../../crates/posql-catalog/src/lab-v7.toml) giữ bảy bảng. Cột tìm tiền tố cần `prefix = "ordinal"` và chính sách so bằng. A/C kiểm thay đổi quyền, digest và cấm reload đổi chính sách |
| B97.2 · S1 | `7da668a` | [Biểu thức có kiểu](../../crates/posql-compiler/src/catalog/resolve/relational/read/expressions.rs) cho phép hằng int so bằng, IN dương 1–20 và CASE int 1–4 nhánh. R48 giữ thứ tự slot 0, pivot, 1, 2, n |
| B97.3 · S2 | `a524a02` | [Giải mã tiền tố](../../crates/posql-compiler/src/catalog/resolve/relational/read/prefix.rs) theo từng request. R51 giữ phụ thuộc tên dù chỉ trả ID, chứng minh khóa trang cùng C. So giá đúng decimal(12,2) |
| B97.4 · S3 | `1a5e3a3` | [Gốc tồn tại và tra cứu duy nhất](../../crates/posql-compiler/src/catalog/resolve/relational/read/singleton.rs). R46 trả một bit với tên trống. R54 giữ TOP(2), yêu cầu đẳng thức bắt buộc trên từng thành phần PK, C xác minh lại dưới khóa |
| B97.5 · S4–S5 | `58f04c8`, `ad77990` | [Nhóm và đếm](../../crates/posql-compiler/src/catalog/resolve/relational/read/aggregate.rs). R49 cắt sau HAVING và giữ cùng slot khi skip bằng take và trùng tên. R50 đếm cột thật phía phải LEFT. Giữ giới hạn 16 phần tử cho IN trong NOT |

**Sửa metadata CASE sau khi rà soát bản tích hợp `d464ec0`.** Tại `ffeaa4d`, [ReadOp](../../crates/posql-core/src/read.rs) phân biệt `Slot` của tham số RPC có thể NULL và `Literal` của hằng int luôn có giá trị. Cả hai đều được tham số hóa khi gửi PG. Ví dụ `CASE WHEN Id=1 THEN @p WHEN Id=2 THEN 3 ELSE 0 END` trả cột int nullable khi gán 5 hoặc NULL cho `@p`. Nếu tham số chỉ xuất hiện ở WHEN và mọi nhánh trả hằng int, cột vẫn có cờ non-null. A kiểm metadata trên dây, C kiểm từng vai trò trong cùng phiên. Giữ điều kiện riêng của tra cứu duy nhất và cận trang, phải kiểm giá trị trước khi thực thi.

[13 test Rust mới](../../crates/posql-compiler/src/catalog/read_tests.rs) gồm mapping đổi tên logic, vật lý và ID, CASE kết hợp JOIN và IN, prefix gồm Unicode và ký tự đặc biệt, kiểm 32/33 slot, 128/129 nút, 16/17 tầng, 256/257 token, 8.192/8.193 byte, 6/7 nguồn, 8/9 khóa và 32/33 đầu ra. Từ gốc checkout luồng B, cả ba lệnh dưới đạt. Có 8 test core, 16 test catalog, 142 test compiler và một phép đo chẩn đoán G5/G8.1 đặt `#[ignore]` trong bộ mặc định.

```bash
cargo fmt --all -- --check
cargo clippy --offline --locked -p posql-core -p posql-catalog -p posql-compiler --all-targets --all-features -- -D warnings
cargo test --offline --locked -p posql-core -p posql-catalog -p posql-compiler --quiet
```

B đã thử riêng 144 lệnh và tham số từ ứng dụng thử do D thu. Từ S1 đến S4, số ca dịch được trên EF lần lượt 24, 32, 40, 48 trên 48. Dapper và Tedious cùng đạt 28, 36, 44, 48 trên 48. Chỉ bộ [kiểm ứng dụng của D](../g9.7/acceptance.md) chấm hàng, kiểu và luồng TDS. Khi đổi luật, giữ [bộ phân tuyến AST](../../crates/posql-compiler/src/catalog/resolve/relational/read.rs) và bộ xác minh độc lập của C đồng bộ bằng cùng mẫu phản ví dụ. Cần thêm quyết định về LIKE tùy ý, OPENJSON, miền số và collation trước khi mở rộng. Hoãn PERF-08 và 207 đường, staging mở 0/11.

**Review.** [Báo cáo `53272466`](https://github.com/OrgGem/posql/blob/532724667f5f71b8d4fb386e295df73fbe913be2/REVIEW.md) khớp G9.6 `9cf5df1`, xác nhận ba góp ý cũ đã xử lý. Lúc kiểm 12:58 UTC, GitHub có kế hoạch G9.7 và chưa có báo cáo cho kế hoạch hoặc nhánh B. D kiểm lại trước ghép và bàn giao.

## Bàn giao G9.6

**Kết quả B trên bản ghép `b33ee2c` ngày 28-12-2026.** Từ `88b0e7e`, 129 test compiler và 15 test catalog đạt, gồm các biên tám và chín khóa. Qua TDS đạt 516 lượt đọc và 16 CTE với tên gốc và tên vật lý mới. R38 giữ bội số khi dùng chung tham số, R40 giữ đúng NULL và cả hai dạng DISTINCT, R41 chỉ cắt ngoài. D lưu `matrix96.json`, `renamed96.json` và `map96.json` ở `docs/evidence/g9/b33ee2c/g9.6/` trên nhánh tích hợp. Với R36, B tiếp tục đối chiếu SQL và slot của S2 với S6 cùng C trước khi đề xuất tối ưu. Không mở thêm cú pháp dựa vào chỉ số tải.

**Review mã ngày 28-12-2026.** [Báo cáo `4d653a82`](https://github.com/OrgGem/posql/blob/4d653a82657e41eb0d630b99244757548792fe0c/REVIEW.md) khớp `g96/b-compiler@82e2762d`. Đã xử lý ba góp ý và đối chiếu quy tắc JOIN với luồng C. Không mở rộng cú pháp.

- [Kiểm kiểu số nguyên](../../crates/posql-compiler/src/catalog/resolve/relational/page.rs) chỉ chạy trên cây WHERE và ON sau khi [bộ phân giải](../../crates/posql-compiler/src/catalog/resolve/typed.rs) đã tính ngân sách biểu thức. Giữ cận 16 tầng và 128 nút nếu thêm nơi gọi. [Các ca biên](../../crates/posql-compiler/src/catalog/paging_tests/limits.rs) kiểm cả nút dùng chung slot.
- [Bước hạ DISTINCT](../../crates/posql-compiler/src/catalog/resolve/relational/derived.rs) phải chứng minh lớp bọc giữ từng cột và vị trí. Sau đó B và C đều phải kiểm khóa trên tuple đã phân giải, kể cả khi có cờ `wrapper`. Khi thay luật lan truyền đẳng thức INNER, đối chiếu `prove_join` ở B với `verify_keys` trong `posql-postgres/src/catalog/paging.rs` ở C. Giữ hai phép kiểm độc lập theo [ADR 0012](../decisions/0012-g96.md).
- [Catalog thử có chín cột int bổ sung](../../crates/posql-compiler/src/catalog/paging_tests/mapping.rs) đã có ca GROUP BY ẩn cả tám khóa. B bổ sung DISTINCT phẳng và bọc. Cả ba dạng nhận tám khóa, từ chối chín. Với từng kế hoạch hợp lệ, test thêm riêng khóa thứ chín vào `PageSpec.order` trong khi giữ nguyên nhóm và phép chiếu để tách giới hạn sắp xếp.

**Đã kiểm hai crate Rust trên `g96/b-compiler@bfc4999`**. Nền `plan/g9.6@1d0960a`, nhận core từ D tại `a509cda3`. [Giới hạn](../g9.6.md#giới-hạn-kế-hoạch-và-review) · [ADR 0012](../decisions/0012-g96.md) · [Sổ nhánh và review](../status.md#đồng-bộ-review-g96). Bàn giao từng bước cho D ghép và đo [BENCH-96](../g9.6/performance.md). Kết quả ở đây chỉ xác minh biên dịch và catalog. D quản lý bằng chứng TDS, PG, tải và review của bản ghép.

| Việc và commit nguồn | Đầu ra và cách kiểm | Bên nhận |
|---|---|---|
| B96.1 · S0 · `775532c7` | [lab-v6.toml](../../crates/posql-catalog/src/lab-v6.toml) có SHA-256 `741de4c6802e215f5f97550ce5980218d4a7f420e16f306fb3f355729635c48c`. Giữ bảy bảng, bảy FK và các ID của v5, tách miền băm, từ chối đổi format khi nạp lại. Chưa mở trang mới ở bước này | A mở cấu hình, C xác nhận schema, D đối chiếu lệnh cũ |
| B96.2 · S1 · `fb1119a4` | [TOP và OFFSET/FETCH](../../crates/posql-compiler/src/catalog/resolve/paging.rs). [Chứng minh khóa](../../crates/posql-compiler/src/catalog/resolve/relational/page.rs) cho INNER qua đẳng thức FK bắt buộc trong ON. R35, R42 và O42 cần cả mã đơn và số dòng | C kiểm từng thành phần PK theo occurrence. D đối chiếu trang tiếp theo với O42 |
| B96.3 · S2 · `380cb755` | R36–R38 dùng lại luật cột bù NULL. LEFT không hợp nhất khóa. Hai lần dùng Orders đòi hai ID occurrence khác nhau. R38 giữ thêm mã thanh toán | A kiểm nullable. C kiểm OID và khóa vật lý khi bảng lặp |
| B96.4 · S3 · `cc33c199` | R39 cắt sau GROUP và HAVING, lưu cả khóa nhóm ẩn. R40 chỉ [hạ lớp bọc](../../crates/posql-compiler/src/catalog/resolve/relational/derived.rs) khi từng cột giữ nguyên tên và vị trí, chỉ xuất một lần. DISTINCT trực tiếp và dạng bọc phát cùng SQL nhưng khác cờ `wrapper` | C kiểm `PageDomain` và cache. D so hai dạng SELECT |
| B96.4 · S4 · `3710ec4a` | [R41](../../crates/posql-compiler/src/catalog/resolve/scoped/page.rs) chỉ mở đúng một EXISTS hoặc NOT EXISTS tương quan trực tiếp, đủ PK ngoài. Hằng `1` ở con vẫn chiếm slot. Cấm trang ở SELECT con | C kiểm cạnh và quyền nguồn, D đối chiếu lệnh EF |
| B96.5 · S5 · `e6ad4706` và `89aacd83` | [Test phân trang](../../crates/posql-compiler/src/catalog/paging_tests.rs), gồm [biên](../../crates/posql-compiler/src/catalog/paging_tests/limits.rs), [đổi ánh xạ](../../crates/posql-compiler/src/catalog/paging_tests/mapping.rs) và ba ca review. Đã thử tám lệnh EF với alias khác, toàn bộ tên vật lý cần trích dẫn, sau đó đổi cả ID | A và D kiểm lỗi 50001 trước PG. C kiểm độc lập dưới khóa |

**Chữ ký B giao A, C và D.** Thứ tự slot theo lần dùng đầu trong [SQL của EF](../g9.6/linq.md), kể cả khi đảo danh sách RPC. `QueryPlan.params` rỗng, `CatalogPlan.params` mang int theo thứ tự dưới đây. `PageOrder.field` đánh số occurrence từ 0, cột theo ID catalog. PostgreSQL chỉ dùng một LIMIT ở gốc. Lệnh không yêu cầu trang trên đường quan hệ hoặc scoped giữ `LIMIT 1001`. Trang một bảng cũ vẫn dùng hợp đồng cũ và `page = None`.

| Lệnh | Các slot đầu vào | Đuôi SQL |
|---|---|---|
| R35 | `@p, @n` | `LIMIT $1` |
| R36, R39 | `@n, @p, @p2` | `LIMIT $3 OFFSET $2` |
| R36.02, R39.02 | `@n, @p` | `LIMIT $2 OFFSET $2` |
| R37, R38, R40 | `@p, @p1` | `LIMIT $2 OFFSET $1` |
| R37.02, R38.02 | `@p` | `LIMIT $1 OFFSET $1` |
| R41 | Con giữ `1, @n`, gốc giữ `@p, @p2` | `LIMIT $4 OFFSET $3` |
| R42 | `@p, @afterId, @afterLine` | `LIMIT $1`, cả hai phép so mã đơn dùng `$2` |

**Đối chiếu review kế hoạch.** Dấu `posql-review` của [`review/plan/g9.6@d1343dd`](https://github.com/OrgGem/posql/blob/d1343ddfa544ddf52cc9d99deff4a440c08aef57/REVIEW.md) khớp `source-branch=plan/g9.6` và `reviewed-commit=1d0960a8a1c7b46ebe9cd384ac40d95611b6e038`. B đã kiểm [ba test riêng](../../crates/posql-compiler/src/catalog/paging_tests/dispatch.rs) cho ba góp ý tại `89aacd83`. Báo cáo này đánh giá kế hoạch, review nhánh code được theo dõi riêng.

1. **WRAP-96** kiểm CTE, EXISTS và bảng dẫn xuất cùng có dấu `(SELECT`. Chỉ nguồn bảng dẫn xuất đi qua bước kiểm lớp bọc. CTE và EXISTS không trang giữ nguyên kế hoạch scoped v5. Lớp bọc bỏ cột bị từ chối ngay với `Unsupported SELECT feature`, cùng lỗi với v5. Không thử lại bằng bộ phân giải khác.
2. **R40 viết tay cho Dapper và Tedious** dùng `SELECT DISTINCT t.PreviousOrderId FROM dbo.Orders AS t ORDER BY t.PreviousOrderId OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY`. Truyền hai tham số int riêng kể cả khi bằng nhau. Tedious kiểm thêm lớp bọc EF trong W40 ngoài ma trận. Có thể đổi alias nguồn ở mỗi tầng. Thêm cột trong mà không chiếu ra hoặc đổi nhãn cột làm mất tính đồng nhất và bị từ chối.
3. **SCOPE-96** dùng R30 có hai tầng EXISTS tương quan. Cả v5 và v6 giữ ba scope khi không trang. Thêm TOP hoặc OFFSET/FETCH ở gốc phải trả đúng `Unsupported SELECT feature`. [Dịch vụ](../../crates/posql-server/src/main.rs) chuyển lỗi biên dịch này thành 50001 trước khi gọi PG. R41 có đúng một tầng nên đủ điều kiện kiểm khóa để phân trang trên v6.

**Chạy lại sau review.** Tại `bfc4999`, fmt và Clippy đạt. Cả cấu hình mặc định và cấu hình bật mọi tính năng đều đạt 15 test catalog cùng 129 test compiler, trong đó có 23 test phân trang. So với `82e2762d`, B chỉ thay đổi test và chú thích trong mã Rust. Phép đo riêng `measure_compile` G5/G8.1 được đánh dấu `ignored`. Giữ PERF-08 và 207 đường hoãn. Staging mở 0/11.

```bash
cargo fmt -p posql-catalog -p posql-compiler --check
cargo clippy --locked --offline -p posql-catalog -p posql-compiler --all-targets --all-features -- -D warnings
cargo test --locked --offline -p posql-catalog -p posql-compiler
cargo test --locked --offline -p posql-catalog -p posql-compiler --all-features
```

## Bàn giao G9.5

**[Chức năng S6 đạt trong lab](../g9.5/results.md) tại `g95/integration@7aa2d04`.** Nhánh `g95/b-compiler@6b69389`. Format 5 đạt 420/420 ca đọc và 16/16 lần CTE. Cùng binary đọc được 396 ca với sáu bảng trước khi thêm Shipments bằng cấu hình. Trên format 4 đã thêm bảng, cả 96 ca mới và 16 lần CTE đều bị từ chối với 50001.

**[BENCH-95 chưa nghiệm thu](../g9.5/comparisons.md).** B giữ các ca kiểm phạm vi tên, NULL trong NOT IN và thứ tự bind. Khi D báo mã chậm, B đo riêng thời gian phân giải và phát SQL, chuyển câu SQL lab cùng kiểu bind cho C đối chiếu kế hoạch PostgreSQL. Tiếp tục hoãn 207 đường PERF-08. Staging mở 0/11.

[Giới hạn](../g9.5.md#giới-hạn-kế-hoạch-và-review) · [ADR 0011](../decisions/0011-g95.md) · [Chuyển bước](../g9.5.md#trình-tự-ghép) · [Sổ review](../status.md#đồng-bộ-review-g95).

**Kiểm riêng trước khi ghép.** B dùng giao diện [CHG-012](../coordination.md#chg-012) tại `e4ff764` cho hai crate Rust.

| Mã việc và commit | Kết quả tại B | Đầu ra cho các luồng |
|---|---|---|
| B95.1 · S0 · `81b3856` | [Catalog format 5](../../crates/posql-catalog/src/lab-v5.toml) có 7 bảng và 7 cạnh FK. Đã kiểm cả cấu hình 6 bảng, ID trùng, FK sai nguồn hay đích, thêm bảng phải khởi động lại, digest riêng và các đường đọc phẳng | D dùng SHA-256 tệp `b2388ee20327d9ae74af1f2f77842719193b5a9e99e566bdbfd00beb7a1abe98`. C kiểm PK, FK, quyền và OID trên PG |
| B95.2 · S1 · `60f2ebd` | [Phân giải](../../crates/posql-compiler/src/catalog/resolve/scoped.rs) và [điều kiện](../../crates/posql-compiler/src/catalog/resolve/scoped/condition.rs) của R27–R30. Mỗi SELECT thấy một nguồn. Chỉ cho phép tham chiếu ra ngoài qua đẳng thức FK đã duyệt với cha trực tiếp. IN và NOT IN giữ NULL. Mỗi `SELECT 1` trong EXISTS dùng một slot int4 riêng | A nhận schema gốc, C nhận input cục bộ và hai đầu cạnh. D kiểm alias che khuất, hai nhánh cùng tên cục bộ, lỗi 50001 trước PG và NOT IN trên Payments |
| B95.3 · S2–S3 · `48e54ec`, `2b2b0ae` | [Phát SQL](../../crates/posql-compiler/src/catalog/resolve/scoped/emit.rs) cho scalar trực tiếp, COUNT(*) ép int4 và MAX(int). [Chuỗi CTE](../../crates/posql-compiler/src/catalog/resolve/scoped/cte.rs) chỉ đọc định nghĩa ngay trước, truyền kiểu và NULL theo ordinal. Từ chối tự tham chiếu, tên hoặc cột trùng, DML và trộn với subquery | A công bố nullable cho scalar, COUNT và MAX. C đối chiếu kiểu trả về, lỗi PG `21000` với scalar nhiều hàng, ánh xạ 50002. D kiểm T1, T2 qua RPC và SQLBatch |
| B95.4 · S4–S5 · `ff95d5b`, `8f65a17` | [Ca kiểm Rust](../../crates/posql-compiler/src/catalog/scoped_tests.rs) thử R33–R34 và JOIN phẳng hai chiều khi đổi ID 70 sang 81, thay tên logic, trích dẫn tên vật lý có dấu chấm, khoảng trắng và dấu nháy. Quyền nối phụ thuộc cạnh trong TOML. Kiểm cả cận và vượt ngân sách | D dùng cùng binary cho hai cấu hình. Khi thiếu bảng hoặc thiếu cạnh, dừng ở compiler. C kiểm nguồn vật lý kể cả cột chỉ dùng để lọc và bảng không tạo hàng |
| B95.5 · BENCH-95 · `43c0ed3` | [Chẩn đoán](../../crates/posql-compiler/src/catalog/profile.rs) chỉ bật với `POSQL_PROFILE=1`. Sự kiện `profile=compiler` giữ thời gian parse, phân giải, phát SQL, số nút sau chuẩn hóa, số nguồn vật lý và số slot. Chỉ dạng lồng hoặc CTE thêm `scopes` và `slot_types` theo vị trí. Không ghi lệnh, giá trị hay tên client | D tắt chẩn đoán khi đo tải. Nếu cần phân tích, dùng một phiên và một yêu cầu tại mỗi thời điểm. C dùng SQL sinh từ dữ liệu tổng hợp khi đối chiếu kế hoạch PG |

**Hợp đồng đầu ra.** [ScopedPlan](../../crates/posql-core/src/scoped.rs) lưu SELECT theo thứ tự gốc trước con cho truy vấn lồng và thứ tự định nghĩa trước gốc cho CTE. Số thứ tự nguồn, scope và cột bắt đầu từ 0. Slot bắt đầu từ 1, theo lần xuất hiện đầu tiên trên toàn lệnh. R30 dùng ba nguồn, ba SELECT và ba slot theo thứ tự `1, 1, @n`. T2 dùng một nguồn vật lý, ba SELECT và một slot `@n`. Bảng vật lý dùng `ONLY`. CTE dùng tên nội bộ theo ordinal. `LIMIT 1001` chỉ đặt ở gốc. Các cột và bind trong dạng mới chỉ nhận int. Lệnh phẳng dùng lại ngữ pháp G9.4.

**Biên đã kiểm.** Sáu SELECT, sáu lần xuất hiện bảng, hai cạnh lồng và hai định nghĩa CTE. Kiểm 32/33 cột, 8/9 khóa sắp xếp, 32/33 slot, 128/129 nút, độ sâu biểu thức 16/17, 256/257 token và 8.192/8.193 byte. Ca 128 nút có 32 phép so sánh phân bổ qua hai CTE và gốc. Thêm một khóa sắp xếp phải bị chặn. Khi nhiều giới hạn trùng nhau, kiểm riêng bộ đếm, bộ chia slot và tokenizer.

**Kiểm tại `43c0ed3`.** Đạt 14 test catalog và 105 test compiler ở cả cấu hình mặc định và `--all-features`. Đạt `cargo fmt --check` và Clippy với `--all-features --all-targets -- -D warnings` cho hai crate. [Định danh chuẩn](../../crates/posql-catalog/src/tests.rs) khóa digest v5 `771ec7e6aed3c6c7034fd2df89c2977db7d305a100487155fd0f914f71af0184` cùng bốn digest cũ. Một phép đo cũ `tests::measure_compile` được đánh dấu ignored, D chạy riêng trong hồi quy.

**Đối chứng compiler.** [Preflight](../g9.5/acceptance.md#kiểm-tra-trước-khi-viết-gateway) đọc đủ 10 câu và từ chối 10/10 trên v4 có thêm bảng 70. Với v5, bật chẩn đoán trên bản dev, đọc trực tiếp [R27–R34](../g9.5/linq.md) và [T1/T2](../g9.5/cte.sql), mỗi câu một lần với `@n=104`. Đã nhận 10/10 sự kiện và kiểm hình dạng cây. Theo thứ tự này, số nút sau chuẩn hóa là `11, 11, 9, 17, 10, 10, 11, 11, 10, 13`. Các slot đều int4. Test `emitted_pg_is_stable_for_each_bench95_shape` so từng byte SQL sinh cho R30, R34 và T2 khi đổi alias hoặc giá trị bind. Dùng các con số này để kiểm cấu trúc trước đo. Chỉ đánh giá tốc độ bằng lượt Release độc lập của D.

## Bàn giao G9.4

**Bản ghép `4183949`.** [Chức năng đạt trong lab, BENCH-94 còn mở](../g9.4/results.md). Giữ nguyên hình dạng và chữ ký bind khi đối chiếu kế hoạch generic của R16, R17. Chưa mở cú pháp mới từ dữ liệu đo.

**26-12-2026 · Đã kiểm riêng trên `g94/b-compiler` tại `b97d787`.** Nền [`plan/g9.4`](../g9.4.md#giới-hạn-kế-hoạch-và-review) tại `d29c78c`, giao diện [CHG-011](../coordination.md#chg-011) tại `5c8283f`. B giao mã và test để D ghép trên `g94/integration`. Kết quả PostgreSQL, ma trận ba client, image và [BENCH-94](../g9.4/performance.md) thuộc hồ sơ [nghiệm thu bản ghép](../g9.4/acceptance.md).

| Việc | Đã kiểm tại B | Bàn giao |
|---|---|---|
| B94.1 · S0 · MAP-94 · `79aa685` | [lab-v4.toml](../../crates/posql-catalog/src/lab-v4.toml) có 6 bảng và 6 cạnh FK có hướng. ID toàn cục, PK ghép theo thứ tự và tự nối qua hai cột khác nhau. Digest của ba format cũ giữ nguyên. Đổi đồ thị, PK, đích vật lý hoặc format phải khởi động lại | C đối chiếu từng PK, FK và quyền trên PG. D dùng digest `5b6ee2f2c9e3ba17523392021add7420b7bef11e8c9f1d91843dd4c983ca4fe4` cho mẫu gốc. B đã thử tên vật lý có dấu chấm và khoảng trắng |
| B94.2 · S1 · R15–R18 · `44fac47` | [Phạm vi tên](../../crates/posql-compiler/src/catalog/resolve/relational/sources.rs) đánh số từng lần xuất hiện từ 0. Mỗi ON chỉ nhìn thấy nguồn tới cạnh đang xét. Phải có đẳng thức FK bắt buộc, kể cả khi viết đảo vế. FULL chỉ nhận đẳng thức này. RIGHT bù NULL cho toàn cây bên trái | A nhận kiểu và cờ NULL trước hàng đầu tiên. C nhận SQL dùng ONLY trên từng nguồn và phụ thuộc theo cặp lần xuất hiện, ID cột. D kiểm riêng ON so với WHERE và thứ tự NULL |
| B94.3 · S2–S3 · R19–R22 · `1e01b34`, `bb30845` | [Nhóm và tổng hợp](../../crates/posql-compiler/src/catalog/resolve/relational/group.rs), [HAVING](../../crates/posql-compiler/src/catalog/resolve/relational/having.rs) và DISTINCT. Kiểm khóa trong CASE, COALESCE và ORDER BY. AVG kiểm miền tổng trước phép chia, chia nguyên về 0 hoặc làm tròn decimal một lần theo [ADR 0010](../decisions/0010-g94.md#kiểu-tổng-hợp) | R19 dùng ba slot theo thứ tự 0 int, 0.0 decimal(38,2), @n int. A nhận hai tổng luôn có giá trị. R21 trả decimal(38,6) nullable. C và D kiểm nguồn rỗng, tràn, hai dấu và điểm giữa trên PG |
| B94.4 · S4 · R23–R26 · `67324f2` | [Hai SELECT phẳng](../../crates/posql-compiler/src/catalog/resolve/relational/set.rs) dùng phạm vi tên riêng và một bảng slot. Chỉ mở rộng số nguyên an toàn trước phép tập hợp. Dùng nhãn trái, một ORDER BY cuối theo nhãn và LIMIT 1001 duy nhất ở gốc | A nhận một schema. UNION và UNION ALL lấy hợp cờ NULL, EXCEPT và INTERSECT giữ cờ trái. C kiểm cả hai nguồn dù một nhánh rỗng. D kiểm đa tập và một slot @n dùng hai lần |
| B94.5 · BENCH-94 · `f99438c` | [Chẩn đoán](../../crates/posql-compiler/src/catalog/profile.rs) chỉ bật khi `POSQL_PROFILE=1` ở format 3 hoặc 4. Mỗi SELECT biên dịch thành công phát một sự kiện `profile=compiler` với `parse_us`, `resolve_us`, `emit_us`, `nodes` sau chuẩn hóa, `sources` tính cả lần lặp và `slots`. Không ghi SQL hay giá trị | D chạy riêng một phiên, tuần tự từng yêu cầu để đối chiếu với `profile=compile` của server. Sự kiện compiler không có khóa phiên. Tắt chẩn đoán khi so tốc độ. Số đếm và thời gian này không thay thế lượt đo đầy đủ |

**Kiểm giới hạn tại `b97d787`.** [Test Rust](../../crates/posql-compiler/src/catalog/relational_tests.rs) bao phủ SQL của [EF Core R15–R26](../g9.4/linq.md), 6/7 nguồn, 8/9 khóa nhóm hoặc sắp xếp, 32/33 cột, 16/17 mục IN, 32/33 bind, 128/129 nút chia giữa hai nhánh trước và sau khi thêm cast, độ sâu 16/17, 256/257 token và 8.192/8.193 byte. HAVING chấp nhận −2147483648 và từ chối −2147483649. Giữ ca R09 `Updated<@before` và kiểm bảy cách viết phép so sánh sát tham số. A cần giữ lỗi 50001 trước PG cho câu bị từ chối, lỗi 50002 cho kết quả vượt trần.

**Kiểm lại tại gốc repo.** `cargo fmt -p posql-catalog -p posql-compiler --check`, `cargo clippy --locked -p posql-catalog -p posql-compiler --all-features --all-targets -- -D warnings` và `cargo test --locked -p posql-catalog -p posql-compiler` đều đạt. Có 13 test catalog và 86 test compiler đạt. Một phép đo G5/G8.1 `tests::measure_compile` được đánh dấu ignored. Theo dõi [tiến độ bản ghép](../status.md#bàn-giao-g94) và chỉ đọc [nhánh review](../branch-review.md). PERF-08 tiếp tục hoãn, staging vẫn mở.

## Bàn giao G9.3

**[Bản ghép `b439cd3`](../g9.3/results.md).** D xác nhận cả [ma trận chuẩn](../evidence/g9/b439cd3/g9.3/matrix.json) và [ánh xạ khác](../evidence/g9/b439cd3/g9.3/alternate.json) đều đạt 180 ca. Khi mở rộng JOIN cần giữ ID phụ thuộc trên mọi bảng và cờ NULL sau phép nối.

**26-12-2026 · Đã kiểm riêng trên `g93/b-compiler` tại `a9a7993`.** Nền [`plan/g9.3`](../g9.3.md#giới-hạn-kế-hoạch-và-review) tại `ef93624`, giao diện [CHG-010](../coordination.md#chg-010) tại `2d7ba6d`. B giao mã nguồn và test cho D ghép trên `g93/integration`. [Nghiệm thu ba client](../g9.3/acceptance.md) và kết quả PostgreSQL thật do D tổng hợp riêng trên SHA bản ghép.

| Việc | Kết quả tại B | Bàn giao |
|---|---|---|
| B93.1 · MAP-93 | [Kiểu TOML](../../crates/posql-catalog/src/types.rs), [catalog](../../crates/posql-catalog/src/lib.rs) và [nạp lại](../../crates/posql-catalog/src/reload.rs) hỗ trợ format 3. Đổi n, p, s, kiểu, chính sách, đích vật lý hoặc format khi nạp lại đều bị chặn. Hai digest cũ giữ nguyên | A kiểm phiên theo format. C xác minh kiểu và miền vật lý, kể cả cột chỉ dùng để lọc. D dùng [lab-v3.toml](../../crates/posql-catalog/src/lab-v3.toml), digest chuẩn `deae048b22ac61e25db87b5405949862d4c6c1f40ef24ba55316758b344632bb` |
| B93.2 · EXPR-93 | [Phân giải](../../crates/posql-compiler/src/catalog/resolve/typed.rs) và [cây biểu thức](../../crates/posql-compiler/src/catalog/expr.rs) cho phép AND, OR, NOT, IN, BETWEEN, kiểm NULL, CASE một WHEN, COALESCE, ISNULL, CAST, CONVERT, cộng và trừ số nguyên theo [ADR 0009](../decisions/0009-g93.md). Giữ nguyên phép JOIN của R06 | A nhận tên, kiểu và nullable trước khi có hàng. C nhận ép kiểu tường minh. D kiểm trên PG ba giá trị logic, hai cách đặt ngoặc, ca `NOT IN (1, NULL)`, chính xác và tràn số |
| B93.3 · R07–R14 | [Bộ phát SQL](../../crates/posql-compiler/src/catalog.rs) chỉ dùng phép được duyệt, placeholder có kiểu và tên vật lý đã trích dẫn. Tám lệnh Dapper và [tám lệnh EF](../g9.3/linq.md) cho cùng kế hoạch với đầu vào tương ứng. Lần ghép đầu phát hiện sqlparser 0.64 hiểu `Updated<@before` ở R09 như toán tử PG. B sửa tại `1ddf528`, giới hạn ở hai token liền kề trong format 3, kiểm lại cả dạng sai | C nhận `dependencies` theo cặp thứ tự bảng và ID cột, cả ở ON, WHERE, ORDER BY. `Computed` ghi phép ngoài cùng, cột và slot riêng cho từng biểu thức. Slot bắt đầu từ 1, dùng lại theo tên. Ở R10, `@fallback` đứng trước `@guid`. Ở R12, `Quantity` vẫn nullable ngay cả khi lần bind đầu có giá trị |
| B93.4 · LIMIT-93 | [Test Rust](../../crates/posql-compiler/src/catalog/typed_tests.rs) kiểm 16/17 mục IN, 32/33 bind, 32/33 cột, độ sâu 16/17 và 128/129 nút trước lẫn sau khi thêm phép ép, đổi tên vật lý, cột thiếu, trùng nhãn, OPENJSON và cú pháp chưa duyệt | A ánh xạ lỗi trước PG sang 50001. Chỉ gọi `catalog_nocount` cho SQLBatch format 3 độc lập. D kiểm phiên sau lỗi, metadata rỗng, hồi quy và đổi tên TOML trên cùng binary |

**Chính sách độ dài.** Trên format 3, `legacy_nvarchar = true` chỉ hợp lệ cho cặp varchar(50) và nvarchar(50). Hai cột chuyển từ cấu hình mẫu cũ dùng cờ này để giữ chính sách G9.2, chỉ chiếu hoặc lọc theo chính sách đã công bố. Cột mới bỏ cờ, kể cả n = 50. C yêu cầu CHECK số đơn vị UTF-16 cho mọi cột NVARCHAR mới. Không dùng cờ để tránh kiểm dữ liệu mới. Cờ phân biệt trong digest và không đổi được khi reload.

**Giới hạn.** Biểu thức mới áp dụng cho một bảng. Hằng số nguyên phải trong miền int. Dùng bind đã khai báo cho bigint ngoài miền đó, decimal, ngày, GUID và nhị phân. Khi kiểm làm tròn, truyền decimal(5,3) rồi dùng `CAST(@p AS decimal(3,2))`. Chuỗi chỉ so bằng với tham số trên cột đã duyệt. Không mở phép toán float, decimal hoặc chuyển kiểu có thể mất dữ liệu ngoài CAST decimal đã ghi. Không chuyển SQL trực tiếp cho PG.

**Đối chiếu review.** Báo cáo [`aef9001`](https://github.com/OrgGem/posql/blob/aef9001bd0c93de75e6ce5decf006893d28e47d7/REVIEW.md) khớp `g92/b-compiler@aaaf091`, không có điểm chặn. B giữ `rename_from` là chỉ dẫn chuyển đổi, không đưa vào digest. Lịch sử tối đa 16.384 tên đã bỏ chỉ tồn tại trong tiến trình. D phải đối chiếu lịch sử Git của cấu hình trước khi khởi động lại. Các phép kiểm [nạp lại](../../crates/posql-catalog/src/tests.rs) và đối chiếu digest chạy cùng các ca mới. Quyết định này không thay thế review cho SHA G9.3.

**Kiểm lại tại B** bằng các lệnh sau. Catalog đạt 12/12, compiler đạt 64 test thường. Lệnh mặc định bỏ qua một phép đo `measure_compile` của G5/G8.1. Không tính thử nghiệm hiệu năng vào nghiệm thu chức năng. Hoãn PERF-08, staging mở 0/11.

```sh
cargo fmt -p posql-catalog -p posql-compiler --check
cargo test --locked -p posql-catalog -p posql-compiler
cargo clippy --locked -p posql-catalog -p posql-compiler --all-targets -- -D warnings
```

## Bàn giao G9.2

**[D xác nhận bản ghép `addb279`](../g9.2/results.md).** R04–R06 đạt 54/54 biến thể mới. Giữ [ca âm và giới hạn](../../crates/posql-compiler/src/catalog/tests.rs) khi mở kiểu tiếp theo, kể cả từ chối bộ lọc JOIN chỉ so hai hằng hoặc hai tham số.

**[Kế hoạch bốn luồng](../g9.2.md) · Đã triển khai và kiểm riêng luồng B ngày 26-12-2026.** B giao A, C và D [cấu hình format 2](../../crates/posql-catalog/src/lab-v2.toml) cùng bộ phân giải Rust. Digest chuẩn của snapshot là `ffa9e000efb0a58b1ee9099fcda1bfb3ab424b20184f8564590b5117fb400eb4`. Digest này được tính trên cấu trúc đã chuẩn hóa, còn manifest của D băm trực tiếp nội dung tệp. Mốc đối chiếu là [G9.1](../g9/results.md). Giữ hai hồ sơ cũ, các giới hạn tài nguyên và tập từ chối ngoài phạm vi. PERF-08 tiếp tục hoãn. Staging mở 0/11.

### B92.1 · Kiểu dữ liệu và nguồn kết quả

- D cung cấp `BindValue::Int(Option<i32>)` và `BindValue::NVarChar { units, value: Option<String> }` trong [posql-core](../../crates/posql-core/src/lib.rs). A giao tên tham số, độ dài khai báo theo đơn vị UTF-16 và giá trị đã giải mã, kể cả NULL có kiểu. D giao lệnh thực từ EF Core, Dapper và Tedious trên fixture tổng hợp.
- A gọi `compile_catalog_typed` cho format 2. Kết quả chứa `QueryPlan.catalog = Some(...)` với epoch, JOIN tùy chọn, bind có kiểu và nguồn từng cột. Danh sách `QueryPlan.params` để trống. Format 1 giữ `compile_catalog` và danh sách bind int cũ.
- B điều chỉnh `Bindings` và `Scope` trong [resolve.rs](../../crates/posql-compiler/src/catalog/resolve.rs) cùng `ResolvedPlan` trong [catalog.rs](../../crates/posql-compiler/src/catalog.rs). Gán vị trí bind theo lần đầu xuất hiện trong T-SQL. Tham số lặp giữ nguyên vị trí và kiểu. Giữ các nguồn theo thứ tự xuất hiện để phân biệt trái, phải. C lập thứ tự khóa riêng theo tên vật lý.
- **Bàn giao.** A nhận nhãn, kiểu và cờ NULL theo vị trí đầu ra. C nhận thứ tự và kiểu bind, ID nguồn, ID cột gốc hoặc dấu hiệu kết quả tính toán. D nhận mẫu kế hoạch của R01–R03 và ca trộn int với chuỗi, đổi thứ tự khai báo, khai báo thiếu, thừa, trùng hoặc dùng chuỗi làm số lượng TOP. Sai phạm vi phải dừng trước PG.

### B92.2 · R04 và chính sách chuỗi

- B đã thêm `text_ops = "eq_cs_as_space"` cho cột văn bản được duyệt trong [posql-catalog](../../crates/posql-catalog/src/lib.rs). Khai báo chính sách mới ở cấu hình khởi động G9.2 format 2 và đưa vào mã băm chuẩn. Giữ `project` chỉ cho phép chiếu cột. D giữ riêng cấu hình G9.1 để đối chiếu.
- Với cột được phép, nhận `=` với bind `nvarchar(n)` có `1 ≤ n ≤ 4000` và `IS [NOT] NULL`. Kiểm cả độ dài giá trị theo UTF-16. Không ép bind về độ dài cột gây cắt chuỗi. B phát `pg_catalog.rtrim(…::text, ' ') COLLATE pg_catalog."C"` trên cả hai vế của phép bằng. Chỉ bỏ U+0020 ở cuối khi so sánh. Giữ dữ liệu chiếu nguyên gốc, phân biệt hoa thường, dấu, dạng Unicode và khoảng trắng khác. Chưa mở LIKE, so thứ tự hoặc sắp xếp chuỗi.
- **Bàn giao.** A và C nhận ví dụ NULL có kiểu, chuỗi rỗng, độ dài sát biên và vượt biên. D kiểm `Name = @name` với bind NULL không khớp hàng nào, còn `Name IS NULL` lấy đúng hàng NULL. Đối chiếu SQL thật khi LINQ tự đổi dạng lọc. Kiểm thêm `Huế`, `HUẾ`, `Hue`, dấu cách cuối, tab, ký tự ngoài BMP và cột chỉ có quyền chiếu.

### B92.3 · R05 đếm hàng và R06 nối hai bảng

Khai báo quan hệ tại lúc khởi động bằng `[[joins]]`, với `from = [10, 103]` chỉ `Customers.RegionId` và `to = [20, 201]` chỉ `Regions.Id`. Mỗi cặp gồm ID bảng và ID cột. B kiểm ID, kiểu và khóa đích theo catalog, đưa quan hệ vào mã băm chuẩn. C xác minh FK trên PostgreSQL. Không suy diễn quan hệ từ tên cột.

| Ca | Phân giải và phát SQL | Bàn giao và điều kiện dừng |
|---|---|---|
| R05 | Nhận duy nhất `COUNT(*)` trên một bảng, có hoặc không có WHERE hợp lệ, gồm lọc theo RegionId. Phát `count(*)::integer`. Không đặt giới hạn 1.001 trên đầu vào phép đếm | A nhận một cột int có cờ nullable, nhãn rỗng khi thiếu bí danh. C nhận nguồn đầu ra tính toán, kiểm tràn và báo 50002. D kiểm tập rỗng trả một hàng giá trị 0, nhiều hơn 1.000 hàng, nhãn, kiểu và lỗi tràn. Chặn COUNT(cột), DISTINCT, GROUP BY và phép chiếu trộn |
| R06 | Nhận một INNER JOIN hoặc LEFT JOIN giữa hai bảng khác nhau có bí danh riêng. ON chỉ so bằng một cặp cột int theo quan hệ FK → PK đã duyệt và được C xác minh. Kiểm quyền trên cả ON, ORDER BY và các cột chiếu trực tiếp. Giữ đúng phía của JOIN và thứ tự cột | A nhận mọi cột bên phải LEFT JOIN với cờ nullable, kể cả khóa NOT NULL. C nhận nguồn và cột gốc cho từng vị trí. D kiểm hai cột Id, hàng thiếu vùng, thứ tự theo khóa, alias khác và thứ tự khóa vật lý đảo với thứ tự logic. Chặn tên mơ hồ, cột ẩn, sai cặp khóa, tự nối, nguồn thứ ba và điều kiện ngoài hợp đồng |

D chạy cả hai phép nối với mẫu sau, lần thứ hai thay `LEFT JOIN` bằng `INNER JOIN`. Điều kiện WHERE trên bảng trái giữ hàng thiếu vùng ở biến thể LEFT khi khóa nằm trong giới hạn.

```sql
SELECT c.Id, r.Id AS RegionId, r.Code, r.Active
FROM dbo.Customers AS c
LEFT JOIN dbo.Regions AS r ON c.RegionId = r.Id
WHERE c.Id <= @max
ORDER BY c.Id
```

Trong mẫu này, C nhận `CatalogJoin { table_id: 20, from_column: 103, to_column: 201, left: true }`. Các cặp `(occurrence, column_id)` lần lượt là `(0,101)`, `(1,201)`, `(1,202)`, `(1,203)`. `@max` dùng `$1::integer`. Chỉ cho lọc và sắp trên cột int bên trái. Không phân trang trên JOIN. R05 dùng `OutputOrigin::CountStar` và bỏ `LIMIT 1001`. R04 dùng `$1::text` nếu `@name` là tham số đầu tiên.

### B92.4 · Kiểm tương thích khi nạp nóng

- [`CatalogSnapshot::reload`](../../crates/posql-catalog/src/reload.rs) chỉ tạo ứng viên format 2. Epoch khi khởi động là 1. Đổi tên bảng dùng `rename_from = ["dbo", "Customers"]` trong bảng. Đổi tên cột dùng `rename_from = "Name"` trong mô tả cột. Tên cũ phải khớp chính xác. Có thể bỏ dấu đổi tên ở tệp tiếp theo mà không đổi digest. Lịch sử giữ tối đa 16.384 tên đã rút trong tiến trình, gồm tên bảng theo schema và tên cột theo ID bảng. Khi đạt giới hạn, từ chối đổi thêm tên. Khởi động lại chỉ khôi phục các dấu đổi tên trong tệp.

- A bật nạp lại qua SIGHUP theo lựa chọn vận hành. B so bản đề xuất với snapshot đang dùng theo ID ổn định và mã băm chuẩn. Chỉ cho thêm bảng hoặc cột được duyệt trong cùng role, hoặc đổi tên logic với `rename_from` khớp tên cũ và giữ ID. Từ chối xóa, tái cấp tên hoặc ID, đổi đích vật lý, kiểu, tính nullable, khóa, quyền, chính sách chuỗi hoặc quan hệ JOIN. Hoán vị khai báo giữ nguyên mã băm thì giữ nguyên epoch.
- B giao A kết quả không đổi, từ chối hoặc ứng viên hợp lệ. C xác minh toàn bộ ứng viên trong giao dịch đọc. A chỉ công bố sau khi C xác nhận COMMIT, tăng epoch trong phạm vi tiến trình và xử lý phiên cũ theo ADR. Lỗi đọc tệp, phân giải hoặc xác minh phải giữ snapshot cũ. Không tái sử dụng quyết định về quyền khi chạy lệnh mới.
- D kiểm thêm bảng, đổi tên hợp lệ, sai `rename_from`, tái cấp tên sau nhiều lượt đổi, trùng tên sau chuẩn hóa, đổi kiểu, nạp lặp và nạp lỗi giữa lúc có phiên đang đọc. Mỗi truy vấn phải gắn với đúng một phiên bản từ lúc phân giải tới lúc trả hàng cuối. Khi cần quay về cấu hình không tương thích, dừng nhận phiên mới, rút phiên cũ và khởi động lại với cấu hình đã kiểm.

### Kiểm thử và điểm bàn giao

- `cargo test --locked -p posql-catalog -p posql-compiler` đạt 8/8 [test catalog](../../crates/posql-catalog/src/tests.rs) và 50/50 test compiler mặc định, gồm 18 [test biên dịch từ catalog](../../crates/posql-compiler/src/catalog/tests.rs). `tests::measure_compile` được đánh dấu chạy riêng. Các ca từ chối dừng ở bước phân giải trước khi có kế hoạch thực thi.
- `cargo fmt --check -p posql-catalog -p posql-compiler` và `cargo clippy --locked -p posql-catalog -p posql-compiler --all-targets -- -D warnings` đạt.
- A xác minh lỗi 50001 và vòng đời phiên. C kiểm FK, quyền, OID, thứ tự khóa và dữ liệu trả về. D ghi kết quả ghép trên cùng SHA cho 18 tổ hợp R01–R06, 84 biến thể, ca từ chối và nạp nóng theo [tiêu chí G9.2](../g9.2/acceptance.md). Kết quả biên dịch riêng chỉ là bằng chứng cho luồng B.

## Bàn giao G9

**[D xác nhận G9.1](../g9/results.md) · `4271fb7`.** EF Core sinh hai dạng OFFSET/FETCH. `Skip(2).Take(2)` dùng cùng tham số hai lần. D kiểm dạng SQL, thứ tự bind và 5 lần dùng lại statement của LINQ. [Phần bàn giao G9.2](../status.md#bàn-giao-g9). Hoãn PERF-08 và giữ staging mở 0/11.

**G9.1 · Kiểm riêng compiler Rust ngày 26-12-2026.** Đã chạy `cargo test --locked -p posql-compiler` và `cargo clippy --locked -p posql-compiler --all-targets -- -D warnings`. Đạt 43/43 test mặc định, gồm [11 test catalog](../../crates/posql-compiler/src/catalog/tests.rs). D chạy riêng `tests::measure_compile` trong bộ hồi quy. [Bảng chung](../status.md#bàn-giao-g9) ghi kết quả đầu cuối. PERF-08 tiếp tục hoãn và staging mở 0/11.

### Đầu vào và giới hạn

[Catalog Rust](../../crates/posql-catalog/src/lib.rs) nạp [ánh xạ TOML](../../crates/posql-catalog/src/lab.toml) khi khởi động. [compile_catalog](../../crates/posql-compiler/src/catalog.rs) chỉ dùng catalog đã truyền vào. Hai hồ sơ lịch sử giữ cách phân giải cũ. Câu ngoài phạm vi bị từ chối trước khi gửi yêu cầu đọc đến PostgreSQL.

- **A → B.** Giao một SELECT, tên biến và giá trị int có thể NULL. Giữ giới hạn 8.192 byte, 256 token có nghĩa, độ sâu parser 16 và 32 cột. sqlparser 0.64 chỉ đọc giá trị ở vị trí số lượng FETCH. Với đuôi `FETCH FIRST|NEXT @n ROW|ROWS ONLY` hợp lệ, B chuyển đúng token `@n` thành tham số rồi kiểm cả AST. Thiếu từ khóa, biểu thức tùy ý và biến chưa khai báo đều bị từ chối.
- **B → C.** [Phân giải](../../crates/posql-compiler/src/catalog/resolve.rs) đúng một bảng có schema. Kiểm cả tên trong WHERE và ORDER BY. Bí danh bảng che tên gốc. B chỉ nhận tên logic ASCII không phân biệt hoa thường, trần 128 ký tự cho bí danh. Cột chiếu trực tiếp có kiểu int, bit hoặc nvarchar(50). Cho phép so sánh int, AND và kiểm NULL trên int hoặc bit. Chưa so sánh hay sắp xếp chuỗi. Cột lạ, nhãn trùng và tên ORDER BY mơ hồ bị từ chối.
- **B → C.** `ResolvedPlan` chỉ tham chiếu cột trong cùng phiên bản catalog. Phát SQL với `FROM ONLY`, tên vật lý được trích dẫn từng phần, tên nội bộ `t0` và `v0`, `v1` theo vị trí. Giao mã bảng và digest của catalog. Mọi giá trị int, kể cả hằng của client, dùng bind INT4 theo lần đầu xuất hiện trong T-SQL, tối đa 32 vị trí. Biến lặp dùng lại vị trí cũ. Kiểm đủ mọi đầu vào, kể cả khi có hằng.
- **B → A.** Tên logic hoặc bí danh đầu ra, thứ tự, kiểu và khả năng nhận NULL được xác định trước khi đọc hàng. Đổi bí danh đầu ra không đổi SQL vật lý. Nhờ đó metadata của yêu cầu mới vẫn chính xác khi C dùng lại statement.

### Kiểm phân trang và chuyển tiếp

| Ca | Điều kiện dành cho D |
|---|---|
| R01 | So sánh khóa với bind int, kể cả NULL. Giữ metadata trang rỗng. Khi không có phân trang, thêm LIMIT 1001 để C phát hiện tràn sau 1.000 hàng |
| R02 | TOP ngoài 0–1.000 hoặc NULL bị từ chối trước PG. Sắp xếp bằng cột int, yêu cầu đủ mọi thành phần khóa chính. Cột nullable tăng dần có NULL đứng đầu, giảm dần có NULL đứng cuối |
| R03 | OFFSET từ 0 đến 2.147.483.647, FETCH từ 1 đến 1.000. Bắt buộc cả hai, không ghép TOP. Thứ tự bind theo OFFSET trước FETCH, dù SQL PG dùng LIMIT trước OFFSET |
| Bảng khác | Kiểm [Regions](../../tests/clients/orm/tedious/g91.mjs) bằng alias riêng. Test Rust còn thay tên bảng logic, thay tên vật lý có dấu ngoặc kép và kiểm khóa ghép |

Đối chiếu [kết quả trước thay đổi](../g9/baseline.md) với [bộ ca thật](../../tests/clients/orm/cases.json). [G9.2](../g9.md) tiếp nhận bind chuỗi, collation, COUNT, JOIN và đổi phiên bản catalog khi còn phiên cũ. Chưa mở rộng R04–R06 ở G9.1.

## Bàn giao G8.1

**[Kết quả bản ghép `44854f0`](../g8.1/results.md).** Đã kiểm 10 mẫu compiler, đường LIMIT 1001, TOP tường minh, thứ tự và từ chối cũ. Các phép đo hiệu năng chính thức còn mở. Hoãn 207 đường. Giữ G7 và staging mở 0/11. Các mốc dưới đây ghi quá trình thực hiện.

**Đề xuất CHG-007 · v0.7.1.** Nền `eaa4db2` chứa [hồ sơ G8](../g8/results.md) của `b5d0933`. Giữ G7 `f31d5a7` làm mốc lab. [Staging](../g4/acceptance.md) mở 0/11. B nhận giới hạn dùng chung từ D và giữ [bảng SQL kỳ vọng](../g8.1/limits.md) cho cả hai hồ sơ.

**25-12-2026 · Kiểm riêng.** Tại `5ea2b91`, trước khi sửa SQL, 25 ca đạt và 7 ca trượt đúng hai nhánh thay đổi LIMIT. Tại `53339d5`, đạt 32/32 ca Rust thường, 4/4 ca Python, fmt và Clippy với cảnh báo là lỗi. Crate không có doc test. D chạy riêng `measure_compile` bản Release và các phép đo đầu-cuối trên bản ghép. Kết quả riêng này chưa nghiệm thu [các mã liên luồng](../g8.1/acceptance.md).

| Việc | Bản riêng của B | Đầu ra và người nhận |
|---|---|---|
| B81.1 · Chốt V2 | `88363f0` sau `c5bc82a` | Dẫn xuất cỡ trang từ `posql_core::MAX_ROWS`, kiểm tại lúc biên dịch rằng còn một hàng phát hiện vượt trần trong miền int |
| B81.2 · Kỳ vọng | `5ea2b91` | Kiểm SQL, bind, metadata và lỗi trên [Customers](../../crates/posql-compiler/src/tests.rs) ở cả hai hồ sơ. [Sales](../../crates/posql-compiler/src/sales/tests.rs) vẫn từ chối TOP hằng lớn ở J1 và J2 |
| B81.3 · Compiler | `bd7b98f` | [`order_and_limit`](../../crates/posql-compiler/src/lib.rs) kiểm TOP tường minh như cũ. Customers thiếu TOP hoặc TOP hằng vượt 1.000 có `LIMIT 1001`. [C kiểm lại](../g8.1/postgres.md) trên PG tạm. A/D đối chiếu lỗi muộn 50002 qua SqlClient |
| B81.4 · PERF-08 | `137bfa2` | [10 mẫu tổng hợp](../../crates/posql-compiler/src/workload.rs) dùng chung cho chẩn đoán compiler và [bộ xuất](../../crates/posql-compiler/examples/compiler_sql.rs). D xác minh băm và [phân tích ba cặp](../g8.1/performance.md) ngoài lịch chấm |

**Lệnh tái hiện.** Chạy từ gốc checkout sạch, đặt `out` ngoài repo. Tách thư mục đích Cargo cho từng bản. D dùng [bộ kiểm](../../tests/g81_sql.py) với SHA bản ghép và băm binary `compiler_sql` trong manifest. Ghi riêng băm của hai đối chứng trực tiếp do C cung cấp. Giữ toàn bộ chẩn đoán ngoài cửa sổ chấm.

```sh
cargo fmt -p posql-compiler --check
cargo test --locked --offline -p posql-compiler --all-targets
cargo clippy --locked --offline -p posql-compiler --all-targets -- -D warnings
cargo test --locked --offline -p posql-compiler --doc
cargo test --release --locked --offline -p posql-compiler --lib tests::measure_compile -- --ignored --exact --nocapture
python3 -m unittest discover -s tests -p test_g81_sql.py
cargo build --release --locked --offline -p posql-compiler --example compiler_sql
python3 tests/g81_sql.py --binary "${CARGO_TARGET_DIR:-target}/release/examples/compiler_sql" --out "$out/plans/compiler-sql.json"
```

**B → D.** [Bộ kiểm](../../tests/test_g81_sql.py) chặn sai bản, băm, cỡ byte, mẫu, hồ sơ hoặc bind. Băm đúng byte UTF-8 trong `QueryPlan.sql`, gồm cả khoảng trắng. Chỉ lưu tên tham số tổng hợp theo vị trí PG, kiểu `int4`, nguồn và phiên bản ánh xạ. Hai mẫu `compat_first` và `compat_next` chạy với hồ sơ `sales-v2` nhưng ánh xạ vật lý `customers-v1`.

**Đối chiếu SQL G8/G8.1.** Khi dùng chung thư mục Cargo, lượt xuất G8 đầu tiên bị loại vì `large` có LIMIT của G8.1. Dựng riêng `posql-core` và `posql-compiler` từ mỗi bản bằng rustc, cùng `sqlparser` 0.64.0 và cùng mã xuất, rồi đối chiếu thêm với bản Cargo của B. Cả 10 mẫu đúng kỳ vọng mỗi bản. Chỉ `large` đổi 103 → 114 byte ở 9 đường ứng viên REG-08. J1/J2 giữ 289/320 byte, K1/K2 giữ 135/166, hai cặp Customers giữ 121/153. Không gán kết quả PERF-08 cho thay đổi LIMIT. Khi ghép, D cần ghi lại bằng chứng từ chính binary Release mới.

## Bàn giao G8

**25-12-2026 · [Kết quả bản ghép b5d0933](../g8/results.md).** Đạt 30 ca compiler, 22 ca REJ-06 và 24 ca REJ-07. SqlClient kiểm SortKey qua bốn lệnh, 18 hàng mỗi hồ sơ. [Bốn mã băm](../evidence/g8/b5d0933/lab-20261224/functional/lab.json) khớp với C. Hai mẫu J giữ nguyên bind và metadata.

**B → C/D.** Dùng lại SQL kỳ vọng của [ORD-08](../g8/order-by.md) để phân biệt chi phí kế hoạch PG và chi phí truyền. Chỉ thay đổi thứ tự với bằng chứng khóa không NULL. Nếu thử hai bản chỉ khác compiler, gắn nhãn chẩn đoán riêng vì G7/G8 còn khác đường đăng nhập.

### Phạm vi và các bước kiểm thử

**[CHG-006](../coordination.md) · [hợp đồng v0.7](../contracts.md) · tiêu chí `f8a4a66`.** B đã kiểm tra riêng `posql-compiler`. D tổng hợp kết quả trên bản ghép. Giữ [G7 tại `f31d5a7`](../g7/results.md) làm đối chứng. [Staging](../g4/acceptance.md) vẫn mở 0/11.

| Việc | Thay đổi | Kết quả và bàn giao |
|---|---|---|
| B8.1 · Chốt ORD-08 | Cập nhật [kỳ vọng SQL](../g8/order-by.md) ở 13 vị trí trong [tests.rs](../../crates/posql-compiler/src/tests.rs) và đoạn chung J1/J2 trong [sales/tests.rs](../../crates/posql-compiler/src/sales/tests.rs) | Trước khi sửa compiler, 11 trong 28 ca thường thất bại ở các phép so SQL dự kiến. Hai ca mới kiểm từng khóa và các dạng bị từ chối trên cả hai hồ sơ |
| B8.2 · Customers | [`order_and_limit`](../../crates/posql-compiler/src/lib.rs) chọn hậu tố theo từng trường đã phân giải và chiều sắp xếp | Cả hai hồ sơ sinh `customer_id ASC` hoặc `customer_id DESC`. Giữ `ASC NULLS FIRST` và `DESC NULLS LAST` cho SortKey kể cả khi lọc IS NOT NULL. Bí danh chứa `NULLS FIRST` hoặc `NULLS LAST` giữ nguyên |
| B8.3 · Sales | [`sales::plan`](../../crates/posql-compiler/src/sales.rs) sinh `ORDER BY o.order_id ASC` cho J1 và J2 | Vẫn cần ASC tường minh, giữ phép nối, kiểu và thứ tự bind. S và K không đổi. C đối chiếu [SQL PG trực tiếp](../../crates/posql-postgres/examples/sales_load.rs) |
| B8.4 · Kiểm tra | Đạt 30/30 ca thường, fmt và Clippy. Crate không có doc test. `measure_compile` là phép đo riêng của D | A/D kiểm 50001 trước executor, 22 ca G6 và 24 ca G7. C/D đối chiếu [DATA-08 và PLAN-08](../g8/plans.md) trước [đợt đo chung](../g8/benchmark.md) |

[Client SqlClient G8](../../tests/clients/dotnet/G8.cs) đã chạy thử trên G7 qua TLS hai chặng với PG 17.12 tạm. `g8 sort` nhận 18 hàng qua 4 yêu cầu ở mỗi hồ sơ. `g8 million` khớp độ dài và SHA-256 của cả bốn trang, tổng 2.512 hàng. `g8 load` đo một RPC mỗi lượt, so từng ô và metadata, chỉ băm trong lượt kiểm chức năng riêng. Các lần chạy ngắn trên G7 dùng để kiểm công cụ. D chấm [PERF-08](../g8/acceptance.md) trên lịch riêng.

Tái hiện từ gốc repo với các phụ thuộc đã tải. [Kiểm thử bộ chấm](../../tests/test_g8.py) dùng dữ liệu giả lập.

```sh
cargo fmt -p posql-compiler --check
cargo test --locked --offline -p posql-compiler --all-targets
cargo clippy --locked --offline -p posql-compiler --all-targets -- -D warnings
cargo test --locked --offline -p posql-compiler --doc
python3 -m unittest discover -s tests -p 'test_g8.py'
```

## Bàn giao G7

**B7 · Bản ghép `f31d5a7`.** Theo [kế hoạch G7](../g7.md) tại `7e0c527`, [CHG-005](../coordination.md) và [hợp đồng v0.6](../contracts.md). Xem [mẫu S/J/K và dữ liệu F/L](../g7/workload.md), [ma trận nghiệm thu](../g7/acceptance.md) và [kết quả G7](../g7/results.md). D ghi kết quả REG-07 và LOAD-07 trong báo cáo chung. Staging vẫn mở, 0/11 ca được nghiệm thu.

### B7.1 · Phân loại trước khi lập kế hoạch

Tại [lib.rs](../../crates/posql-compiler/src/lib.rs), A gọi `classify(profile, rpc, sql, params)`. Hồ sơ mặc định gọi lại `compile(sql, params)`. Cả hai hồ sơ giữ đường đọc cũ với `Source::NoTable` hoặc `Source::Customers` và ánh xạ `customers-v1`. SQLBatch có tham số bị từ chối. Giới hạn chung là 8.192 byte SQL, 32 tham số, 256 token ngoài khoảng trắng và chú thích, độ sâu parser 16.

Với `sales-v2`, B khớp toàn bộ chuỗi token của S1–S4 trước khi phân tích AST. Chỉ nhận SQLBatch đơn, cho phép khoảng trắng và tối đa một dấu chấm phẩy cuối câu. Từ chối chú thích, lệnh ghép và RPC cho nhóm S. `SELECT @@VERSION` và `SELECT DB_NAME()` có thể bỏ nhãn hoặc dùng đúng `AS [Version]` và `AS [DatabaseName]` tương ứng. B trả `Command::Session` với cờ `named` hoặc `SetNoCount(bool)`. A tạo kết quả tại chỗ, giữ cờ NOCOUNT riêng cho từng phiên và không gọi C.

### B7.2 · Khóa phạm vi JOIN và biểu thức

[sales.rs](../../crates/posql-compiler/src/sales.rs) chỉ nhận `dbo.Customers AS c INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId` với đúng các cột của J hoặc K. Tên bảng, cột và bí danh có thể đặt trong ngoặc vuông, so sánh không phân biệt hoa thường ASCII. Phải chỉ rõ bí danh bảng cho từng cột nguồn. B kiểm tra `AS` trước khi parser chuẩn hóa bí danh ngầm hoặc dạng `alias = expr`, chặn `LIMIT ALL` trước khi parser bỏ mệnh đề này. AST phải khớp cả đối số và các thuộc tính của hàm. Không nhận DISTINCT, FILTER, OVER, tên hàm có schema hay cột bổ sung.

A chuyển `QueryPlan` trong `Command::Query` cho C với `Source::CustomersOrders` và ánh xạ `sales-v2`. SQL sinh từ các đoạn cố định, dùng `ONLY public.customers AS c` và `ONLY public.orders AS o` với khóa `c.customer_id = o.customer_id`. Các giá trị RPC được truyền riêng. C kiểm tra quyền, kiểu và OID hai bảng cả khi TOP bằng 0 hoặc kết quả rỗng.

### B7.3 · Thứ tự bind và kiểu trả về

| Mẫu | Tham số PostgreSQL theo vị trí | Kết quả trên bộ F |
|---|---|---|
| J1 | `@take` ở `$1::integer`, TOP hằng không cần bind | TOP 2 trả đơn 10, 20 |
| J2 | `@take` ở `$1::integer`, `@after` ở `$2::integer` kể cả khi khai báo đảo. Với TOP hằng chỉ còn `@after` ở `$1::integer` | TOP 2 sau 20 trả 25, 40. Sau 60 hoặc NULL trả trang rỗng |
| K1 | SQLBatch không tham số | Một hàng với Total bằng 5 |
| K2 | `@after` ở `$1::integer` | Sau 20, 60 hoặc NULL lần lượt trả 3, 0 hoặc 0 |

J kiểm tra TOP int từ 0 đến 1.000 trên từng yêu cầu, từ chối TOP NULL. Khóa phân trang là `o.Id ASC`, tương ứng `o.order_id ASC NULLS FIRST`, để giữ cả hai đơn 20 và 25 của cùng khách. Thứ tự cột luôn là OrderId int, CustomerId int, Name nvarchar(50), RankKey int và Paid bit. Chỉ Name và Paid cho phép NULL. `ISNULL(c.SortKey, 0)` sinh `COALESCE(c.sort_key, 0)`. TOP 0 vẫn trả đủ metadata.

K chỉ nhận `COUNT(*) AS Total` trên cùng phép nối, không kèm TOP, GROUP BY hoặc ORDER BY. PostgreSQL trả `count(*)::integer`. Total có metadata int nullable và luôn có giá trị khi thành công. Tràn int4 đi theo lỗi thực thi 50002 và đóng phiên.

### B7.4 · Kiểm thử và việc chuyển tiếp

Tại `f31d5a7`, 28 kiểm thử compiler đạt, gồm 6 ca mới trong [sales/tests.rs](../../crates/posql-compiler/src/sales/tests.rs). Các ca này kiểm tra lệnh phiên, nhãn, thứ tự bind, metadata, tương thích hai hồ sơ, toàn bộ 24 biến thể REJ-07 và các mẫu vượt phạm vi. Giữ kỳ vọng cũ TYPE-01, TYPE-02 và REJ-06. Một phép đo `measure_compile` được bỏ qua trong lượt thông thường và đã chạy riêng ở Release. Phép đo này chỉ bao phủ các mẫu G5.

Chạy từ thư mục gốc để tái hiện kiểm tra B và toàn workspace.

```sh
cargo test --locked -p posql-compiler
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --all-targets
cargo test --workspace --doc --locked
cargo test --release --locked -p posql-compiler --lib tests::measure_compile -- --ignored --exact --nocapture
```

A và D đối chiếu 24 yêu cầu bị từ chối qua TDS với lỗi 50001, số lần gọi executor bằng 0, cờ NOCOUNT giữ nguyên và phiên vẫn đọc được. C và D đối chiếu từng trang và số đếm với SQL PostgreSQL viết độc lập. Trước khi mở rộng sang ứng dụng thật cần mẫu đã ẩn dữ liệu và ánh xạ theo Q-01, Q-03. Phạm vi hiện tại chưa bao gồm JOIN tùy ý, LEFT JOIN, ISNULL trên chuỗi, COUNT_BIG hay tham số bit.

### Tối ưu và kiểm tra lại trên `f31d5a7`

- [Compiler](../../crates/posql-compiler/src/lib.rs) cấp trước dung lượng cho token, danh sách cột và SQL đích. So khớp tên trường trực tiếp theo ASCII, ghi biểu thức, bí danh và LIMIT vào bộ đệm SQL cuối. [Mẫu JOIN](../../crates/posql-compiler/src/sales.rs) dùng cùng cách ghi bind và LIMIT.
- Mỗi yêu cầu có bảng 32 vị trí bind riêng. Tham số được đưa vào plan theo thứ tự sử dụng đầu tiên, TOP trước WHERE, tên lặp dùng lại vị trí. Giữ nguyên kiểm tra TOP, NULL, khai báo thiếu hoặc dư, hai khóa sắp xếp hợp lệ và quy tắc bí danh. Không lưu SQL nguồn, AST hay giá trị giữa các yêu cầu.
- Đã chạy 28 ca Rust thường của compiler. Hai ca mới thử dấu ngoặc kép liên tiếp và ở cuối bí danh, đảo 32 tham số, dùng lại vị trí đầu và cuối, đổi NULL qua từng lần gọi. Bộ âm tính G6 và 24 ca REJ-07 giữ nguyên.
- D đã chạy `cargo test --release --locked -p posql-compiler --lib tests::measure_compile -- --ignored --exact --nocapture`. Giữ ba mẫu cũ của G5, thêm phép đo `classify` cho trang Customers tiếp theo, K1, J1 và J2 trong sales-v2. Mỗi mẫu có 20.000 lần đo sau 1.000 lần làm nóng. Phân vị riêng của compiler không đủ để kết luận về độ trễ đọc hết trang. D đã đối chiếu REG-07 và LOAD-07 trên cùng bản phát hành trong lab.

B giữ 28 test compiler. Ghi nhận riêng thời gian biên dịch. Chưa đủ số đo theo công đoạn trong lượt không đạt để quy nguyên nhân cho compiler.

B giữ bản compiler đã qua 28 ca và 24 mẫu từ chối. Trên [vòng trước](../g7/results-a839330.md), thời gian đến hàng đầu và trang rỗng cùng tăng ở một lượt. Không có số đo theo công đoạn trong cửa sổ đó. Tiếp tục đo thời gian phân loại khi tái hiện, giữ quy tắc TOP trước WHERE.

**[Kết quả trên `f31d5a7`](../g7/results.md).** Đạt 28 test compiler thường, 24 ca từ chối trong SqlClient và phép đo Release riêng. Dùng thử nghiệm SQL tách biệt để đánh giá kế hoạch thực thi. Mã đã chấm giữ nguyên cách sinh ORDER BY.

## Bàn giao G6

**Bản ghép `22b6e86` · hợp đồng v0.5.** Đối chiếu [kết quả từ checkout sạch](../g6/results.md) và [lệnh tái hiện](../g6/benchmark.md). Các số đo riêng dưới đây dùng để kiểm tra từng thành phần.

**23-12-2026 · B6 · Đã ghép trong lab.** B đã kiểm tra riêng `posql-compiler` theo [kế hoạch G6](../g6.md) tại `14f35f4`, mốc G5 là `316658d`. [CHG-004](../coordination.md) giữ nguyên `QueryPlan` và `customers-v1`. Staging vẫn mở.

### B6.1 · Cú pháp và mẫu đối chiếu

Trước khi sửa compiler, chạy các ca `page_` mới trên mã G5. Cả bốn ca cần TOP tham số đều thất bại, ca từ chối đạt. Parser tạo một Identifier cho `TOP (@take)`. Compiler chỉ nhận tên tham số RPC không trích dẫn, có khai báo và giá trị int trong 0–1.000, trên Customers với một khóa sắp xếp Id. Giữ ASC mặc định, ASC tường minh và DESC. Xem [mẫu chuẩn](../g6/workload.md) và [ADR 0002](../decisions/0002-pagination.md).

### B6.2 · PLAN-06 và REJ-06

Trong `crates/posql-compiler/src/lib.rs`, `Binder::top` đăng ký tham số trước danh sách cột và WHERE. Giá trị được kiểm tra lại mỗi request. PostgreSQL coi LIMIT NULL là bỏ giới hạn nên NULL ở TOP phải bị chặn. NULL trong điều kiện so sánh vẫn đi theo quy tắc G5.

| Mẫu chuyển C và D | Vị trí theo lần dùng đầu | Kỳ vọng |
|---|---|---|
| Trang đầu, TOP tham số | `$1` là cỡ trang | `LIMIT $1::integer`. Cỡ 0 giữ metadata |
| Trang sau, RPC gửi mốc trước cỡ | `$1` là cỡ, `$2` là mốc | `WHERE customer_id > $2::integer ORDER BY customer_id ASC NULLS FIRST LIMIT $1::integer` |
| `TOP (@take)` và `WHERE Id > @TAKE` | Một vị trí cho cả hai | Dùng `$1::integer` ở cả WHERE và LIMIT |
| TOP hằng hoặc thiếu TOP | Vị trí cũ của G5 | Giữ TOP hằng 0, 1.000, 1.001 và thứ tự nhiều khóa có Id. Không thêm giới hạn ngầm |

`sqlparser` 0.64 làm mất mệnh đề `LIMIT ALL` khi tạo AST. Đã tái hiện và chặn cặp từ khóa trong bước đếm token, kể cả khi có chú thích ở giữa. Alias `[LIMIT ALL]` và chú thích chứa hai từ này vẫn dùng được. B trả lỗi cho A trước executor nếu sai dạng TOP, cỡ trang, tham số, alias che Id hoặc thứ tự.

### B6.3 · Kiểm tra và bàn giao

Chạy từ gốc repo với Rust 1.95.0. Đạt 20/20 unit test thường, gồm năm ca mới. Định dạng và Clippy đạt. Không có doc test trong crate. D đã chạy riêng `measure_compile` ở Release và xác nhận [22 trường hợp từ chối](../evidence/g6/22b6e86/lab-20261223/lab.json) trên SHA ghép.

```sh
cargo fmt -p posql-compiler --check
cargo test --locked -p posql-compiler --all-targets
cargo clippy --locked -p posql-compiler --all-targets -- -D warnings
cargo test --locked -p posql-compiler --doc
```

A đối chiếu 50001 và phiên sau lỗi. C xác nhận SQL trên PG thật, đổi giá trị ở cùng statement, kiểm tra quyền và schema cho trang rỗng. D xác nhận [PAGE-06, PLAN-06, REJ-06](../g6/acceptance.md) trên SHA ghép, gồm hai chiều, biên int32, tham số gửi đảo và lỗi sau lần gọi thành công. Khi quay lui, ngừng phát TOP tham số trước khi kết nối G5.

## Bàn giao G5

**23-12-2026 · B5 · Đã ghép trên `87487c0`.** Dùng [kế hoạch G5](../g5.md), hợp đồng v0.4 và `customers-v1`. Chạy `cargo test --locked -p posql-compiler --all-targets` đạt 15/15 ca thường. Một phép đo Release chạy riêng. Định dạng và Clippy với `-D warnings` đạt. Xem [bảng kết quả G5](../g5/results.md). Staging vẫn mở.

### B5.1 · Dữ liệu chuẩn cho ROW-05 và TDS-05

C dùng SQL sau để kiểm tra kế hoạch PostgreSQL. Truy vấn hằng trả một cột `Value int NOT NULL`. Truy vấn bảng trả lần lượt `Id int NOT NULL`, `Name nvarchar(50) NULL`. Cùng câu bảng được dùng ở mọi cỡ dữ liệu. Chỉ khi có `TOP (n)` mới nối `LIMIT n`.

```sql
SELECT 1 AS "Value"
```

```sql
SELECT customer_id AS "Id", customer_name AS "Name" FROM ONLY public.customers ORDER BY customer_id ASC NULLS FIRST
```

| Số hàng trong bảng | Hàng đầu | Hàng cuối gửi đi | Kỳ vọng ở client |
|---:|---|---|---|
| 0 | Không có | Không có | Đủ hai cột và DONE |
| 1 | (1, NULL) | (1, NULL) | 1 hàng |
| 16 | (1, NULL) | (16, customer-16) | 16 hàng |
| 256 | (1, NULL) | (256, customer-256) | 256 hàng |
| 1.000 | (1, NULL) | (1000, customer-1000) | 1.000 hàng |
| 1.001 | (1, NULL) | (1000, customer-1000) | 50002 sau 1.000 hàng, bỏ kết quả dở và đóng phiên |
| 1.001 với TOP (1000) | (1, NULL) | (1000, customer-1000) | Thành công với đúng 1.000 hàng |

A/D kiểm tra Id liên tục từ 1, hàng 2 là Huế, hàng 3 là Đà Nẵng, từ hàng 4 là `customer-<Id>`. Biến thể chỉ Id bỏ cột Name. Biến thể Unicode thay Name từ hàng 4 bằng 25 ký tự 😀, vừa đủ 50 đơn vị mã UTF-16. Thử riêng 26 ký tự, phải trả 50002 và không gửi hàng sai.

### B5.2 · Chi phí biên dịch cho BASE-05

Chạy ba lượt lệnh dưới đây. Mỗi lượt làm nóng 1.000 lần rồi lấy 20.000 mẫu mỗi truy vấn, một luồng, không kết nối cơ sở dữ liệu. Mỗi mẫu đo `compile` trọn vẹn, sau đó chạy lại để đo các bước và đối chiếu cả hai plan. Thời gian phân giải tên, bind và sinh SQL được đo chung trong `plan` vì các thao tác xen kẽ khi duyệt cây cú pháp. Các phân vị theo thứ hạng gần nhất, đơn vị ns.

```sh
cargo test --release --locked -p posql-compiler --lib tests::measure_compile -- --ignored --exact --nocapture
```

| Truy vấn · bước | Lượt 1 p50/p95/p99 | Lượt 2 p50/p95/p99 | Lượt 3 p50/p95/p99 |
|---|---:|---:|---:|
| Hằng · compile | 2554/2649/3452 | 2550/2660/5644 | 2540/2657/4787 |
| Id, Name · compile | 5943/9796/31156 | 5974/6172/24322 | 5909/6114/23747 |
| Id, Name · tokenize | 1790/2143/4829 | 1793/1923/2326 | 1753/1898/2273 |
| Id, Name · parse | 3508/5956/23494 | 3535/3656/7785 | 3506/3628/7921 |
| Id, Name · plan | 528/822/1314 | 521/578/920 | 520/580/934 |
| Lọc theo hai cận int · compile | 10432/11109/56906 | 10374/14216/57270 | 10370/14143/63002 |

**Quyết định.** Giữ cách sinh SQL hiện tại. Với câu bảng, p95 biên dịch dưới 10 µs mỗi yêu cầu và p95 phần tạo plan dưới 1 µs. Cả hai chỉ thực hiện một lần dù có bao nhiêu hàng. So với quy mô hàng chục ms khi đọc 256 hàng qua 10 phiên ở [G4](../g4/results.md), chưa có căn cứ ưu tiên giảm cấp phát ở B. Không lưu lại `QueryPlan` vì chứa giá trị từng yêu cầu. Phép đo riêng này không dùng để kết luận PERF-05.

### B5.3 · Kiểm tra PLAN-05 và bàn giao A/C/D

[Ca kiểm thử](../../crates/posql-compiler/src/tests.rs) khóa SQL, cột, phiên bản ánh xạ, sáu giá trị TOP, ranh giới 256 token và thứ tự NULL. RPC lặp phải lấy lại cận mới kể cả khi đảo tham số hoặc đổi sang NULL. Tên lặp dùng cùng vị trí bind. Alias che khóa sắp xếp bị từ chối.

- **Đã xác nhận với D.** [Bộ đo 15 đường](../evidence/g5/87487c0/lab-20261223/probe/trials.jsonl) đọc đúng các cỡ bên trong trần. Hai bộ 1.001 hàng chuẩn và chuỗi rộng đều trả đúng 1.000 hàng có TOP và lỗi 50002 sau 1.000 hàng nếu bỏ TOP. Bốn ca APP-04 giữ đúng dữ liệu. Tám câu bị từ chối không vào executor. Kiểm tra bind lặp, NULL và thay đổi trên phiên nóng đều đạt. Xem [nhật ký](../evidence/g5/87487c0/lab-20261223/checks.log).
- Khi đổi compiler, A/D đối chiếu 50001 trước khi gọi executor và 50002 muộn qua driver. Chạy `python3 tests/smoke.py` và các ca ROW-05, TDS-05 theo [quy ước đo](../g5/benchmark.md).
- C/D đọc lại sau khi đổi dữ liệu, quyền hoặc schema trên phiên đã làm nóng. Kiểm tra không dùng lại giá trị giữa hai lần gọi hoặc hai phiên. Đối chiếu 256 hàng trên G4 khi diễn tập BACK-05.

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
