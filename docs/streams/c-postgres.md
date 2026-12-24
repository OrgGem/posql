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
| C7 | Đề xuất, chưa triển khai | Mẫu F/L, nguồn và kiểu từ B/D | [G7](../g7.md) · Hai bảng, kiểm quyền, cache theo OID | MAP-07, LIVE-07, CAN-07, LOAD-07 |

Số cuối của mã việc là số mốc. Có thể chuẩn bị với dữ liệu mẫu trước khi ghép. Xem [điều kiện qua mốc](../plan.md), [hợp đồng](../contracts.md) và [mã ca G1–G3](../acceptance.md). G4 dùng [ma trận nghiệm thu riêng](../g4/acceptance.md).

## Kế hoạch và bàn giao G7

**Đầu vào chung.** [CHG-005](../coordination.md), [dự thảo v0.6](../contracts.md), [mẫu S/J/K và bộ F/L](../g7/workload.md), [tiêu chí G7](../g7/acceptance.md). Bắt đầu từ `595b5f3`. Chưa ghi đạt khi chỉ có kết quả thử độc lập.

### C7.1 · Tuần 1 · Tạo dữ liệu và SQL đối chiếu

Bắt đầu tại `crates/posql-postgres/src/{lib,pagination}.rs`. So với B hai bộ tên logic và vật lý. C tạo F, L trong PG 17 tạm, không thêm Orders vào fixture mặc định của G6. Xác minh PG trực tiếp bằng PREPARE và EXECUTE với role SELECT. Giao D lệnh tạo dữ liệu tạm, thứ tự cột, truy vấn đối chiếu và cách dựng chờ khóa. D xây danh sách kỳ vọng riêng.

### C7.2 · Tuần 2 · Kiểm quyền và readiness

Mở rộng `backend.rs` và giao dịch đọc của `lib.rs`. Dùng đúng cặp nguồn và mapping trước khi liên hệ PG. Khóa Customers trước Orders, kiểm cả hai trong cùng giao dịch, kể cả LIMIT 0. Xác minh role, quyền cấp bảng và cấp cột, loại bảng, PK một cột, nullability, kiểu, độ dài và collation. Probe kiểm cả hai bảng khi chọn sales-v2. Giao A cách phân biệt 50001 với lỗi backend, D ma trận 200/503 và quyền cần có.

### C7.3 · Tuần 3 · Đọc và dùng lại statement

Sửa `prepared.rs` cùng bộ giải mã. Giữ một statement catalog và tối đa một SELECT bảng, thay theo nguồn. Kiểm OID có thứ tự của cả hai bảng trước khi dùng lại. Xác minh BOOL, INT4 và VARCHAR(50) cả khi rỗng. Thử đổi giá trị, đổi J sang K, thay OID từng bảng, chuyển một bảng sang hai bảng và quay lại. Giao B lỗi kiểu theo vị trí, A các giá trị bit nullable, D số lần prepare chỉ trong phép chẩn đoán.

### C7.4 · Tuần 4–5 · Thay đổi và dọn tài nguyên

Dự kiến thêm `tests/g7_pg.py` và module kiểm thử hai bảng. Tạo bảng con, đổi quyền sau làm nóng, đổi PK, thay bảng cùng tên, chờ khóa Orders và hủy. Kiểm `pg_stat_activity` và `pg_locks` theo PID/role tạm. Đối chiếu EXPLAIN JSON mọi nhánh JOIN, bộ lọc, số hàng và sort ở trang đầu, giữa, rỗng và K1. Chỉ lưu chỉ số đã lọc. Giao D phần PG trực tiếp của LOAD-07, A xác nhận dọn kết nối. Không chấm đạt khi phiên hoặc khóa thử còn sót.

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
