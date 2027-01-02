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
| C5 | Đã ghép và kiểm tra trong lab | SQL chính xác B5.1, dữ liệu và lịch D5.1 | [Kế hoạch G5](../g5.md) · Đo từng thao tác PG, giảm lượt chuẩn bị dư khi an toàn | PLAN-05, CAN-05, COST-05, OPS-05 |
| C6 | Đã nghiệm thu trong lab | SQL từ B6, PG tạm và TLS | [Kế hoạch G6](../g6.md) · Thực thi, phiên đã làm nóng và dọn lệnh | PLAN-06, LIVE-06, CAN-06, OPS-06 |
| C7 | Đã ghép tại `f31d5a7`, đã kiểm riêng trong lab | Mẫu F/L, nguồn và kiểu từ B/D | [G7](../g7.md) · Hai bảng, kiểm quyền, cache theo OID | MAP-07, LIVE-07, CAN-07, LOAD-07 |
| C8 | Đạt DATA và PLAN trên `b5d0933` | SQL của B, trạng thái phiên của A, lịch đo của D | [G8](../g8.md) · Giữ thứ tự dữ liệu, kiểm kế hoạch trên một triệu đơn và dọn phiên | DATA-08, PLAN-08, phối hợp LIFE-08, CAN-08, LOAD-08 và PERF-08 |
| C81 | Đã kiểm chức năng trên `44854f0` | Hằng dùng chung của D, SQL của B, bộ ghi của A | [G8.1](../g8.1/postgres.md) · Kiểm giới hạn đầu ra, lỗi muộn, băm SQL và chi phí PG | LIMIT-81, LOG-81, PROOF-81, DATA-08, PLAN-08, REG-08, LOAD-08, PERF-08 |
| C91 | Đã kiểm bản ghép `4271fb7` | Catalog TOML của B/D, tham số int và metadata từ B | [Đọc một bảng](../g9.md) · Kiểm vai trò, cấu trúc và OID khi có khóa. Giữ nguyên hợp đồng G8.1 cho hai hồ sơ cũ | R01–R03, Regions, quyền và độ đúng khi dùng lại statement |
| C92 | Đã kiểm PG 17.12 và bản ghép | Kiểu bind của D, kế hoạch có nguồn của B, vòng đời phiên của A | [G9.2](../g9.2.md) · Bind chuỗi, đếm, nối hai bảng, xác minh trước khi đổi catalog | R04–R06, nạp lại, thu hồi quyền và hủy |
| C93.1–C93.4 | Đã kiểm adapter, giao D nghiệm thu bản ghép | Kiểu dùng chung của D, catalog và biểu thức của B, quy tắc truyền hàng của A | [G9.3](../g9.3.md) · Kiểm miền, bind, nguồn kết quả, cache và dọn giao dịch | R01–R14, MAP-93, PG-93, CACHE-93, LIVE-93, STREAM-93 |
| C94.1–C94.5 | Đã kiểm adapter và chẩn đoán riêng, giao D kiểm bản ghép | B giao ánh xạ và plan, A giao chi phí ROW, D giao bộ dữ liệu | [Đồ thị vật lý, khóa, kiểu và đối chứng PG](#bàn-giao-g94) | [G9.4](../g9.4/acceptance.md) · [BENCH-94](../g9.4/performance.md) |
| C95.1–C95.5 | [Chức năng S6 đạt trong lab](../g9.5/results.md) | [CHG-012](../coordination.md#chg-012) | [Kiểm nguồn và thực thi PostgreSQL](#bàn-giao-g95) | [G9.5](../g9.5/acceptance.md) · [BENCH-95](../g9.5/comparisons.md) |
| C96.1–C96.5 | Đạt chức năng trên bản ghép `b33ee2c`, BENCH-96 mở | [CHG-013](../coordination.md#chg-013) | [Nguồn và cache](#bàn-giao-g96) | [G9.6](../g9.6/acceptance.md) · [BENCH-96](../g9.6/performance.md) |
| C97.1–C97.5 | Đã kiểm adapter `58e49ca` ghép với B `ffeaa4d` | D97.1, B97.1–5 và [đối chứng PG](../g9.7/recheck.py) | [Xác minh dưới khóa, cache và vòng đời PG](#bàn-giao-g97) | PG-97, CACHE-97, LIFE-97 |
| C98.1–C98.5 | [Đã kiểm adapter trong lab](#bàn-giao-g98) | D98.1, B98.1 và [đối chứng](../g9.8/origins.rs) | Kiểm chứng, cache, khóa, quyền và rollback | PG-98, CACHE-98, LIFE-98 |
| C99.1–C99.5 | [Đã kiểm adapter trong lab](#bàn-giao-g99) | D99.1, B99.1–3 và PG 17.12 | Kiểu, quyền, khóa, cache | PG-99, CACHE-99, LIFE-99, SNAP-99 |
| C910.1–C910.5 | [Đã kiểm adapter trong lab](#bàn-giao-g910) | D910.1, B910.1–3 và PG 17.12 | Mảng int4, quyền và cache | PG-910, CACHE-910, SNAP-910 |

Số cuối của mã việc là số mốc. Có thể chuẩn bị với dữ liệu mẫu trước khi ghép. Xem [điều kiện qua mốc](../plan.md), [hợp đồng](../contracts.md) và [mã ca G1–G3](../acceptance.md). G4 dùng [ma trận nghiệm thu riêng](../g4/acceptance.md).

## Kế hoạch G9.10

`g910/c-postgres` · [Giới hạn](../g9.10.md#giới-hạn-kế-hoạch-và-review) · [C910.1–5](../g9.10.md#công-việc-theo-luồng) · [Phụ thuộc](../status.md#đồng-bộ-review-g910) · [v0.17](../contracts.md#v017--chg-017) · [Nền G9.9 đã push](../status.md#đồng-bộ-review-g99).

Dùng [probe PG](../g9.10/reference.rs) và cây từ B để kiểm việc bind int4[], phép so NULL, vai trò và thứ tự slot. Xác minh quyền ở cache nóng, cả khi kết quả rỗng. Giao A và D bằng chứng ACK, khóa, số PID, TLS và lỗi PG. Phân tích đường NoTable và bước 20 đối chứng G7 theo [lịch riêng](../g9.10/regression.md). Chỉ thay cache sau khi xác định nguyên nhân. Kiểm reload và xóa trạng thái khi quay lui.

## Bàn giao G9.10

**Sau review · `3fa2961`.** Đã ghép test format 11, ghi [ADR 0017](../decisions/0017-static-select.md) ở `495c68b` rồi thêm một ô riêng cho SELECT không bảng. Test PG xem trực tiếp tên trong `pg_prepared_statements`, kiểm giá trị mới và NULL, thay alias, xen JOIN, phiên khác, tràn int và hủy future đang chạy. Sau làm nóng, [chẩn đoán](../evidence/g9/e5f193e/g9.10/cache.json) ghi 5.409 lần trúng mỗi cỡ, 0 lần chuẩn bị lại.

**S6 · `916755d` → `fa4b6f2`.** Sau rà soát chéo, C đã sửa kiểm nguồn, khóa, vị trí phụ thuộc và nullable trên snapshot trước BEGIN bằng cùng bộ kiểm cây. Chỉ bước dưới khóa trả OID và attnum thực. [Test](../../crates/posql-postgres/src/catalog/read/tests/collections.rs) tách từ chối sớm khỏi kiểm vật lý. [Báo cáo](../evidence/g9/fa4b6f2/g9.10/pg910.json) đạt 50 mốc, gồm năm lần gọi cùng statement với 0, 1, 1, 2 và 256 phần tử, số lần dùng generic/custom là 5/0. Giữ kiểm quyền khi cache nóng và không giữ bind. Chưa thêm cache cho NoTable. Cùng D giữ riêng kết quả [chẩn đoán lịch sử và chấm chính thức](../g9.10/results.md#hồi-quy).

**Ngày 02-01-2027.** Trên `g910/c-postgres`, nhận `plan/g9.10@dd4dd74`, core `843cfbd` và B `398ec52`, `359b86b`, `2c50f7a`. [ADR 0016](../decisions/0016-g910.md) giới hạn danh sách ở int32 và NULL. D kiểm lại trên SHA tích hợp.

| Việc | Đầu ra luồng C |
|---|---|
| C910.1–2 · `fd384f1` | [Kiểm chứng trước BEGIN](../../crates/posql-postgres/src/catalog/read/collection.rs) phân biệt slot hằng, biến thường và mảng. Đọc lại giá trị NVARCHAR gốc mỗi lần gọi, giữ slot hằng 1 của EXISTS. [Adapter](../../crates/posql-postgres/src/lib.rs) truyền mảng `Vec<Option<i32>>` dưới dạng int4[] OID 1007. |
| C910.3 · `0254558` | [Kiểm cây](../../crates/posql-postgres/src/catalog/read/tests/collections.rs) bác sai cờ, thứ tự, kiểu, NULL, thiếu khóa con và nguồn ẩn. PG-910 dùng lại sáu tình huống quyền, typmod và khóa của PG-99 khi kết quả rỗng. Xác nhận chuẩn bị lại khi OID hoặc attnum thay đổi. |
| C910.4 · `0254558`, `5d1fcbc` | Một statement cho năm lần đổi mảng, 5 generic, 0 custom. Kiểm NOT IN, IN, EXISTS và NOT EXISTS với [101,null] cho lần lượt 0, 2, 4, 2 hàng. Đảo hai mảng mà vẫn giữ đúng dữ liệu. Bác hit khi đổi epoch, khai báo hoặc vai trò slot. Thu hồi statement sau lỗi. |
| C910.5 · `0254558` | [Rust trên TLS PG 17.12](../../crates/posql-postgres/src/catalog_lab/collections.rs) đạt 50 mốc và bác 8 báo cáo bị sửa. PG-99 đạt lại 53 mốc, bác 5 báo cáo bị sửa. Thử hủy khi chờ khóa, timeout, 1.000/1.001 hàng, ngắt giữa luồng, rollback đang chờ, epoch cũ và quay lại v9. Kết thúc còn 0 phiên. |

Tại `5d1fcbc`, fmt, Clippy mọi target đủ feature với cảnh báo là lỗi và 81 test thư viện Rust posql-postgres đạt. 13 ca cần fixture riêng không tính trong tổng unit test. Tại `0254558`, chạy hai lab riêng đã nêu trên. Để D tái lập trên checkout sạch, dùng `python3 -B tests/clients/orm/pg910.py --out "$out/pg910.json"` rồi `python3 -B tests/clients/orm/verify_c910.py "$out/pg910.json" --sha "$(git rev-parse HEAD)" --mutations`. Thay `910` bằng `99` để kiểm lại mốc trước. A kiểm reload cùng format qua TDS.

Không thay cache NoTable hoặc điều kiện PG của G7 khi chưa có bằng chứng nguyên nhân. D chạy riêng [hai bước hồi quy](../g9.10/regression.md). Hoãn PERF-08 và 207 đường, staging mở 0/11.

## Kế hoạch G9.9

`g99/c-postgres` · [Giới hạn](../g9.9.md#giới-hạn-kế-hoạch-và-review) · [C99.1–5](../g9.9/postgres.md) · [Phụ thuộc và nhánh chỉ đọc](../status.md#đồng-bộ-review-g99) · [Hợp đồng v0.16](../contracts.md#v016--chg-016).

## Bàn giao G9.9

**[Kết quả S6 trên `4d7da84`](../g9.9/results.md).** Đạt 53 mốc PG-99 và năm đột biến bộ kiểm. Giữ đối chứng quyền, OID, attnum, khóa và thứ tự rollback. Phối hợp A theo dõi số phiên của G7 ở bước 20/32, đối chiếu thời điểm prepare với chênh p95 ở 10 client.

**Ngày 01-01-2027, đã kiểm luồng C tại `da07aceadc0666d515b3726febbd348468540af5`.** Nền `plan/g9.9@8a3941d`, nhận core D `dff0d84` và các bước B `4bc7c8f`, `9df2ab1`, `7d73670`, `8dd9ea4` theo [CHG-016](../coordination.md#chg-016). Đã chạy [lab Rust](../../crates/posql-postgres/src/catalog_lab/expressions.rs) trên PostgreSQL 17.12 tạm, bảy bảng tổng hợp, phiên `posql_reader` qua TLS.

| Việc và commit C | Kết quả |
|---|---|
| C99.1 · `e9c63bd`, `91e0b93` | [Đường v9](../../crates/posql-postgres/src/catalog.rs) giữ kiểm chứng v8, khóa nguồn, `force_generic_plan` khi có bind và cặp OID/attnum của mọi phụ thuộc. Chặn mất catalog, sai epoch và phép v9 trên v8. |
| C99.2 · `2317551`, `433bce3` | [Kiểm cây](../../crates/posql-postgres/src/catalog/read/scalar.rs) dưới khóa, duyệt ngày đầu rồi ngày cuối kể cả khi PG trừ ngược. Năm 1, 9999, ngày nhuận, NULL và 1 ms qua nửa đêm theo hai chiều cho kết quả đúng ở UTC và Asia/Ho_Chi_Minh. |
| C99.3 · `ad949ad`, `3cf4506`, `671bfef` | Kiểm PK, FK, bù NULL sau LEFT JOIN, vai trò slot, nguồn ẩn và thứ tự gặp. [Ca biến đổi](../../crates/posql-postgres/src/catalog/read/tests.rs) bác tráo thứ tự, dùng chung slot hằng, sai precision và thiếu thành phần khóa. Kiểm riêng cận khai báo 256/257 trước I/O với danh sách tổng hợp. Danh sách 256 sai nguồn vẫn bị chặn khi đối chiếu. |
| C99.4 · `da07ace` | PG-99 chặn chín biến thể mất cast, đổi scale hoặc chuyển sang real ngay khi kết quả rỗng. Sáu thay đổi quyền, kiểu, PK và FK đều làm probe và hai lần đọc thất bại. Khôi phục xong truy vấn chạy lại. CACHE-99 kiểm bốn lượt generic, 0 custom, thấy thay đổi dữ liệu và prepare lại khi đổi OID hoặc riêng attnum ẩn từ 4 sang 6. |
| C99.5 · `da07ace` | SNAP-99 từ chối nạp nóng ánh xạ vật lý khác hoặc đổi format. Phiên khởi tạo với ánh xạ mới đọc đúng bảng `"Lines99"`. Hai snapshot bác kế hoạch của nhau. Quay lại bằng phiên v8 đọc Price, từ chối phép tính R69. |

**Giao A** kiểm COLMETADATA, ROW và ACK trên TDS. C đã đối chiếu `3 × 0.10` thành `0.3000` khi ép Quantity tường minh và `0.30` khi nhân int trực tiếp, hai biên int32, hệ số chính xác của `9999999999.99² = 99999999999800000000.0001`. Đơn 103 thiếu thanh toán vẫn giữ PaymentId NULL, Net bằng 0.00. C xác nhận giá trị PG bằng `i128`, A kiểm độc lập khả năng biểu diễn phía client.

**LIFE-99 và [review C98](https://github.com/OrgGem/posql/blob/cf8d9d10a14171bcc65ac3e221bee31d71135240/REVIEW.md)**. C1 có 53 mốc đồng bộ cho toàn bài, kể cả các lần đổi dữ liệu. [Chốt trong Rust](../../crates/posql-postgres/src/transaction.rs) chỉ biên dịch cho test với `catalog-lab`. [Phiên chủ](../../tests/clients/orm/pg99.py) kiểm cùng PID, thử `ACCESS EXCLUSIVE NOWAIT` trên từng bảng Orders và Payments. Nhận `55P03` lúc reader đang giữ khóa, lấy được khóa sau khi dọn. Tách hủy qua TLS với timeout đã tắt khỏi ca timeout 2 giây. Kiểm thành công 1.000 hàng, lỗi hàng 1.001, mất bên nhận và hủy future giữa lúc kênh đầy. Giữ rollback chờ, hủy hai lần chờ kế tiếp rồi xác nhận dọn xong trước BEGIN mới. Còn 0 phiên sau đóng. Bằng chứng bao phủ các thứ tự đã ép trong lab. C2 giữ giới hạn một tầng con với tối đa hai khối cùng cấp. [Hồi quy](../../crates/posql-postgres/src/catalog/blocks/tests.rs) bác tự tham chiếu và lấy cột dẫn xuất của khối ngang hàng.

**Chạy lại** từ gốc checkout sạch với Rust, cache Cargo và image `postgres:17-bookworm` đã ghim trong lab. Đã đạt fmt, clippy và 75 test Rust. Trong 12 ca cần fixture riêng, lệnh sau chạy ca của G9.9. [Bộ kiểm ngoại tuyến](../../tests/clients/orm/verify_c99.py) đối chiếu SHA và băm đầu vào. Đã bác năm hồ sơ biến đổi gồm mất hoặc lặp CLEANED, BEGIN quá sớm, sai băm và thiếu ca quyền.

```bash
cargo fmt -p posql-postgres -- --check
cargo clippy --locked --offline -p posql-postgres --all-targets --all-features -- -D warnings
cargo test --locked --offline -p posql-postgres --lib --all-features
out="$(mktemp -d)"
python3 -B tests/clients/orm/pg99.py --out "$out/pg99.json"
python3 -B tests/clients/orm/verify_c99.py "$out/pg99.json" --sha "$(git rev-parse HEAD)" --mutations
```

**Kiểm chéo sau bàn giao**. B phát hiện trường hợp chỉ WHERE chứa phép mới còn mọi đầu ra là cột trực tiếp. Nếu mất `read`, riêng metadata đầu ra không phân biệt được đường truy vấn. D thêm `RelationPlan::expression_read` tại `bdb57e6`. C đối chiếu dấu này với cây thực trước I/O tại `0bf882b`. Kiểm cả hai chiều sai dấu và bỏ cây ở bộ lọc DATEPART hoặc Price + Price. Đã chạy lại 76 test Rust đạt, 12 ca yêu cầu fixture riêng. D chạy lại bài TLS trên bản ghép mới.

**Giao D** chạy lại trên SHA tích hợp, giữ báo cáo PG riêng và kết hợp với các ca hủy trên dây của A. LOAD-01 mặc định của G9.8 còn mở trong [REG-98](../g9.8/results.md#load-01). D chấm trên bản ghép, tắt chẩn đoán và giữ giới hạn 10 ms từng lượt. Hoãn PERF-08 và 207 đường. Staging mở 0/11.

## Kế hoạch G9.8

`g98/c-postgres` · [Giới hạn](../g9.8.md#giới-hạn-kế-hoạch-và-review) · [C98.1–5](../g9.8.md#công-việc-theo-luồng) · [CHG-015](../coordination.md#chg-015) · [Nghiệm thu](../g9.8/acceptance.md) · [Sổ nhánh](../status.md#đồng-bộ-review-g98).

## Bàn giao G9.8

**Ngày 31-12-2026, đã kiểm luồng C trong lab.** Nền `plan/g9.8@a5db713`, kiểu D `d3aed8d`. Đã nhận catalog và compiler B theo từng bước S0–S4 qua `412b079`, `06b67ab`, `2c7ecf6`, `8ba2160` và `cfb2230`, tiếp theo là kiểm phân tuyến và độ sâu tại `6787b9a`. Đối chiếu theo [ADR 0014](../decisions/0014-g98.md).

| Việc và commit C | Kết quả kiểm |
|---|---|
| C98.1 · `7075073` | Giữ các đường cũ trên v8. [Cache một statement](../../crates/posql-postgres/src/prepared.rs) so toàn bộ chứng cứ, kiểu, thứ tự occurrence và cặp OID/attnum của từng phụ thuộc v8. Chỉ giữ kiểu của bind. |
| C98.2 · `d829c87` | [Trước I/O](../../crates/posql-postgres/src/catalog/blocks/shape.rs) kiểm topology, thứ tự dùng slot, cận, phạm vi và ordinal. [Dưới khóa](../../crates/posql-postgres/src/catalog/blocks.rs) kiểm lại nguồn thật, chiều FK, khóa đủ phân biệt, kiểu và cờ NULL. Giữ hai lần xuất hiện cùng OID khi tự nối. Xác nhận ba cột Id, NULL và bit false khi đi qua hai cạnh. |
| C98.3 · `6ff7b86` | Kiểm nguồn dẫn xuất qua ordinal, ràng buộc khóa cha trước khóa con, hướng sắp xếp và PK ghép. Trên cùng statement, thay cận trang, chuyển đơn 105 sang khách khác rồi trả lại. PG ghi bốn lượt dùng generic plan. Thay OID hoặc riêng attnum của Quantity ẩn từ 4 sang 6 đều buộc prepare mới. |
| C98.4 · `fb3f552`, `32459da` | [Lab TLS](../../crates/posql-postgres/src/catalog_lab/blocks.rs) kiểm T98.02 theo Id và DeliveredDay cả hai chiều. Với đơn 101, ASC theo ngày rồi Id cho NULL, DESC theo ngày rồi Id cho 5. COUNT nhận 0 và 1.001, kiểm ép kiểu ở 2.147.483.647 và SQLSTATE 22003 khi vượt một đơn vị. Giữ 21000 cho scalar cũ nhiều hàng. |
| C98.5 · `32459da` | Thử thêm cột, kiểm hai epoch không nhận plan của nhau, từ chối reload chéo format. Mở phiên mới bằng catalog v7 trên cùng fixture, đọc đúng câu cũ và từ chối dạng mới. D kiểm quay lui bằng binary G9.7 đã ghim ở bản ghép. |

**PG-98 và CACHE-98.** [Bộ kiểm Rust](../../crates/posql-postgres/src/catalog/blocks/tests.rs) có mẫu tạo độc lập với compiler. Trên PG 17.12 với bảy bảng tổng hợp, 12 biến đổi trang rỗng bị chặn mỗi ca hai lần, gồm tráo hai Id trong chính SQL đích để kiểm RowDescription. Bảy thay đổi quyền và cấu trúc gồm thu SELECT, đổi typmod, thu quyền trên nguồn scalar, cấp quyền ghi cột ẩn, đảo PK, FK chưa validated và đổi nullable. Mỗi thay đổi phải làm probe và hai lần đọc thất bại, sau khôi phục phải đọc đúng.

**LIFE-98.** Đạt 1.000 hàng sau nối. Dòng 1.001 gây lỗi dù chỉ có một cha. 512 hàng × 2.048 byte vừa đúng 1 MiB, hàng 513 gây lỗi. Khi bên nhận bỏ kênh đang đầy, adapter dừng và giải phóng khóa. [Chủ fixture](../../tests/clients/orm/pg98.py) xác nhận hai lần chờ khóa bảng con trước hủy và timeout, 32 lần một reader TLS rỗi không giữ khóa hoặc giao dịch, cuối cùng còn 0 phiên. A kiểm hủy, đóng kết nối và token cuối trên TDS. Kết quả đọc dở phải bỏ toàn bộ nếu có lỗi muộn.

**Xử lý review.** [Báo cáo kế hoạch a41478b](https://github.com/OrgGem/posql/blob/a41478b32db45c1ea6077f718b04be43f557c55b/REVIEW.md), góp ý 2. `Checked.scoped_counts` đã có trong [read_rows ở nền](https://github.com/OrgGem/posql/blob/a5db7130dcec62b4dd35f54f2ff4a7da55ae93fd/crates/posql-postgres/src/lib.rs#L420-L458). C dùng lại cho COUNT theo cha. Ca `count_routes` ở `32459da` chạy BlockPlan → ScopedPlan → COUNT toàn câu → ScopedPlan → BlockPlan cùng phiên. Số hàng lần lượt 6, 6, 1, 6, 6. Lặp ngay mỗi lệnh cho cùng tên statement, đổi đường tạo tên mới, tổng cộng năm lần prepare và năm lần dùng lại.

[Báo cáo G9.7 73a98d1](https://github.com/OrgGem/posql/blob/73a98d1c73a44d156c6942890c05ab7b9236f68f/REVIEW.md), góp ý 1–2. [Bộ kiểm ReadProof](../../crates/posql-postgres/src/catalog/read.rs) dùng chung hằng kích thước mảng và cận kiểm trước truy cập tại `a461c71`. Bổ sung [hai ca tại 7075073](../../crates/posql-postgres/src/catalog/read/tests.rs) cho hai nút cha khác nhau dùng chung con và biên 128/129 nút, sâu 16/17.

**Chạy lại** từ gốc checkout sạch với cache Cargo và image PostgreSQL đã ghim. Luồng C chạy 68 test Rust ở mỗi cấu hình. Trong 11 test cần fixture riêng khi bật đủ feature, lệnh dưới chạy test G9.8. D điều phối các test mốc trước trên bản ghép. [Kiểm ngoại tuyến](../../tests/clients/orm/verify_c98.py) so SHA, hash đầu vào và các mốc đồng bộ. Đã thử sửa riêng mười trường hợp gồm trộn SHA, sai kiểu, lặp khóa JSON, mất mốc, sai attnum, thứ tự NULL và số hàng.

```bash
cargo fmt -p posql-postgres --check
cargo clippy --locked --offline -p posql-postgres --all-features --all-targets --no-deps -- -D warnings
cargo test --locked --offline -p posql-postgres --lib
cargo test --locked --offline -p posql-postgres --lib --all-features
out=$(mktemp -d)
POSQL_LAB_PIN_PG=1 python3 -B tests/clients/orm/pg98.py --out "$out/pg98.json"
python3 -B tests/clients/orm/verify_c98.py --sha "$(git rev-parse HEAD)" "$out/pg98.json"
```

**Giới hạn.** C kiểm cấu trúc từ B và đối chiếu với PostgreSQL. Compiler vẫn chịu trách nhiệm phát đúng SQL cho từng biểu thức. Giữ hoãn PERF-08 và 207 đường, staging mở 0/11.

## Bàn giao G9.7

**Review kế hoạch [ff7e936](https://github.com/OrgGem/posql/blob/ff7e936ad05cda8edc548932297dad68b105b088/REVIEW.md), ý 2.** [Kiểm độc lập](../../crates/posql-postgres/src/catalog/read/tests.rs) trên `226528c` đã chạy `unique_lookup_requires_every_non_nullable_pk_under_and` và `grouped_page_covers_the_group_keys_and_all_inputs_of_having`. Trong cả hai ca, đổi riêng miền trang thành `Join` bị từ chối. Kiểm thêm khi sửa giá trị TOP, thay thành phần PK hoặc cắt khóa nhóm. Adapter dùng chứng cứ và snapshot, không gọi lại resolver của B.

**Đối chiếu ở S6.** Đã nhận kiểu lõi và compiler B `ffeaa4d` tại `0181637`. Bản tích hợp `226528c` đạt kiểm PG-97 qua PostgreSQL 17.12 và TLS. D xác nhận 30 lần rỗi không giữ khóa và dọn hết phiên, gồm hủy và timeout khi chờ khóa. Kết quả CASE đi qua Tedious giữ metadata khi bind 7, NULL và 0. [Tình trạng review và bản ghép](../status.md#đồng-bộ-review-g97).

**Đã kiểm chức năng tại `g97/c-postgres@509e170` ngày 28-12-2026.** Nền `plan/g9.7@5c7e8be`, core D `b66ad4a`, catalog B `db55bc7`. Đã nhận các thay đổi compiler S0–S4 của B qua `c041c55`, `7da668a`, `a524a02`, `1a5e3a3` và `58f04c8`. [Giới hạn](../g9.7.md#giới-hạn-kế-hoạch-và-review) · [ADR 0013](../decisions/0013-g97.md) · [CHG-014](../coordination.md#chg-014) · [Sổ nhánh](../status.md#đồng-bộ-review-g97).

| Việc và commit C | Hành vi đã kiểm |
|---|---|
| C97.1 · `a56fc3d`, `57d09be` | [Adapter](../../crates/posql-postgres/src/catalog.rs) giữ đường cũ trên v7. [Bộ kiểm Rust](../../crates/posql-postgres/src/catalog/read.rs) kiểm rừng biểu thức có thứ tự, chặn vòng lặp, nút thừa, tham chiếu sai, độ sâu trên 16 và số nút trên 128. Dưới khóa PG, dựng lại nguồn cột theo lần xuất hiện, kiểu, quyền, NULL sau JOIN, vị trí và vai trò tham số. |
| C97.2 · `a56c6ca` | So tiền tố có ký tự đặc biệt, Unicode, khoảng trắng, chuỗi rỗng và giới hạn UTF-16. Kiểm cột ẩn, decimal(12,2), quyền tìm theo tiền tố và khóa trang. [Khóa statement](../../crates/posql-postgres/src/prepared.rs) chứa chứng cứ cấu trúc, loại, digest và epoch. Dùng lại khi thay giá trị, kiểm lại quyền và đọc được thay đổi dữ liệu trên cùng phiên. |
| C97.3 · `b7b9fe2` | Kiểm đủ thành phần PK dưới AND, cấm dùng slot TOP làm điều kiện hoặc thay bằng khóa ngoại. Gốc EXISTS phải có đúng một bit, kể cả khi con rỗng. [Ca sai có chủ đích](../../crates/posql-postgres/src/catalog/read/tests.rs) gồm thay slot hằng, nguồn ẩn, miền trang và kiểu. |
| C97.4 · `076a92c` | Kiểm khóa sau nhóm, HAVING và điều kiện đếm, gồm cột bù NULL bên phải LEFT JOIN. Kiểm hai nhóm đồng hạng và giá trị 0 với khách chưa có đơn. Mô phỏng vượt int32 ở phép ép kiểu COUNT trong PG, quan sát SQLSTATE `22003` và xác nhận adapter chỉ trả lỗi đã làm sạch. |
| C97.5 · `509e170` | [Lab TLS](../../crates/posql-postgres/src/catalog_lab/reads.rs) kiểm 9 lần thay đổi quyền hoặc schema, mỗi lần phải chặn cả khi còn statement và sau khi xóa cache rồi khôi phục được. Thay riêng OID buộc prepare mới, thay riêng attnum từ 4 lên 6 làm mô tả cũ bị từ chối. Hai phiên khác epoch không nhận kế hoạch của nhau. Đồng bộ với B để giữ giới hạn IN dưới NOT là 16 mục. |

**Kết quả lab C.** 57 test Rust đạt. Trong 10 test cần fixture riêng, [pg97.py](../../tests/clients/orm/pg97.py) chạy `catalog_lab::reads::postgres_format_seven` với PostgreSQL 17.12 tạm qua TLS. Chín test mốc cũ thuộc bộ hồi quy bản ghép do D điều phối. Tổng cộng 30 lần kiểm chỉ còn một reader TLS rỗi, không giữ transaction hoặc khóa. Hai lần xác nhận PG đang đợi khóa trước khi hủy qua TLS hoặc hết hạn tại PG. Kiểm dừng khi bên nhận bỏ kênh đầy, 1.000/1.001 hàng và trần 1 MiB theo kích thước ROW. Đóng phiên còn 0 kết nối reader. [Bộ kiểm ngoại tuyến](../../tests/clients/orm/verify_c97.py) so dấu vết các bước, kiểu, danh tính bảng và SHA-256 đầu vào.

**Review nội bộ sau S5.** Trên `d464ec0`, cờ NULL của CASE nhiều nhánh phụ thuộc giá trị hiện tại của tham số ở THEN hoặc ELSE. Điều này cũng làm đổi khóa statement giữa hai lần bind cùng kiểu. B `ffeaa4d` tách `ReadOp::Literal` và `ReadOp::Slot`. C `58e49ca` xác nhận hằng int bắt buộc có giá trị và tham số đặt tên luôn có thể NULL theo [ADR 0009](../decisions/0009-g93.md). Tra cứu duy nhất vẫn kiểm giá trị khóa khác NULL. Hai test mới kiểm metadata, từ chối chứng cứ sai và giữ cache khi đổi 7 → NULL → 0. Trên bản sao riêng gồm `d464ec0` cùng hai sửa đổi B và C, 59 test Rust đạt, Clippy sạch, PG-97, CACHE-97 và LIFE-97 qua TLS đạt cả 30 lần kiểm phiên rỗi và bộ kiểm ngoại tuyến.

**Giới hạn của chứng cứ.** Compiler Rust chịu trách nhiệm ghép SQL với đúng kiểu kế hoạch. C kiểm lại các nút và phụ thuộc của `ReadProof` khi có. Nếu mã nội bộ tự xóa toàn bộ `CatalogPlan.read`, một số truy vấn không phân trang chỉ chiếu cột trực tiếp có thể trùng cấu trúc kế hoạch cũ. Kiểm nguồn và quyền PG vẫn chạy. Client TDS không thể sửa trực tiếp kế hoạch. Khi hợp nhất hai đường dịch, nên phân biệt bằng kiểu Rust để kế hoạch mới luôn mang chứng cứ bắt buộc.

**Chạy lại từ gốc repo** trên nhánh tích hợp có cả B `ffeaa4d` và C `58e49ca`, với Rust theo toolchain, cache Cargo và image `postgres:17-bookworm` ở bản 17.12. Commit C phụ thuộc kiểu mới ở B.

```bash
cargo fmt -p posql-postgres --check
cargo clippy --locked --offline -p posql-postgres --all-features --all-targets --no-deps -- -D warnings
cargo test --locked --offline -p posql-postgres --lib --all-features
out=$(mktemp -d)
POSQL_LAB_PIN_PG=1 python3 -B tests/clients/orm/pg97.py --out "$out/pg97.json"
python3 -B tests/clients/orm/verify_c97.py "$out/pg97.json"
```

**Bàn giao.** D lưu báo cáo `pg97.json` trên đúng SHA ứng viên, ghép với bằng chứng lỗi trên dây từ A, ba client và diễn tập quay lui v6. [Review cũ `0c75073`](https://github.com/OrgGem/posql/blob/0c750736237c0864a45ddc5bc227a8e51d0f401f/REVIEW.md) khớp `g96/c-postgres@4d8d61a`, xác nhận hai góp ý G9.6 đã xử lý. Tiếp tục theo dõi `review/g97/c-postgres` chỉ đọc sau khi nhánh nguồn được push. Hoãn PERF-08 và 207 đường, giữ staging mở 0/11.

## Bàn giao G9.6

**Kết quả C trên bản ghép `b33ee2c` ngày 28-12-2026.** Cả chín test cần PostgreSQL đã được chạy trong các fixture chuyên biệt. Trên format 6 có 23 điểm đồng bộ kiểm trạng thái rảnh không giữ khóa, gồm cả chuỗi đổi kiểu và khôi phục khi cache nóng ở `e515155`. Thu đủ 16 cây generic và custom. D lưu `pg96.json` và `plan-96-{S,M,L}.json` ở `docs/evidence/g9/b33ee2c/g9.6/` trên nhánh tích hợp. C giữ kiểm quyền và đổi OID độc lập. Điều tra R36 tiếp bằng kế hoạch thật của LEFT JOIN và thời gian chờ tại PG. Không suy nguyên nhân từ số đo O42/R42.

**Đã phục hồi mã và bộ kiểm ngày 28-12-2026.** Nền `plan/g9.6@1d0960a`, core D `a509cda3`, catalog B `775532c7`. C mở format 6 không trang tại `5917e13e`, bổ sung worker PG tại `e13095a8` và kiểm cấu trúc trang ở `a9bfb05a`. Khi đọc chéo, B phát hiện có thể đổi TOP sang một slot int hợp lệ của WHERE. C đã buộc TOP ở slot đầu và bổ sung ca âm tại `f18e2bbc`. Đã nhận compiler qua B S4 `3710ec4a` tại `c7611fad` để tích hợp lab `1289f295`. [Giới hạn](../g9.6.md#giới-hạn-kế-hoạch-và-review) · [ADR 0012](../decisions/0012-g96.md) · [C96.1–C96.5](../g9.6.md#công-việc-theo-luồng) · [Sổ review](../status.md#đồng-bộ-review-g96).

**Kiểm lại trên `g96/c-postgres@ccf703e4`.** Đạt 48 test Rust của adapter, 9 test của crate đo tải, fmt và Clippy. Chín test PostgreSQL cần fixture riêng. Tệp [lab Rust](../../crates/posql-postgres/src/catalog_lab/paging.rs) và [trình chạy](../../tests/clients/orm/pg96.py) có SHA-256 khớp bản trước khi đổi máy. Cần chạy lại các phép thử PostgreSQL qua TLS và [trình kiểm ngoại tuyến](../../tests/clients/orm/verify_c96.py) trên ứng viên mới để chốt kết quả. Hoãn PERF-08 và 207 đường. Staging mở 0/11.

| Việc | Hành vi cần giữ và điểm giao |
|---|---|
| C96.1–2 · PG-96, JOIN-96 | [Kiểm trang](../../crates/posql-postgres/src/catalog/paging.rs) giới hạn định dạng, kiểu, slot và miền. Sau khi khóa và kiểm quyền, PK, FK, OID và attnum, adapter dựng lại tập khóa phủ từng lần xuất hiện. Chỉ suy đẳng thức từ cạnh INNER. Hai alias cùng bảng vẫn cần chứng minh riêng. TOP 0 và OFFSET cực đại vẫn kiểm đủ metadata. |
| C96.3 · CACHE-96, SCOPE-96 | Nhóm phải phủ đủ khóa ẩn. DISTINCT yêu cầu đúng tuple. EXISTS chỉ nhận một con trực tiếp và slot trang ở gốc. [Khóa cache](../../crates/posql-postgres/src/prepared.rs) giữ cấu trúc trang, chiều, vị trí slot và cờ lớp bọc. Đổi giá trị và thứ tự khai báo RPC giữ cùng statement. Đổi 2 → 1 → 2 slot, TOP sang OFFSET, ASC sang DESC hoặc DISTINCT trực tiếp sang lớp bọc đồng nhất đều prepare lại. Ba lần đọc R37 đầu dùng cùng statement, ba generic plan và không dùng custom plan. |
| C96.4 · LIVE-96, STREAM-96 | Kiểm cả lần cache nóng và lần đã bỏ cache khi đổi thứ tự PK ghép, FK chưa xác thực, quyền ghi cột chỉ dùng sắp xếp, typmod, nullable, mất SELECT hoặc FK của bảng trong EXISTS. Bảy ca đều phải bị chặn và khôi phục được. Đổi OID buộc prepare mới, hàng kế thừa bị loại. Đổi riêng attnum cùng OID khiến RowDescription cũ bị từ chối, lần đọc sau thành công. Hai phiên khác epoch từ chối kế hoạch của nhau. |
| C96.4 · Giao A và D | Sau chèn và xóa giữa các lệnh, cùng statement thấy dữ liệu mới. Tập 1.001 hàng trả các trang 1.000, 1 và 0. Câu không trang lỗi sau 1.000 hàng. Mô phỏng tràn COUNT trả SQLSTATE `22003`. Ngắt bên nhận khi kênh đầy vẫn khôi phục phiên được. Cả 23 lần đồng bộ phải chỉ còn một reader TLS rỗi, không transaction hay khóa, kết thúc 0 phiên. A kiểm ATTENTION, reload và kết nối TDS. D kiểm tra chuỗi trang đầy đủ, hai image và quay lui. |
| C96.5 · PLAN-96, BENCH-96 | [Worker Rust](../../crates/posql-bench/src/postgres.rs) đọc [SQL PG đối chứng](../../tests/performance/fixtures/) với bind int4, kiểm nhãn và kiểu trang, so từng hàng. [Chẩn đoán](../../crates/posql-postgres/src/catalog_lab/paging/plans.rs) chạy EXPLAIN EXECUTE trên chính statement mà adapter chuẩn bị và dùng lại. Bộ đếm generic/custom lần lượt từ 2/0 lên 3/0 rồi 3/1. D lưu hồ sơ S6 và chấm BENCH-96 riêng. |

**[Review C `44a2f88`](https://github.com/OrgGem/posql/blob/44a2f888a5094205d659d7b1e0bdf5a3b7d63b34/REVIEW.md) trên `f3aee9e`.** Hai góp ý không chặn tích hợp.

1. [`verify_keys`](../../crates/posql-postgres/src/catalog/paging.rs) ghi chú liên hệ với [`prove_join`](../../crates/posql-compiler/src/catalog/resolve/relational/page.rs). Nếu sửa luật suy khóa của ADR 0012, B và C phải cập nhật đồng thời. C vẫn tính lại độc lập dưới khóa PostgreSQL.
2. PG-96/CACHE-96 trước đây thay OID và `attnum` cùng lúc. [Ca O42](../../crates/posql-postgres/src/catalog_lab/paging.rs) mới đọc hai hàng hai lần bằng cùng statement rồi đổi riêng `quantity` từ int4 sang int8. Cả lần có cache và lần sau khi xóa cache phải báo lỗi catalog, trả 0 hàng và dọn statement. Sau khi khôi phục int4, hai lần đọc phải dùng chung một statement mới. Thay bảng giữ nguyên kiểu và `attnum=4` phải làm mới statement khi OID đổi. Sau đó chỉ đổi `attnum` từ 4 sang 6 trên cùng OID. [Trình kiểm](../../tests/clients/orm/verify_c96.py) đối chiếu cả năm trạng thái và 23 lần đồng bộ, tăng hai lần so với bản cũ. D cần thu lại `pg96.json` cùng ba hồ sơ PLAN-96 trên bản ghép.

**Kiểm sau review trên nhánh C.** Đạt fmt, Clippy với `-D warnings` và 48 test Rust với `catalog-lab`. D đã chạy lại chín test cần PostgreSQL trên bản ghép. Kiểm riêng hàm `functional` bằng dữ liệu giả lập cho kết quả chấp nhận mẫu đủ và từ chối bảy mẫu sai về kiểu, OID, `attnum` hoặc thiếu mốc đồng bộ.

**SCOPE-96 · Góp ý 3 của [review kế hoạch `d1343dd`](https://github.com/OrgGem/posql/blob/d1343dd/REVIEW.md) trên `1d0960a`.** C đã kiểm [test Rust cho EXISTS hai tầng](../../crates/posql-postgres/src/catalog/paging/tests.rs) tại `a52e752e`. Cây Customers → Orders → OrderLines vẫn hợp lệ khi không phân trang. Khi gắn cùng `PageSpec` hợp lệ của truy vấn chỉ có một con, adapter từ chối trước khi mở giao dịch PG, dù khóa và slot ở gốc đều hợp lệ. Đây là phép kiểm kế hoạch nội bộ, bổ sung cho ca từ chối T-SQL của B.

**Quan sát lịch sử từ lab ngày 27-12 trước khi đổi máy.** Trên PostgreSQL 17.12, 16 cây của R42 và O42 gồm generic và custom cho trang sâu S/M/L và trang đầu L. Mỗi lệnh trả đúng cùng 100 hàng. Ở trang sâu, cả hai lệnh đọc lần lượt 1.700, 15.900 và 159.900 hàng từ `order_lines`. Tại L, mỗi lệnh dùng 2.111 lượt trúng bộ đệm ở trang sâu, 7 ở trang đầu. Không thấy Sort hay ghi tệp tạm. Với R42, Merge Join trả 100 hàng nhưng phía Orders bỏ qua 79.999 hàng khi lọc. Mốc khóa do client cung cấp chưa bảo đảm chi phí đọc độc lập với độ sâu. Không bắt buộc PostgreSQL chọn dạng scan cụ thể khi chạy lại.

**Tái hiện.** D tạo cả bốn tệp trên cùng ứng viên cuối. Trình kiểm đối chiếu SHA-256 đầu vào, các thay đổi quyền và schema, số phiên còn lại, đủ 16 cây, kiểu và giá trị bind.

```bash
set -euo pipefail
out=$(mktemp -d)
python3 -B tests/clients/orm/pg96.py --out "$out/pg96.json"
for pair in S-1000 M-10000 L-100000
do
  python3 -B tests/clients/orm/pg96.py --plans --orders "${pair#*-}" --out "$out/plan-96-${pair%-*}.json"
done
python3 -B tests/clients/orm/verify_c96.py "$out"
```

## Bàn giao G9.5

**[Chức năng S6 đạt trong lab](../g9.5/results.md) tại `g95/integration@7aa2d04`.** Nhánh `g95/c-postgres@0548f77`. Trên PostgreSQL 17.12 qua TLS, C đã kiểm sáu ca thay đổi cấu trúc hoặc quyền rồi khôi phục. Đổi OID buộc chuẩn bị lại SELECT. Cùng một SELECT được dùng lại ba lần khi thay giá trị bind cùng kiểu, kể cả NULL. Scalar nhiều hàng trả SQLSTATE `21000`, tương ứng 50002 trên TDS. Bộ kiểm PG kết thúc với 0 phiên reader.

**[BENCH-95 chưa nghiệm thu](../g9.5/comparisons.md).** C nhận SQL và kiểu bind từ B, so kế hoạch generic và custom của các mã D đánh dấu. Ghi số vòng SubPlan, bộ đệm và thời gian PG theo đúng cỡ dữ liệu. Cùng A kiểm khóa và giao dịch sau hủy. Tiếp tục hoãn 207 đường PERF-08. Staging mở 0/11.

[Giới hạn](../g9.5.md#giới-hạn-kế-hoạch-và-review) · [ADR 0011](../decisions/0011-g95.md) · [Chuyển bước](../g9.5.md#trình-tự-ghép) · [Sổ review](../status.md#đồng-bộ-review-g95).

**Kiểm riêng trước khi ghép.** Nhánh `g95/c-postgres` bắt đầu ở `plan/g9.5@7ad398f`. Dùng core `e4ff764`, fixture D `d7f0b54`, catalog B `81b3856` và compiler B qua `2b2b0ae`. C mở format 5 ở `c9d56e8`, đo metadata ở `b313c4d`, kiểm cây SELECT ở `3f24b87` và bổ sung lab ở `de1b272`.

| Phạm vi | Kết quả và điều cần giữ khi ghép |
|---|---|
| C95.1 · BASE-95, MAP-95 | [PG 17.12 qua TLS](../../crates/posql-postgres/src/catalog_lab/scoped.rs) giữ OID bảng và attnum của cột trực tiếp qua một và hai CTE. Scalar, MAX và COUNT đều không có nguồn trong RowDescription. Ba phép đọc trả 5, 4 và 3 hàng, mỗi phép có thêm lần trả rỗng. OID kiểu 23 và typmod −1 ở cả sáu lần. |
| C95.2 · PG-95, SCALAR-95 | [Adapter](../../crates/posql-postgres/src/catalog/scoped.rs) nhận cây đã kiểm cấu trúc của D, khóa từng bảng vật lý một lần, kiểm quyền, PK và từng FK trước khi trả hàng. Danh sách phụ thuộc phải khớp cả cột lọc, khóa tương quan và nhóm theo thứ tự phạm vi của B. Kiểm nguồn và NULL qua từng ordinal CTE. COUNT của từng scalar hoặc nhóm phải trả int4 không âm, dù metadata cho phép NULL. |
| C95.3 · CACHE-95 | [Khóa SELECT](../../crates/posql-postgres/src/prepared.rs) chứa toàn bộ cây, kiểu bind, metadata, SQL, phiên bản, epoch, digest và chuỗi OID kể cả OID trùng. [Thử từng trường độc lập](../../crates/posql-postgres/src/prepared/scoped_tests.rs). Thay giá trị hoặc NULL cùng kiểu giữ được statement. Lỗi bất kỳ xóa cả hai statement của phiên. |
| C95.4 · LIVE-95, STREAM-95 | A theo dõi ATTENTION, rớt client, SIGTERM, thay snapshot và trạng thái `/ready`. D đối chiếu OID, dữ liệu và phiên PG sau BACK-95. C kiểm riêng adapter, giao dịch đã kết thúc và khóa đã nhả ở mỗi lần đổi fixture. |
| C95.5 · BENCH-95 | [Chẩn đoán riêng](../../crates/posql-postgres/src/catalog_lab/scoped/plans.rs) dùng `EXPLAIN EXECUTE` trên chính statement do adapter Rust chuẩn bị. Đọc bộ đếm generic/custom của PostgreSQL trước và sau. Chỉ giữ cây và số liệu, bỏ biểu thức chứa tham số. D đối chiếu bằng worker PostgreSQL riêng và chấm BENCH-95 theo lịch đã khóa. |

**Kết quả trên `de1b272` ngày 26-12-2026.** Đạt 39 test Rust, `fmt` và `clippy -D warnings`. Tám test riêng cần fixture. Bộ G9.5 chạy bằng lệnh bên dưới, các bộ cũ do D chạy trên bản ghép.

- Hai phiên đọc song song theo hai chiều Orders ↔ Shipments. Truy vấn ngoài rỗng vẫn bị chặn khi bảng bên trong mất PK, FK chưa xác thực, FK sai đích, sai kiểu cột, mất SELECT hoặc nhận quyền ghi gián tiếp. Từng thay đổi được khôi phục và đọc lại. Thay OID của Shipments, chuyển attnum của OrderId từ 2 sang 1, thêm bảng con có dữ liệu. Lệnh mới bỏ qua hàng kế thừa và chuẩn bị lại SELECT. Phiên cũ và mới từ chối kế hoạch khác epoch.
- Với một SELECT đã chuẩn bị, ba lần đổi giá trị gồm NULL đều dùng lại cùng statement. Scalar Quantity cho đơn 104 trả NULL, 102 trả 1 và 101 gây SQLSTATE `21000`. Ca tràn COUNT dùng giá trị mô phỏng, PG báo `22003`. Kết quả 1.000 hàng đạt, hàng 1.001 báo lỗi. Ngắt đầu nhận lúc hàng đợi đầy rồi đọc tiếp được qua phiên đã dọn. Không còn phiên reader sau khi thoát.
- Trên M với 10.000 đơn, cả kế hoạch generic và custom của R32 thực hiện 10.000 vòng SubPlan qua `order_lines_pkey`, R34 thực hiện 1.000 vòng qua `shipments_order_id`. Hai câu lần lượt trả 500 và 1.000 hàng. B chuyển thông tin này vào phân tích chi phí khi có cảnh báo. R16 và R17 lần lượt trả 501 và 900 hàng. Chẩn đoán này chỉ đối chiếu cấu trúc, số vòng và khả năng dùng lại statement. Đánh giá tốc độ dựa trên BENCH-95 của D.

**Review kế hoạch.** Đã đối chiếu `review/plan/g9.5@d7d9263` với `7ad398f`. [Test phân luồng](../../crates/posql-postgres/src/catalog/scoped/tests.rs) bổ sung các trường hợp trộn `scoped` với `relation`, với cả `relation` và `join`, giữ ca trộn riêng `join`. Khi bỏ cây mà vẫn còn ordinal `Scoped`, kế hoạch phải bị chặn dù có `relation` hợp lệ. Với cây hợp lệ, kiểm cả cột thứ hai khi bị thay bằng ordinal trùng hoặc nguồn kiểu cũ. Các nhánh xử lý hiện tại đã có điều kiện từ chối. D đã kiểm các ca mới trên bản ghép.

**Lặp lại bằng [pg95.py](../../tests/clients/orm/pg95.py).** Từ gốc repo với image lab PG 17.12, Rust 1.95.0 và cache Cargo. Mỗi lần chạy Python dựng PG riêng. Tùy chọn `--plans` dùng 1.000, 10.000 hoặc 100.000 đơn trên format 5. Chạy ngoài các cửa sổ đo.

```bash
cargo test --locked --offline -p posql-postgres --all-features
python3 -B tests/clients/orm/pg95.py --describe --out target/g95-describe.json
python3 -B tests/clients/orm/pg95.py --out target/g95-reader.json
python3 -B tests/clients/orm/pg95.py --plans --orders 10000 --out target/g95-plans.json
```

## Bàn giao G9.4

**Bản ghép `4183949`.** [Chức năng đạt trong lab, BENCH-94 còn mở](../g9.4/results.md). Chủ trì chẩn đoán R16 và R17 trên L, tách chi phí quét PG, chờ hàng và truyền kết quả. Không chỉnh timeout để làm mất cảnh báo.

**26-12-2026 · Đã kiểm adapter trên PostgreSQL 17.12 qua TLS.** Nhánh `g94/c-postgres` từ `plan/g9.4@d29c78c`. Các thay đổi chính của C tại `1d09470`, `661d02d`, `521d408`, `5c45992` và `f5c8b47`. D tích hợp đường đọc Rust trực tiếp tại `a344031`. Bộ chẩn đoán riêng ở `8eea783`. [Giới hạn](../g9.4.md#giới-hạn-kế-hoạch-và-review) · [CHG-011](../coordination.md#chg-011) · [ADR 0010](../decisions/0010-g94.md) · [Nghiệm thu](../g9.4/acceptance.md).

| Mã và ca | Đã kiểm và phần bàn giao |
|---|---|
| C94.1 · MAP-94 | B nhận [kiểm catalog](../../crates/posql-postgres/src/catalog.rs) trên sáu bảng. Chín lần gây sai khác rồi sửa lại bao gồm thiếu hoặc đảo PK ghép, FK chưa xác nhận, FK tự nối giả, đổi đích FK, CHECK sai cột, sai scale, thu SELECT và cấp UPDATE gián tiếp. Mỗi lần cả probe và truy vấn trên phiên cũ đều từ chối, kể cả nhánh rỗng. Sửa xong cả hai đọc được. |
| C94.2 · PG-94, CACHE-94 | Hai phiên đọc ngược thứ tự nguồn, khóa theo tên vật lý, mỗi bảng một lần. [Bộ kiểm quan hệ](../../crates/posql-postgres/src/catalog/relational.rs) phân biệt từng lần xuất hiện, OID và attnum, đối chiếu hướng FK và bù NULL ở cả cây JOIN. R06 dùng mô tả G9.3 trên format 3, dùng đồ thị trên format 4. Bảng con không làm tăng số hàng. Đổi OID buộc prepare lại, đổi giá trị và NULL cùng kiểu giữ tên statement. SQL vượt 8 KiB không lưu. |
| C94.3 · AGG-94, SET-94 | B nhận kiểm nguồn, kiểu, typmod, nullability và slot kể cả khi kết quả rỗng. Kiểm COUNT(*) và COUNT(cột), HAVING loại cả nhóm ngầm, AVG int âm cắt về 0, hai nhóm 20.000 hàng tại đúng điểm giữa cho ±0,000001. Tràn SUM, tổng trước AVG và kết quả AVG gây lỗi thật với int, bigint hoặc decimal theo từng ca. Riêng tràn COUNT dùng mô phỏng thay vì tạo hơn 2³¹ hàng. Bốn phép tập hợp kiểm thứ tự nhãn trái, NULL bất đối xứng, số lần lặp, mở rộng số nguyên và hai nhánh lớn trước khi loại trùng. |
| C94.4 · LIVE-94, STREAM-94 | A nhận biên 1.000/1.001 trên JOIN và UNION ALL, lỗi sau 1.000 hàng, đóng kênh khi đầy và đọc lại sau rollback. Kiểm phiên cũ và mới từ chối plan sai epoch. Trước mỗi DDL chỉ còn một phiên đọc TLS rảnh, không khóa hoặc giao dịch. Cuối lượt còn 0 phiên. A kiểm ATTENTION, SIGTERM, metadata và biên byte qua TDS thực. |
| C94.5 · [BENCH-94](../g9.4/performance.md) | D nhận [trình đọc PG trực tiếp](../../crates/posql-bench/src/postgres.rs) dùng statement có kiểu theo phiên và chính xác thập phân. [Chẩn đoán riêng](../../tests/clients/orm/diagnose94.py) đã chạy trên bản ghép S5 `8353b3f` với cỡ S. Kiểm 15 câu PG đối chứng ở cả chế độ custom và generic qua TLS với `EXPLAIN (ANALYZE, BUFFERS)`. Theo dõi 32 RPC với Tedious, 12.372 hàng, 17 lần dùng lại SELECT, 30 lần dùng lại statement kiểm catalog. Hai định dạng đều kiểm nhánh CASE bỏ qua và nhánh gây lỗi 50002 trên phiên riêng. |

**Xử lý review.** `review/plan/g9.4@1bdf141` khớp kế hoạch `d29c78c`. [Test khóa cache](../../crates/posql-postgres/src/prepared.rs) đổi độc lập SQL, digest, epoch, OID lặp, thứ tự nguồn, cạnh và phía bù NULL, nhóm, DISTINCT, phép tập hợp, kiểu bind, phụ thuộc, cột kết quả, phép tính và slot. Đổi giá trị giữ nguyên kiểu phải dùng lại statement. Chưa có báo cáo cho SHA nhánh C tại lần kiểm GitHub 14:31 UTC. D theo dõi ở [sổ đồng bộ](../status.md#đồng-bộ-review-g94).

**Chạy lại tại gốc dự án.** `cargo test --locked -p posql-postgres --all-features` đạt 34 test, 7 ca cần môi trường riêng. Clippy với `--all-features --all-targets -- -D warnings` đạt. [Bài kiểm Rust qua PG](../../crates/posql-postgres/src/catalog_lab/relational.rs) chạy bằng `python3 tests/clients/orm/pg94.py --out /tmp/pg94.json`. Sau khi dựng bản Release và cài client Tedious, chạy `python3 tests/clients/orm/diagnose94.py --out /tmp/diagnose94.json` với đường dẫn kết quả mới. Từng phiên chẩn đoán chạy tuần tự vì sự kiện PG không mang ID yêu cầu. Không trộn mẫu bật `POSQL_PROFILE=1` vào các phép so thời gian.

**Giới hạn.** Giữ `SET LOCAL plan_cache_mode = force_generic_plan` cho format 3 một bảng có bind và format 4 có bind. R12.02 và R12.04 xen kẽ trên một phiên, chế độ trở lại `auto` sau COMMIT và ROLLBACK. Các cột cần chứng minh CHECK vẫn ghim `170012`, phải kiểm lại `pg_get_expr` trước khi mở phiên bản PG khác. D nghiệm thu lại trên SHA chung, gồm lịch BENCH-94 và quay lui. Chưa đối chiếu SQL Server hoặc staging, tiếp tục hoãn 207 đường PERF-08.

## Bàn giao G9.3

**[Bản ghép `b439cd3`](../g9.3/results.md).** Bản sửa `bb9747b` đã qua [PG-93](../evidence/g9/b439cd3/g9.3/pg93.json) và [ca TDS](../evidence/g9/b439cd3/g9.3/guards.json) trên cùng nguồn. [Phép thử phiên còn đọc](../evidence/g9/b439cd3/g9.3/overlap93.json) xác nhận rút phiên và hủy trên PostgreSQL thật.

**26-12-2026 · Đã kiểm riêng adapter Rust qua TLS trên PostgreSQL 17.12.** Nhánh `g93/c-postgres` xuất phát từ `plan/g9.3@ef93624`. Nhận kiểu D `2d7ba6d`, [DDL](../../tests/clients/orm/products.sql) cùng dữ liệu `3d98282` và catalog với compiler B `99df4fe`. Mã C tại `ee93b21` và `553ce04`, kiểm tích hợp tại `b71de08` và `605abac`. [Phạm vi](../g9.3.md#giới-hạn-kế-hoạch-và-review) · [ADR 0009](../decisions/0009-g93.md) · [Nghiệm thu](../g9.3/acceptance.md).

| Mã và ca | Đã kiểm và phần bàn giao |
|---|---|
| C93.1 · MAP-93 | [Kiểm catalog](../../crates/posql-postgres/src/catalog.rs) xác minh schema, quyền và miền của mọi cột đã khai báo ở bảng được khóa, gồm cột chỉ lọc hoặc không chiếu trong COUNT. Đã thay bảng dưới tên vật lý có dấu chấm và kiểm mười lần làm sai rồi khôi phục schema, ràng buộc hoặc quyền. Probe và lệnh đọc trên phiên cũ cùng từ chối khi có sai khác |
| C93.2 · NUM-93, TIME-93, BYTES-93 | [Codec](../../crates/posql-postgres/src/codec.rs) tách kiểu bind, lưu và trả về. Đã kiểm NUMERIC tới 38 chữ số, làm tròn ±1,235, từ chối tràn sau làm tròn, ngày và timestamp scale 0–6 ở UTC và Asia/Ho_Chi_Minh, GUID, BYTEA 0–8.000 byte, chuỗi 4.000 đơn vị UTF-16, số gần đúng gồm ±0 và số dưới chuẩn |
| C93.3 · PG-93, CACHE-93 | [Cache từng phiên](../../crates/posql-postgres/src/prepared.rs) dùng lại statement khi đổi giá trị hoặc NULL cùng kiểu. Đã quan sát prepare lại khi đổi n, p, s, miền INT2, OID và phép tính dù cùng SQL. Hai phiên khác epoch từ chối kế hoạch chéo. Đã kiểm CASE, CAST, COALESCE, ISNULL, biểu thức số nguyên, logic ba trị và nguồn giả cả khi rỗng |
| C93.4 · LIVE-93, STREAM-93 | Đã kiểm 1.000 hàng, báo lỗi khi có hàng 1.001. Với 32 cột, 256 hàng vừa đúng 1 MiB, hàng kế bị từ chối. Phiên đọc trở lại rỗi, không giao dịch hoặc khóa còn giữ trước mỗi lần sửa DDL. Không còn phiên PG khi kết thúc. A/D xác minh riêng hành vi ATTENTION, token TDS, NOCOUNT, SIGHUP và SIGTERM trên bản ghép |

**Sửa lỗi nhánh điều kiện.** Trên PG 17.12, lệnh `SELECT CASE WHEN Id>0 THEN 1 ELSE 2147483647+1 END AS Safe FROM dbo.Products WHERE Id=1` đã báo lỗi do PG tính trước nhánh ELSE lúc lập kế hoạch. Với format 3, câu đọc một bảng có tham số hoặc hằng đã bind dùng `SET LOCAL plan_cache_mode = force_generic_plan` trong gói lệnh lấy khóa hiện có. Phạm vi này bao phủ cả điều kiện trong WHERE và phép chiếu lồng nhau. PG-93 xác nhận nhánh bỏ qua không còn báo lỗi với CASE, COALESCE và ISNULL, còn nhánh được chọn vẫn báo tràn. Thiết lập hết hiệu lực khi kết thúc giao dịch. Cần đo riêng tác động tới kế hoạch PG nếu ứng dụng có độ chọn lọc thay đổi nhiều giữa các lần bind.

**Giới hạn bàn giao.** Mẫu [CHECK](../../crates/posql-postgres/src/domains.rs) đối chiếu biểu thức đầy đủ và các phụ thuộc đã ghi nhận, chốt cho PostgreSQL 17.12. Khi cần các mẫu này, phiên bản khác hoặc CHECK khác dạng dù tương đương đều bị từ chối. Cột `legacy_nvarchar = true` giữ kiểm chiều dài khi giải mã. Cột mới phải có CHECK giới hạn UTF-16. C kiểm kiểu và cờ NULL của phép chiếu so với `OutputOrigin`, nguồn và slot mỗi biểu thức, OID, typmod và giá trị thực. B chịu trách nhiệm suy kiểu và khả năng NULL của từng nhánh CASE vì PG không trả lại cây biểu thức. SQL phải do compiler sinh.

**Xử lý [review G9.2 luồng C](https://github.com/OrgGem/posql/blob/353a2b446f3f610d69e3f0bb5447f5d82c3c2763/REVIEW.md).** Báo cáo đúng nguồn `2e535fb`, không có lỗi chặn. C đã chạy lại [pg92.py](../../tests/clients/orm/pg92.py) trong Docker với PG thật. Đã chuyển kiểm `server_encoding` từ vòng lặp từng bảng sang [lúc mở từng kết nối](../../crates/posql-postgres/src/backend.rs) format 2–3 qua ParameterStatus. Ca LATIN1 xác nhận cả probe và kết nối phiên đều bị từ chối, không thay đổi format 1.

**Chạy lại.** Cần Docker với image lab `postgres:17-bookworm` đúng PostgreSQL 17.12. [Bộ điều phối](../../tests/clients/orm/pg93.py) tạo fixture biệt lập, gọi [test Rust](../../crates/posql-postgres/src/catalog_lab/typed.rs) và xác minh dọn phiên. Đã đạt 28 test Rust thường của crate, Clippy với feature, PG-92 và PG-93. Không cộng các ca adapter vào điểm ba client. Hoãn PERF-08, staging mở 0/11.

```sh
cargo clippy --locked -p posql-postgres --features catalog-lab --all-targets -- -D warnings
cargo test --locked -p posql-postgres --features catalog-lab --lib
python3 tests/clients/orm/pg92.py
python3 tests/clients/orm/pg93.py --out /tmp/pg93.json
```

## Bàn giao G9.2

**[D xác nhận bản ghép `addb279`](../g9.2/results.md).** [PG-92, CACHE-92 và COUNT-92](../evidence/g9/addb279/g9.2/guards.json) đã chạy lại. D xác nhận readiness và sáu ca thay đổi hợp đồng trên TDS. Mã 50002 do tràn được kiểm qua mô phỏng, chưa đối chứng SQL Server.

**Kiểm riêng của C trên PostgreSQL 17.12 qua TLS.** [ADR 0008](../decisions/0008-g92.md) và [nghiệm thu G9.2](../g9.2/acceptance.md) áp dụng cho `catalog-v1` với [format 2](../../crates/posql-catalog/src/lab-v2.toml). Format 1 và hai hồ sơ tĩnh tiếp tục nhận tham số int. Các ca này kiểm adapter Rust, không cộng vào điểm của ba client.

| Bàn giao | Hành vi đã kiểm trong lab |
|---|---|
| C92.1 → B, D · CACHE-92 | [Prepared](../../crates/posql-postgres/src/prepared.rs) giữ một SELECT theo kết nối. Khóa gồm nguồn, digest chứa role và database, epoch, cặp khóa JOIN, OID theo thứ tự logic, SQL, kiểu và độ dài khai báo. Kiểm tên statement trong `pg_prepared_statements` và giá trị trả về. Đổi giá trị kể cả NULL giữ statement. Đổi từ 50 lên 4.000 đơn vị UTF-16 hoặc thay OID phải prepare lại. Bind bằng INT4 hoặc TEXT. Chuỗi dài hơn 50 không bị cắt khi so sánh |
| C92.2 → A, D · COUNT-92 | [Đọc kết quả](../../crates/posql-postgres/src/lib.rs) kiểm INT4, metadata nullable, không có OID hoặc số hiệu cột gốc, đúng một số nguyên khác NULL và không âm. Đếm 0, 1, 1.001 hàng đều trả đúng một hàng. Phép ép `2147483648::bigint::integer` trên PG trả SQLSTATE 22003. Một plan chỉ dùng trong test mô phỏng tràn bằng cách cộng hằng trước khi ép kiểu, kiểm lỗi, không phát hàng và phiên đọc lại được. Không tạo hơn hai tỷ hàng. A/D kiểm mã 50002 và DONE trên dây |
| C92.3 → B, D · PG-92 | [Catalog](../../crates/posql-postgres/src/catalog.rs) khóa ONLY theo thứ tự vật lý (schema, bảng) trong giao dịch READ COMMITTED READ ONLY. Đổi tên bảng vùng thành `A.Region` để đảo thứ tự khóa so với JOIN. Đối chiếu cả OID và số hiệu cột của mỗi vị trí chiếu, kể cả kết quả rỗng. Cột bên phải của LEFT cho phép NULL mà vẫn kiểm NOT NULL của cột gốc. Sau hai lần thay bảng, phiên cũ đọc đúng dữ liệu mới |
| C92.4 → A, D · PG-92 và RELOAD-92 | [Backend](../../crates/posql-postgres/src/backend.rs) kiểm toàn bộ snapshot trên kết nối riêng cho startup, readiness và ứng viên nạp lại. Mỗi JOIN kiểm lại hai bảng và FK đã validate theo OID và số hiệu cột hai đầu. Cả probe và truy vấn đều từ chối khi thiếu FK, FK chưa validate, sai bảng đích, sai cột nguồn, mất SELECT từng bên, đổi collation, kế thừa quyền ghi hoặc bỏ NOT NULL bên phải. Khôi phục từng ca đều đọc được. Kiểm thêm cột ở epoch 2, từ chối plan khác digest hoặc epoch, còn 0 phiên sau dọn. A/D kiểm thời điểm công bố, SIGHUP, hủy và HTTP |

**Chạy lại.** [PG-92](../../tests/clients/orm/pg92.py) dựng PG tạm, giữ quyền quản trị ở fixture Python và gọi [test tích hợp Rust](../../crates/posql-postgres/src/catalog_lab.rs) bằng feature `catalog-lab`. Bốn test PG cũ được chạy riêng trong lịch hồi quy của D. Tệp kết quả bên dưới dành cho kiểm riêng. D ghi bằng chứng trên SHA ghép. PERF-08 hoãn, staging mở 0/11.

```bash
cargo test --locked -p posql-postgres
cargo clippy --locked -p posql-postgres --all-targets --features catalog-lab -- -D warnings
python3 tests/clients/orm/pg92.py --out /tmp/posql-pg92.json
```

## Bàn giao G9

**[D xác nhận G9.1](../g9/results.md) · `4271fb7`.** Đổi OID, thu hồi SELECT, cấp thêm UPDATE ở cột ẩn, đổi kiểu và bỏ khóa chính đều được kiểm trên phiên đã đọc. Lúc thay bảng hợp lệ, client nhận dữ liệu mới. Cả hai image ghi nhận `select_hit = 0, 1, 0` qua lần thay OID và phát hiện thay đổi collation, nullability, quyền ghi kế thừa. [Phần bàn giao G9.2](../status.md#bàn-giao-g9). Hoãn PERF-08 và giữ staging mở 0/11.

**G9.1 · Kiểm riêng ngày 26-12-2026.** [Bộ kiểm catalog bằng Rust](../../crates/posql-postgres/src/catalog.rs) dùng cùng quyền và TLS với kết nối thực thi. [Cấu hình lab](../../crates/posql-catalog/src/lab.toml) có hai bảng. Hợp đồng theo [ADR 0006](../decisions/0006-catalog.md) và [ADR 0007](../decisions/0007-resolved-plan.md). [D ghi kết quả đầu cuối theo SHA bản ghép](../status.md#bàn-giao-g9).

| Giao diện | Điều đã kiểm và cần duy trì |
|---|---|
| C → A | `Backend::with_catalog` giữ snapshot bất biến. `probe` kiểm mọi bảng trong một giao dịch trước khi nhận phiên và khi hỏi readiness. Mỗi lệnh chỉ khóa bảng của nó bằng `LOCK TABLE ONLY … IN ACCESS SHARE MODE` trong giao dịch `READ COMMITTED READ ONLY`. Giữ khóa tới khi COMMIT hoặc ROLLBACK. Khi PG từ chối, A trả 50002 và đóng phiên |
| C → B | G9.1 chỉ chiếu cột gốc của một bảng. So OID nguồn của cột, kiểu và typmod khi chuẩn bị kể cả khi truy vấn không có dòng. Các kiểu hiện tại là int4, bool và varchar(50) có collation mặc định. Kiểm thêm trần 50 đơn vị UTF-16 khi đọc. Chỉ bind int4. Từ chối plan không đúng mã bảng, băm snapshot hoặc phiên bản ánh xạ |
| C → D | Kiểm lại quyền và cấu trúc sau khi khóa trước mọi SELECT. Một ô nhớ câu kiểm chung và một ô SELECT trên mỗi kết nối. Khóa SELECT gồm nguồn, băm snapshot chứa vai trò, OID, phiên bản, SQL và kiểu bind. Giá trị bind không nằm trong khóa. Xóa bộ nhớ khi lỗi hoặc hủy. OID thay đổi cần kiểm đạt rồi chuẩn bị lại |
| D → C | D giữ ca đầu cuối LINQ, Dapper và Tedious, dữ liệu chuẩn, quyền cột, thay bảng, sửa khóa chính, thay độ dài và trạng thái phiên. Tạm hoãn PERF-08. Staging mở 0/11 |

**Quyền của role.** Trên PG 17.12, khi chỉ cấp SELECT theo cột, khóa ACCESS SHARE tường minh bị từ chối. Cần cấp SELECT cấp bảng và USAGE trên schema. Compiler chỉ cho phép các cột đã ánh xạ, bao gồm cột dùng để lọc và sắp xếp. Quyền ghi trên bất kỳ cột nào, kể cả cột không có trong catalog, làm bộ kiểm từ chối. Điều này cũng áp dụng cho quyền kế thừa. Hồ sơ này cần bảng thường lưu bền, không bật RLS và không cho role thực thi sở hữu bảng.

**Bằng chứng kiểm riêng.** `cargo test --locked -p posql-postgres` đạt 20 test mặc định. Bốn test PG tích hợp cũ chạy riêng trong lịch của D. Clippy của crate đạt với `-D warnings`. Một chương trình Rust tạm bên ngoài repo đã chạy trực tiếp compiler và Session trên PG 17.12 có tên schema chứa dấu chấm và tên bảng chứa dấu nháy kép. Đọc đúng text Unicode, NULL, bit và trang rỗng. Thay bảng trên phiên nóng đọc được dữ liệu mới. Đổi collation, khả năng nhận NULL, khóa chính ghép, quyền UPDATE kế thừa hoặc chủ bảng đều làm cả probe và truy vấn từ chối. Khôi phục từng thay đổi thì đọc được. Còn 0 phiên PG sau khi đóng. Các kiểm tra riêng này chỉ hỗ trợ chẩn đoán, không tính thêm tổ hợp R01–R03.

**Để G9.2.** Xác minh nhiều nguồn cùng lúc cho JOIN, bind chuỗi, collation khi so sánh và đổi phiên bản catalog trong lúc có phiên cũ. G9.1 nạp một lần khi khởi động. Đổi cấu hình cần khởi động lại.

## Bàn giao G8.1

**[Kết quả bản ghép `44854f0`](../g8.1/results.md).** Đã kiểm hai giới hạn 1.000 và 1.001, rollback, trang trên L và M, thay schema, OID, mất quyền, vai trò và đường hủy. Không suy ra tốc độ thực tế từ việc loại Sort. Hoãn 207 đường. Giữ G7 và staging mở 0/11. Các mốc dưới đây ghi quá trình thực hiện.

**Đã ghép riêng với B.** Theo [kế hoạch G8.1](../g8.1.md), C dùng `posql_core::MAX_ROWS` và chuyển `profile=pg` qua `emit_event`. Giữ [kết quả G8](../g8/results.md) trên `b5d0933` và mốc đối chứng G7 `f31d5a7`. [Staging](../g4/acceptance.md) mở 0/11.

**25-12-2026 · Kiểm riêng trên `7bab455`.** Đạt fmt, clippy, 17 unit test Rust của crate, 10 ca Python G8/G8.1 về kế hoạch PG và 5 băm SQL từ hai binary debug. Trên PG 17.12, 14 cặp EXPLAIN đạt. Thiếu TOP, cả truy vấn thường và truy vấn theo Id giảm từ 5 triệu xuống 1.001 hàng tại gốc lẫn nút quét. Theo SortKey, gốc còn 1.001 hàng, số quét vẫn xấp xỉ 5 triệu, số khối ghi tạm giảm từ 45.607 về 0. Hai hồ sơ cho 8 COMMIT và 14 ROLLBACK đúng dự kiến. Xác minh 0 phiên và 0 khóa thử trong dưới 200 ms ở mỗi bản. Số đo gồm cả thời gian kiểm tra dọn dẹp.

| Việc | Phụ thuộc và cách kiểm | Giao cho luồng khác |
|---|---|---|
| C81.1 · Tuần 1–2 | Cùng B chốt [V2](../g8.1/limits.md), dựng riêng 5 triệu Customers và so EXPLAIN trước, sau | B/D nhận `plans/limits.json`, tách hàng tại gốc khỏi số hàng quét, bộ đệm và ghi tạm |
| C81.2 · Tuần 1–2 | D đặt `posql_core::MAX_ROWS`. C kiểm hàng vượt trần, rollback và dọn phiên. A/D kiểm [phản hồi SqlClient](../../tests/clients/dotnet/PageChecks.cs) | A/B/D nhận `plans/overflow.json`, đủ 1.000 hàng hợp lệ thì thành công, vượt trần báo 50002, giữ mốc trang trước |
| C81.3 · Tuần 1–3 | Chốt cùng B/D băm riêng SQL trực tiếp và SQL compiler. Chạy lại [DATA-08 và PLAN-08](../g8/plans.md) trên SHA chấm | D nhận `plans/direct-sql.json`, cây J1/J2 và kết quả từng trang trước khi chấm REG-08, LOAD-08 |
| C81.4 · Tuần 1–3 | Tách chi phí PG ở ba cặp trượt và kiểm điều kiện làm nóng M. Ghép [LOG-81](../g8.1/operations.md) với A/D | D nhận `diagnosis/pg.json` và kết quả dọn tài nguyên. Tắt chẩn đoán khi [chấm PERF-08](../g8.1/performance.md) |

**C → D.** Thực hiện các lệnh sau từ checkout sạch, với `plans` là thư mục kết quả mới, `g7` là checkout sạch `f31d5a7` và `scratch` là thư mục tạm bên ngoài repo. Tách target của G7, G8 và ứng viên. [Bộ thử G8.1](../../tests/g81_pg.py) lấy G8 từ Git theo SHA đầy đủ, chỉ ghép thêm [module kiểm giới hạn](../../crates/posql-postgres/src/sales/limits.rs) vào bản sao tạm.

```bash
cargo build --release --locked -p posql-postgres --examples
examples="${CARGO_TARGET_DIR:-target}/release/examples"
python3 tests/g81_pg.py --out "$plans" --direct-only \
  --pg-load "$examples/pg_load" --sales-load "$examples/sales_load"
python3 tests/g81_pg.py --out "$plans" --baseline-target "$scratch/target-g8"
python3 tests/g7_pg.py --million --baseline "$g7" --out "$plans" \
  --baseline-target "$scratch/target-g7"
```

**Điểm dừng.** [Bộ kiểm](../../tests/test_g81_pg.py) phân biệt hàng tại gốc với số hàng qua nút quét. Một phiên TLS khác kiểm trạng thái COMMIT hoặc ROLLBACK khi phiên đọc rảnh, hết giao dịch và không giữ khóa. D ghép `overflow.json` của executor với `overflow-client.json` của SqlClient. Đọc riêng `warm.json` sau mười lượt mỗi mẫu J1/J2 trên phiên mới. D chạy lại các ca trên SHA ứng viên, dùng binary Release, kiểm `verify_direct`, `verify_limits` và `verify_million` trước khi chấm. Giữ mọi lần chạy dở. Kết quả kiểm riêng chưa quyết định PERF-08 hay [nghiệm thu chung](../g8.1/acceptance.md).

## Bàn giao G8

**25-12-2026 · [Kết quả bản ghép b5d0933](../g8/results.md).** Đã kiểm lại trên checkout sạch với PG 17.12. [G7](../evidence/g8/b5d0933/lab-20261224/plans/million-before.json) có Sort ở 4/4 trang M, [G8](../evidence/g8/b5d0933/lab-20261224/plans/million-after.json) còn 0/4. Mỗi trang dùng hai Index Scan dưới Nested Loop. Không còn phiên hay khóa. L vẫn có Sort ở `middle1000`. [LOAD-08](../evidence/g8/b5d0933/lab-20261224/sales/result.json) đạt cả 12 cặp.

**C → B/D.** Giữ SQL đối chứng đồng bộ. Phân tích riêng Customers 1.000 một phiên và Sales 256 một hoặc mười phiên, đo lượt trúng bộ đệm, kiểu plan, thời gian PG và hàng đầu. Chưa đổi cache hay tạo thêm chỉ mục. Theo dõi riêng biến động PID và tiến trình song song khi tái hiện sự cố lúc làm nóng M.

### Phạm vi và các bước kiểm thử

**Đã kiểm riêng trên PostgreSQL 17.12.** Mốc kế hoạch là `f8a4a66`. Đối chiếu [CHG-006](../coordination.md), [hợp đồng v0.7](../contracts.md) và [quy trình của C](../g8/plans.md). Giữ `f31d5a7` làm đối chứng G7. Kết quả dưới đây đến từ lần thử trước khi chốt mã. D cần chạy lại trên SHA sạch và tổng hợp [13 tiêu chí](../g8/acceptance.md).

| Việc | Đã kiểm trong lab | Bàn giao |
|---|---|---|
| C8.1 · Dữ liệu | [million_fixture](../../tests/g7_pg.py) dựng 500.000 khách và 1.000.000 đơn trên PG tạm với đúng hai chỉ mục PK. Kiểm hai đơn mỗi khách, đếm cả tập và sau 500.000, SQL đối chứng và SHA-256 của bốn trang | D dùng cùng hàm, `MILLION_PAGES` và `MILLION_SHA256`. Giữ kiểm từng ô trong client |
| C8.2 · DATA-08 | [Sales](../../crates/posql-postgres/src/sales.rs) kiểm lại 12 thay đổi G7, thêm 6 ca thay PK bằng UNIQUE, PK ghép hoặc bỏ NOT NULL sau khi gỡ PK trên từng bảng. Có cả truy vấn có hàng, trang rỗng, TOP 0, K1 và probe. Thứ tự SortKey có NULL và giá trị trùng đúng trên hai hồ sơ | Giữ một statement catalog và tối đa một SELECT. Đổi cỡ dùng lại statement. Đổi OID, hồi phục sau lỗi và dọn khóa vẫn được kiểm |
| C8.3 · PLAN-08 | [Phép thử Rust](../../crates/posql-postgres/src/sales/plans.rs) đối chiếu statement thực trên mỗi bản, đủ 2.512 hàng và 4 mã băm SQL của J1/J2 hai phiên bản. G7 có 4 nút Sort, G8 không có Sort hoặc Incremental Sort trên cả bốn cây. Cả hai kết thúc với 0 phiên và khóa đọc | [G6](../../tests/g6_pg.py) và G7 lưu toàn cây và bộ đệm, chấp nhận Sort trên tập nhỏ. [Kiểm bộ chấm](../../tests/test_g8_pg.py) có nhánh phải, số vòng lặp, thiếu trang và sai mã băm |
| C8.4 · Đối chứng và tài nguyên | [sales_load](../../crates/posql-postgres/examples/sales_load.rs) dùng thứ tự mới trên L. Không thêm chỉ mục hay đổi cache của gateway | D ghim lại băm, kiểm [ngân sách đăng nhập](../g8/admission.md), CAN-08 và dọn phiên. [Đo riêng](../g8/benchmark.md) qua SqlClient, không suy ra độ trễ từ EXPLAIN |

Chạy các lệnh trong [C8.4](../g8/plans.md). Chế độ `--million` cần checkout G7 sạch và thư mục kết quả chưa có `million-before.json`, `million-after.json`. Bộ chạy lấy mã G7 từ Git vào thư mục tạm và chỉ thêm module thử. Tùy chọn `--baseline-target` cho phép dùng lại thư mục biên dịch riêng ngoài checkout G7. Bản làm việc chưa sạch được ghi `dirty=true` và chỉ dùng để chẩn đoán.

**Điểm dừng.** Nếu sai dữ liệu, thiếu khóa, có Sort hoặc Incremental Sort ở một trong bốn cây M của G8 hay còn phiên thử quá hạn, lưu ca vi phạm và báo D trước khi chấm tải. Chạy lại theo [quy trình của C](../g8/plans.md) trên ứng viên mới. Giữ nguyên các hồ sơ lịch sử. [Staging](../g4/acceptance.md) vẫn mở 0/11.

## Bàn giao G7

**C7 đã ghép tại `f31d5a7`.** Mốc kế hoạch là `7e0c527`. Đối chiếu [CHG-005](../coordination.md), [hợp đồng v0.6](../contracts.md), [mẫu S/J/K và bộ F/L](../g7/workload.md) và [ma trận G7](../g7/acceptance.md). [Kết quả G7](../g7/results.md) do D tổng hợp theo SHA. Các phép thử riêng của C chỉ xác nhận đường PostgreSQL.

### C7.1 · Dữ liệu và đối chứng độc lập

[Bộ thử PG](../../tests/g7_pg.py) dựng PostgreSQL 17 tạm, dùng CA riêng và tài khoản đọc `posql_reader`. Hàm `fixture(cid)` nạp lại bộ F, `fixture(cid, large=True)` nạp bộ L. Chỉ bộ G7 tạo Orders. Không cần thay đổi cơ sở dữ liệu của bài thử G6.

| Bảng | Cột vật lý | Ràng buộc và ý nghĩa |
|---|---|---|
| `public.customers` | `customer_id int4`, `customer_name varchar(50)`, `sort_key int4` | Khóa chính đơn customer_id. Name và SortKey cho phép NULL. Giữ collation mặc định của PG |
| `public.orders` | `order_id int4`, `customer_id int4`, `is_paid boolean` | Khóa chính đơn order_id. CustomerId bắt buộc, Paid cho phép NULL. Lab cho phép đơn chưa có khách để thử INNER JOIN |

C đối chiếu bằng `PREPARE` và `EXECUTE` dưới quyền đọc với SQL viết riêng. Mỗi bảng dùng `ONLY`. F có 6 đơn, 5 đơn khớp. Đơn 20 và 25 của cùng khách nằm ở hai trang khác nhau khi lấy 2 hàng. L có 2.502 đơn, 2.501 đơn khớp. K1 trả một hàng chứa số đếm. Mốc J2 là OrderId của trang đã đọc thành công. Giao D đối chiếu từng ô qua SqlClient, gồm cả trang rỗng và khóa biên.

### C7.2 · Kiểm tra trước khi đọc

- [Backend](../../crates/posql-postgres/src/backend.rs) chọn hồ sơ cố định. Mặc định `customers-v1` cần Customers. Với `sales-v2`, probe kiểm cả hai bảng. Nếu Orders mất hoặc sai quyền, readiness của Sales thất bại. Truy vấn Customers đơn vẫn chỉ phụ thuộc Customers.
- [Session](../../crates/posql-postgres/src/lib.rs) từ chối cặp nguồn và phiên bản sai trước khi thực thi. Với `CustomersOrders`, PG khóa `ONLY public.customers` rồi `ONLY public.orders` ở mức ACCESS SHARE trong cùng giao dịch chỉ đọc. Truy vấn catalog xác minh role, quyền, loại bảng, kiểu, PK, độ dài, collation và khả năng nhận NULL. Phải nhận đủ cả kết quả khóa và catalog trước khi gửi SELECT dữ liệu.
- Mỗi lần đọc tra lại OID bằng `to_regclass`, kể cả TOP 0, trang rỗng và câu đếm. Sau khi hoàn tất mỗi trang, giao dịch kết thúc. Trang sau có thể thấy thay đổi đã commit. Chỉ bảo đảm duyệt mỗi khóa đúng một lần trên dữ liệu ổn định.

### C7.3 · Kiểu và statement theo phiên

[Prepared](../../crates/posql-postgres/src/prepared.rs) giữ một statement catalog theo nguồn và tối đa một SELECT bảng có SQL dài tối đa 8 KiB. Khóa so khớp nguồn, phiên bản, bộ OID theo đúng thứ tự, SQL và kiểu bind int4. Đổi giá trị cùng câu SQL dùng lại statement. Chuyển J sang K, đổi nguồn hoặc thay một bảng cùng tên nhưng khác OID buộc chuẩn bị lại SELECT. Không giữ hàng, giá trị bind hay kết luận quyền giữa hai lần đọc. Khi thực thi lỗi hoặc future bị hủy, phiên bỏ cache.

B giao các cột OrderId, CustomerId, Name, RankKey và Paid. C đối chiếu kiểu vật lý trước khi phát hàng. `COALESCE(sort_key, 0)` cho RankKey kiểu int4. Paid đi từ `Option<bool>` sang `Value::Bit` hoặc `Value::Null`, dự trù tối đa 2 byte BITN. A giữ ba trạng thái true, false và NULL. Name giới hạn 50 đơn vị UTF-16. Total dùng `count(*)::integer`. Phép thử PG ép int8 sang int4 ở 2.147.483.647 và 2.147.483.648 kiểm tra riêng biên tràn, không tạo hàng tỷ đơn. Giữ trần 1.000 hàng và 1 MiB ước tính mỗi phản hồi.

### C7.4 · Kiểm thử, dọn tài nguyên và đo tải

Đã chạy riêng trên PostgreSQL 17.12 trong lab. Crate đạt 16 unit test thường, fmt và Clippy. Hai ca Rust đánh dấu `ignored` đều đã chạy qua Python. Ca G6 xác minh lại 6 EXPLAIN, kiểm tra phiên nóng và dọn khóa. [Ca G7](../../crates/posql-postgres/src/sales.rs) kiểm tra hai phiên độc lập, đổi OID từng bảng, đổi mapping, sai metadata, bỏ hàng ở bảng con và ghi 7 EXPLAIN. Bộ thử giữ mọi nhánh ở trang đầu, giữa, rỗng với hai cỡ 256 và 1.000 cùng K1. Chỉ lưu loại nút và số liệu đã lọc.

Trên phiên đã đọc được J2, bộ thử tạo riêng 12 thay đổi về SELECT, quyền ghi cấp cột, kiểu, khóa, nullability của từng bảng, collation của Customers và thiếu Orders. Mỗi thay đổi phải chặn J2 rỗng, TOP 0, K1 và probe Sales. Sau khi khôi phục, probe phải thành công. Bộ thử theo dõi TLS, `pg_stat_activity` và `pg_locks`, kết thúc với 0 phiên thử. A và D dùng [lab G7](../../tests/g7_lab.py) cùng [ca ghi bị chặn](../../tests/g7_stall.py) để kiểm tra ATTENTION, ngắt kết nối và phiên độc lập.

Chạy từ gốc repo sau khi chuẩn bị môi trường trong [README](../../README.md). Chạy riêng các phép đo dài của D trên máy không có tải khác.

```bash
cargo fmt -p posql-postgres --check
cargo clippy --locked -p posql-postgres --all-targets -- -D warnings
cargo test --locked -p posql-postgres --all-targets
cargo test --locked -p posql-postgres --doc
python3 tests/g6_pg.py
python3 tests/g7_pg.py
cargo build --release --locked --example sales_load
```

**Đối chứng LOAD-07.** [sales_load](../../crates/posql-postgres/examples/sales_load.rs) dùng tokio-postgres trên loopback với TLS xác minh CA, một kết nối cho mỗi phiên. Mỗi phiên chuẩn bị trước ba câu cố định K1, J1, J2. [Bộ đo của D](../../tests/g7_load.py) truyền số phiên, giây làm nóng, giây đo và cỡ trang. Mỗi lượt bắt đầu từ K1 và kết thúc khi đọc hết trang rỗng. Với L, tổng là 12 lệnh ở cỡ 256 hoặc 5 lệnh ở cỡ 1.000, đều trả 2.502 hàng gồm hàng đếm. Client báo thời gian cả lượt, K1, từng trang và hàng đầu của mỗi trang có dữ liệu theo microgiây. CPU và RSS của đường trực tiếp thuộc tiến trình client `sales_load`, không gồm tiến trình PostgreSQL.

**Bàn giao cho D.** D ghi riêng số lần prepare trong `probe`, đối chiếu dọn phiên và khóa sau mỗi đường, chấm REG-07 và LOAD-07 theo [lịch và ngưỡng](../g7/benchmark.md). Chưa kết luận hiệu năng từ lần thử nhanh của C. Staging tiếp tục mở ở 0/11. Giữ Q-01, Q-03 và Q-04 cho chủ ứng dụng và vận hành.

### Tối ưu và kiểm tra lại trên `f31d5a7`

- [Executor](../../crates/posql-postgres/src/lib.rs) gửi `BEGIN READ ONLY` và `LOCK TABLE ONLY` trong một batch hằng. Trên cùng kết nối, gửi tiếp câu kiểm catalog theo thứ tự PostgreSQL xử lý. Bỏ một lần chờ phản hồi cho mỗi lệnh đọc bảng. Giữ thứ tự khóa Customers rồi Orders và chỉ gửi SELECT dữ liệu khi đã có cả khóa lẫn kết quả kiểm tra hợp lệ. Mỗi trang vẫn xác minh quyền, kiểu, khóa chính và OID. Cache giới hạn một statement catalog và một SELECT.
- [Vòng đời giao dịch](../../crates/posql-postgres/src/transaction.rs) chỉ COMMIT khi đã đọc đủ hàng. Lỗi thường đợi ROLLBACK. Khi tác vụ bị bỏ dở, phiên sở hữu tác vụ ROLLBACK và phải đợi kết quả trước khi thực thi tiếp. Lỗi dọn khiến phiên ngừng phục vụ. Đóng phiên hủy cả tác vụ dọn và driver. A vẫn gửi yêu cầu hủy riêng qua TLS và đóng phiên TDS bị hủy.
- Đường truyền đăng ký tín hiệu mất client một lần mỗi luồng kết quả. Giữ chỗ trong kênh trước khi đọc hàng tiếp theo. Với chuỗi ASCII tối đa 50 byte, số đơn vị UTF-16 bằng số byte. Các chuỗi khác tiếp tục kiểm giới hạn theo UTF-16. Không thay đổi bộ nhớ cho hàng đợi hoặc giới hạn truy vấn.
- Khi bật `POSQL_PROFILE=1`, `lock_us` gồm BEGIN và LOCK, `begin_us` bằng 0 do không còn chờ riêng. `catalog_us` là phần thời gian kiểm còn lại sau batch. Giữ chẩn đoán ngoài lượt chấm tốc độ.
- Chạy `cargo test -p posql-postgres --locked` và `python3 tests/g7_pg.py` trên PG tạm. [Ca bổ sung](../../crates/posql-postgres/src/sales.rs) cho kênh chứa một hàng, xác nhận cả hai khóa bằng phiên quan sát độc lập, bỏ tác vụ đang đọc và kiểm lại trạng thái idle, không giao dịch, không khóa. Thử riêng lỗi metadata với TOP 0, kiểm dọn trước khi đọc tiếp. D đã đối chiếu g6_pg, CAN-04/06/07, số prepare, REG-07 và LOAD-07 trên cùng SHA. Staging tiếp tục mở.

C đã kiểm 16 unit test và hai ca PostgreSQL thực. Tiếp tục đối chiếu thời gian khóa và trang rỗng.

[forward_rows](../../crates/posql-postgres/src/lib.rs) giữ ngay các chỗ trống hiện có. Khi đầy chỉ chờ một chỗ, chuyển từng hàng ngay khi giải mã. Tắt chẩn đoán thì bỏ tính thời gian từng hàng. Hai ca mới kiểm kênh đầy tám chỗ chỉ nhả một, và nguồn có một hàng rồi chờ, hủy giữa chừng phải trả đủ chỗ. Duy trì kiểm lỗi muộn, giới hạn bộ nhớ, từng quyền và cả hai OID.

**[Kết quả trên `f31d5a7`](../g7/results.md).** Đạt 16 test thường và hai ca PG riêng. Cỡ 256 có 62 lượt, chuẩn bị 186 lần và dùng lại 558 lần. Cỡ 1.000 có 125 lượt, chuẩn bị 375 lần và dùng lại 250 lần. Không thay đổi số ô cache. K1, J1 và J2 dùng cùng nguồn trong phép đo đơn hàng.

## Bàn giao G6

**Bản ghép `22b6e86` · hợp đồng v0.5.** Đối chiếu [kết quả từ checkout sạch](../g6/results.md) và [lệnh tái hiện](../g6/benchmark.md). Các số đo riêng dưới đây dùng để kiểm tra từng thành phần.

**23-12-2026 · C6 · Đã ghép trong lab.** Đã kiểm tra riêng [PLAN-06 và LIVE-06](../g6/acceptance.md) trên PostgreSQL 17.12 tạm với TLS, theo [kế hoạch G6](../g6.md) tại `14f35f4`. [CHG-004](../coordination.md) dùng lại cách thực thi của G5 `316658d`. Thay đổi của C nằm trong bộ thử. Phần chạy thật vẫn có một kết nối PG mỗi phiên, mỗi trang một giao dịch chỉ đọc, kênh tám hàng, kiểm tra quyền và ánh xạ mỗi lần đọc. Staging vẫn mở.

### C6.1 · SQL từ B và kế hoạch thực thi

[Ca Rust](../../crates/posql-postgres/src/pagination.rs) dùng trực tiếp compiler để lập plan cho [trang đầu và trang sau](../g6/workload.md). Khi client gửi mốc trước cỡ, LIMIT vẫn nhận `$1::integer` và vị từ Id nhận `$2::integer`. Giá trị NULL trong điều kiện WHERE và cỡ 0 cho trang rỗng. Thêm một hàng có Id trùng trong bảng con để xác nhận chỉ đọc bảng gốc.

[Bộ chạy PG](../../tests/g6_pg.py) dựng mới bảng 2.501 hàng theo mẫu, chạy ANALYZE, sau đó đọc bằng role `posql_reader`. Dùng EXPLAIN ANALYZE với BUFFERS, TIMING OFF trên chính statement đã kiểm tra trong phiên. Bảng bên dưới ghi lần chạy riêng trong lab. D đối chiếu lại cả sáu trường hợp trên [SHA ghép](../evidence/g6/22b6e86/lab-20261223/lab.json). Cả sáu trường hợp có Limit và Sort, số khối đọc từ ngoài bộ đệm chia sẻ bằng 0. Đây là chẩn đoán riêng, không tính vào độ trễ REG-06 hoặc LOAD-06.

| Cỡ | Vị trí | Hàng thực trả | Cách đọc | Cách sắp xếp | KiB sắp xếp | Lượt trúng bộ đệm |
|---:|---|---:|---|---|---:|---:|
| 256 | Đầu | 256 | Seq Scan | top-N heapsort | 39 | 16 |
| 256 | Giữa | 256 | Seq Scan | top-N heapsort | 43 | 16 |
| 256 | Cuối | 197 | Index Scan | quicksort | 38 | 4 |
| 1.000 | Đầu | 1.000 | Seq Scan | top-N heapsort | 116 | 16 |
| 1.000 | Giữa | 1.000 | Seq Scan | quicksort | 154 | 16 |
| 1.000 | Cuối | 501 | Index Scan | quicksort | 60 | 7 |

### C6.2 · Tái sử dụng statement và kiểm tra lại quyền

- Đối chiếu tên và kiểu trong `pg_prepared_statements` trên từng kết nối. Đổi cỡ, mốc hoặc giá trị NULL trên cùng SQL dùng lại statement và trả đúng dữ liệu mới. Hai phiên đọc bộ tham số riêng. Khi đổi dạng SQL hoặc thay bảng hợp lệ cùng tên nhưng khác OID, PG nhận statement mới.
- Dùng bốn phiên mới lần lượt thử TOP hằng và TOP tham số tại cỡ 256 và 1.000. Mỗi phiên duyệt hai lần đến trang rỗng, đúng bốn lần chuẩn bị SELECT bảng và một lần chuẩn bị truy vấn catalog. Mỗi lượt phải chuyển từ mẫu trang đầu sang mẫu có WHERE, các trang sau cùng mẫu chỉ đổi giá trị. Hai dạng TOP trong phép thử này cùng dùng compiler G6. D so sánh hai binary G5/G6 riêng trong LOAD-06.
- Bảy ca kiểm tra trên phiên đã đọc được trang có dữ liệu. Trước khi yêu cầu trang cuối rỗng, lần lượt đổi phiên bản mapping, đổi kiểu metadata dự kiến, thu hồi SELECT, cấp dư UPDATE trên một cột, đổi kiểu SortKey, bỏ khóa chính và thay bằng bảng sai độ dài Name. Cả bảy đều trả lỗi, không chuyển hàng. Mỗi ca dùng phiên mới và bộ thử khôi phục thay đổi PG trước ca kế tiếp.

### C6.3 · Dữ liệu thay đổi và dọn phiên

Sau khi nhận Id 1 và 3, kết nối tạo dữ liệu commit thêm 2 và 4, đổi tên 5 và xóa 7. Kết quả tiếp theo chỉ có 4 và 5 với tên mới, rồi trang rỗng. Kiểm tra bằng `pg_stat_activity`, `pg_stat_ssl` và `pg_locks` trước thao tác thay đổi của chủ dữ liệu. Phiên đọc dùng TLS và không còn giao dịch hay khóa giữa các trang. Khi kết thúc có 0 phiên đọc.

Tái hiện từ gốc repo với image PG cục bộ theo [README](../../README.md). Đạt 10/10 unit test thường, fmt và Clippy. Không có doc test trong crate. Ca `pagination::postgres_pages` đánh dấu chạy riêng đã đạt qua Python.

```sh
cargo fmt -p posql-postgres --check
cargo clippy --locked -p posql-postgres --all-targets -- -D warnings
cargo test --locked -p posql-postgres --all-targets
cargo test --locked -p posql-postgres --doc
python3 tests/g6_pg.py
```

**Bàn giao.** B giữ thứ tự bind và chặn NULL ở TOP trước PG. A cùng D chạy CAN-04 và CAN-06 khi đường ghi TLS bị chặn, đối chiếu hủy với mất kết nối và phiên còn lại. D gọi `g6_pg.run()` qua bộ thử G6, lưu trường `pg` của hồ sơ lab trên SHA ghép. D xác nhận phiên và khóa về 0 sau tải và quay lui trước khi kết luận. Giữ Q-03 và Q-04 mở.

## Bàn giao G5

**23-12-2026 · C5 · Đã ghép trên `87487c0`.** Đã triển khai C5.1–C5.3 từ [G4](https://github.com/OrgGem/posql/commit/753cbb18b086a13251af773b3f97837cd030e13e). Các số dưới đây dùng để chọn phương án tại PostgreSQL. D tổng hợp [nghiệm thu G5](../g5/acceptance.md) và quyết định giữ hay quay lui. Q-03, Q-04 và staging tiếp tục để mở.

### Thay đổi và điều kiện an toàn

- [Session::execute](../../crates/posql-postgres/src/lib.rs) mở giao dịch chỉ đọc cho từng lần đọc bảng. `tokio::join!(biased)` gửi `LOCK TABLE ONLY public.customers IN ACCESS SHARE MODE` trước truy vấn catalog trên cùng kết nối. PostgreSQL chạy tuần tự. Nếu khóa lỗi, giao dịch bị hủy. Chỉ gửi SELECT dữ liệu sau khi cả hai thao tác thành công và đã kiểm tra lại role, quyền, loại bảng, cột, kiểu, NULL, collation và khóa chính.
- [Prepared](../../crates/posql-postgres/src/prepared.rs) giữ trong từng phiên một Statement catalog và tối đa một Statement SELECT bảng. Dùng `pg_catalog.to_regclass` mỗi lần thực thi catalog để tra OID hiện tại, kể cả khi đổi tên bảng cũ rồi tạo bảng mới. Khóa SELECT gồm OID, phiên bản mapping, đúng SQL đã sinh và dãy kiểu bind INT4. Không giữ SQL dài hơn 8.192 byte, giá trị bind, hàng hay kết quả kiểm tra quyền. SELECT không đọc bảng không đẩy mục bảng khỏi bộ nhớ.
- Mỗi lần đọc dùng bind mới và đối chiếu kiểu cùng typmod của metadata kể cả tập rỗng. Giữ `ONLY`, khóa tới commit, kênh 8 hàng, giới hạn 1.000 hàng, 1 MiB và 50 đơn vị UTF-16. Gặp lỗi, hủy future đang chạy hoặc đóng phiên sẽ bỏ các Statement. Không phát lại truy vấn hoặc gửi lại hàng dở. Probe dùng cùng đường kiểm tra trên một kết nối riêng.

### C5.1 · Đối chiếu và chẩn đoán

Trên PostgreSQL 17.12 tạm, role đọc, sau ANALYZE, so `EXPLAIN (ANALYZE, BUFFERS, COSTS OFF, TIMING OFF)` của [hai câu SQL](../g5/benchmark.md). Ở 1, 16 và 256 hàng, cả hai dùng Seq Scan và Sort. Tại 256 hàng, cả hai dùng quicksort 34 kB và có 5 lần trúng bộ đệm chia sẻ. Ở 1.000 hàng, `ORDER BY customer_id` trực tiếp dùng Index Scan trên khóa chính, còn `ASC NULLS FIRST` của compiler dùng Seq Scan và Sort 63 kB. Giữ nguyên hai câu. Chênh lệch ở 1.000 hàng gồm cả kế hoạch PG.

Bật `POSQL_PROFILE=1` trước khi mở phiên để [ghi thời gian](../../crates/posql-postgres/src/profile.rs) trên stderr sau mỗi lần đọc thành công, ngoài cửa sổ nghiệm thu. Mặc định tắt. Dòng `profile=pg` chỉ có số hàng, thời lượng µs và cờ `catalog_hit`, `select_hit`. `first_row_us` tính từ khi bắt đầu thực thi tới khi giải mã xong hàng đầu, bằng 0 nếu rỗng. Bỏ mẫu rỗng khi tính phân vị hàng đầu. `lock_us` tính tới lúc nhận kết quả khóa. `catalog_us` gồm chuẩn bị catalog khi cần và phần thời gian còn lại sau khi nhận khóa. Hai phản hồi có thể đến cùng đợt nên không thể dùng riêng `catalog_us` làm thời gian xử lý của PostgreSQL. `read_us` bao gồm chờ stream, giải mã, chờ kênh và chuyển hàng. Không cộng các phân vị.

Đo riêng một phiên Rust Release, kênh 8 hàng với phía nhận đọc ngay, 15 lần làm nóng rồi lấy p50 của 100 lần mỗi cỡ, đơn vị µs. Có đo thời gian, chưa đi qua TDS.

| Hàng | BEGIN | Khóa | Catalog | Prepare | Hàng đầu | Chờ stream | Giải mã | Chờ kênh | Đọc | COMMIT | Tổng |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 213 | 381 | 24 | 0 | 926 | 240 | 0 | 0 | 242 | 209 | 1.145 |
| 16 | 203 | 388 | 68 | 0 | 948 | 239 | 5 | 4 | 257 | 222 | 1.179 |
| 256 | 204 | 464 | 3 | 0 | 1.147 | 439 | 71 | 44 | 607 | 251 | 1.638 |
| 1.000 | 204 | 436 | 1 | 0 | 1.314 | 875 | 175 | 122 | 1.304 | 256 | 2.309 |

### C5.2–C5.3 · Chọn phương án

Thử trực tiếp bằng tokio-postgres trên một kết nối PG loopback, từ trước BEGIN đến hết COMMIT, có kiểm tra kết quả và giải mã, chưa qua kênh hoặc TDS. Luân phiên năm biến thể trong mỗi vòng. Mỗi lượt làm nóng 15 vòng rồi đo 200 vòng tại 256 hàng. Bảng ghi từng p95 theo thứ hạng gần nhất, đơn vị µs.

| Biến thể | Lượt 1 | Lượt 2 | Lượt 3 |
|---|---:|---:|---:|
| Cách gọi G4, `query_one` với chuỗi catalog | 2.407 | 4.503 | 2.127 |
| Thay bằng `query_typed_one` INT4 | 2.015 | 2.261 | 1.910 |
| Chuẩn bị catalog một lần mỗi phiên | 1.601 | 1.892 | 1.357 |
| Như trên và tái dùng SELECT | 1.301 | 1.442 | 1.070 |
| Như trên và gửi nối tiếp khóa, catalog không chờ lượt về | 1.116 | 1.182 | 994 |

Chọn biến thể cuối cho ứng viên. Sau khi chuẩn bị catalog, p50 riêng cho prepare SELECT vẫn là 112, 171 và 146 µs. Khi dùng lại Statement, cả ba lượt đều dưới 1 µs. Thử phụ 40 vòng mỗi lượt tại 1, 16 và 1.000 hàng dao động mạnh hơn. Ví dụ tại 1 hàng, p95 lượt 3 tăng từ 1.190 lên 5.049 µs khi gửi nối tiếp. Dùng [kết quả dài ở SqlClient](../g5/results.md) cho PERF-05, TAIL-05 và COST-05. Không lấy số từ hai phép đo riêng này để chấm các mã đó.

### Kiểm tra và tiếp nhận

- `cargo test --locked -p posql-postgres --lib` đạt 10/10. Hai ca thêm kiểm tra khóa và giới hạn byte SQL đa byte. `cargo clippy --locked -p posql-postgres --lib --tests -- -D warnings` đạt.
- Thử độc lập trên PG tạm với cùng một Session đã làm nóng. Đổi bind giữa Id 1–3 và NULL trả đúng dữ liệu mới. Tập rỗng sai metadata hoặc mapping bị chặn. Hai lần đọc SQL quá trần đều có `select_hit=0`. Thu hồi SELECT, cấp UPDATE riêng một cột, đổi SortKey thành bigint hoặc bỏ khóa chính đều bị chặn trước hàng đầu. Khôi phục sau từng thay đổi, lần đọc hợp lệ đầu tiên phải chuẩn bị lại cả hai Statement. Hàng chỉ nằm ở bảng con kế thừa không xuất hiện.
- Đổi tên bảng cũ và tạo bảng mới hợp lệ cùng tên trả dữ liệu mới ngay, với `catalog_hit=1 select_hit=0`. Làm lại bằng bảng sai kiểu thì bị chặn kể cả khi lọc ra tập rỗng. Không có dòng chẩn đoán khi tắt cờ. Lần đầu chạy công cụ thử riêng phải dừng do đọc stdin đồng bộ trên cùng luồng xử lý rollback. Đã tách luồng điều khiển khỏi runtime PostgreSQL và chạy lại trọn bộ trên fixture mới.
- **Kết quả ghép.** [Chỉ thay C](../evidence/g5/87487c0/lab-20261223/onlyC/trials.jsonl) giảm p95 đọc hết 256 hàng tại 10 phiên từ 37,4 đến 42,9% trong ba lượt ngắn. [Hồi quy](../evidence/g5/87487c0/lab-20261223/checks.log) chặn thay kiểu, mất khóa chính, thu hồi quyền và thay bảng rỗng sai kiểu trên phiên nóng. CAN-05 đạt cả hai đường hủy, kiểm tra sai CA, sai tên và tắt TLS không hạ cấp kết nối. BACK-05 dọn sạch cả hai role.
- **B** giữ hợp đồng mapping và bind. Khi thêm kiểu, cập nhật cùng lúc phép so kiểu trong `prepared.rs`, prepare và giải mã. **A** tiếp tục thử hủy và mất kết nối khi chờ khóa hoặc nghẽn ghi. **D** đối chiếu số phiên, TLS, các lượt dài và diễn tập quay lui theo [kế hoạch đo](../g5/benchmark.md). Khi cần phục hồi, rút phiên đang chạy, mở phiên mới trên bản G4. Không chuyển Statement hay phát lại lệnh giữa các kết nối.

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
