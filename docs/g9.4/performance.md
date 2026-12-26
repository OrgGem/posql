# BENCH-94 · Đo truy vấn qua PoSQL từ S0

## Giới hạn kế hoạch và review

**[G9.4](../g9.4.md) · Đã tích hợp từ S0.** [Lịch thiết kế](bench.toml) được triển khai trong [TOML của runner](../../tests/performance/workloads/g94.toml). [Lệnh tái hiện](../performance/README.md) · [Kết quả và giới hạn](results.md#bench-94) · [CHG-011](../coordination.md#chg-011). D chỉ đo trong lab.

Câu hỏi đầu tiên của S0 là bản Rust mới có làm chậm truy vấn đang hoạt động trên G9.3 hay không. Từ S1, mỗi nhóm truy vấn mới có mốc riêng sau khi chạy đúng qua TDS. Giữ [78 tổ hợp và 324 biến thể](acceptance.md) để đánh giá tính đúng. Không cộng lượt đo vào ma trận đó. Hoãn PERF-08, `screen` và toàn bộ 207 đường cũ. Staging mở 0/11. Không dùng SQL Server hoặc dữ liệu thật.

## Phần giữ lại từ PERF-08

| Cơ sở đã có | Áp dụng cho Rust | Điều phải thay |
|---|---|---|
| [Lịch và phép đo G8](../../tests/g8_load.py) | Tách khởi tạo, làm nóng, đo, thu kết quả, dọn. Cặp A/A để kiểm độ ổn định, A/B đảo thứ tự để so bản | Dùng mã truy vấn và số hàng dự kiến của từng ca thay cho lượt phân trang Customers/Sales. Hết hàng và nhận token cuối mới tính xong |
| [Điều phối G8.1](../../tests/g81_series.py) | Băm binary, lưu tiến độ nguyên tử, kiểm đầu vào khi tiếp tục | Lập lịch từ mốc và profile, không gọi lịch cũ. Chỉ tiếp tục từ ranh giới nhóm hợp lệ |
| [Chẩn đoán](../g8.1/performance.md) và [kiểm hồ sơ](../../tests/g81_verify.py) | Tách số đo client khỏi chi tiết từng tầng, lưu cả lượt trượt và xác minh lại từ mẫu thô | Đặt nhãn `BENCH-94`, mốc và cảnh báo riêng. Không ghi vào hồ sơ G8, không dùng điểm cũ làm điều kiện phát hành |

## Công cụ và trách nhiệm

| Vị trí triển khai | Phần phải giao |
|---|---|
| `crates/posql-bench/src/{main,runner,workload}.rs` | D viết CLI Rust riêng trong workspace, không đóng vào image gateway. Đọc TOML có phiên bản, lập lịch xác định, điều phối tuần tự bằng `std::process` và giao worker PostgreSQL cho Tokio. B kiểm hình dạng câu, kiểu và số slot |
| `crates/posql-bench/src/{metrics,runner}.rs` | D ghi mẫu bằng đồng hồ đơn điệu, tính phân vị, tỉ số, tiến độ và kiểm hồ sơ ngoại tuyến. A kiểm đồng bộ với token TDS và bộ đếm phiên |
| `crates/posql-bench/src/postgres.rs` | C chạy SQL chuẩn độc lập bằng `tokio-postgres`, kiểm số hàng và giá trị, phiên và khóa. D quản lý dữ liệu lab |
| `tests/performance/{workloads,fixtures}/` | D giữ lịch và profile trong một TOML có phiên bản, mốc đối chứng trong manifest từng đợt. Kiểm lịch sinh ra trùng kế hoạch. Lưu định danh và hash của mốc đối chiếu, không đưa binary vào Git |
| `tests/clients/orm/` | EF Core LINQ và Dapper qua SqlClient, Tedious qua TDS độc lập. D thêm chế độ lặp theo lệnh của Rust vào các client thử. Không sinh SQL thay cho EF |
| `docs/performance/` | D bàn giao cách chạy, cách đọc số liệu và hồ sơ mẫu tại S6. Các thay đổi từ G9.5 trở đi dùng phiên bản workload riêng |

CLI có `plan` để xuất lịch, `run` cần chỉ rõ mốc, profile, thư mục mới và manifest binary, `resume` kiểm nhóm dang dở, `verify` chỉ đọc hồ sơ. Mặc định không chạy tải khi thiếu tham số. Chỉ dùng lab loopback với TLS hai chặng, MARS tắt, role đọc, mật khẩu tạm và PostgreSQL 17.12. Kiểm tài nguyên và dung lượng trước khi nạp dữ liệu. Dừng khi môi trường không khớp.

## Các bước và mốc so sánh

| Bước | Câu hỏi cần trả lời và bằng chứng |
|---|---|
| S0 | Kiểm BASE-94 và MAP-94, băm G9.3, xác minh lại R01–R14 trên format 3 và 4. D làm CLI và bộ điều khiển, A kiểm đồng hồ, B giữ các bind, C giao SQL gốc. Chạy `quick` cho R06v3, R12v3, R12v4 trên ba client, rồi `regression` cho phần đã mở. Thử dừng và đọc lại báo cáo. Giao manifest và mẫu đã kiểm cho A/B/C |
| S1 | R15–R18 qua TDS đúng mới lấy mốc. Chọn R17 sáu bảng cho lượt nhanh. Giữ R15 có 1.000 hàng và R18 tự nối để phân biệt chi phí truyền và phân giải |
| S2 | R19–R20. Kiểm cả số nhóm lẫn tổng số đơn. Tập trung R20 để thấy chi phí quét N đơn trong khi kết quả chỉ có 108 hàng |
| S3 | R21–R22. Kiểm nhóm NULL, làm tròn AVG, đa tập của DISTINCT. Đưa R21 vào lượt nhanh |
| S4 | R23–R26. So đa tập của hai nhánh. Đưa R24 vào lượt nhanh để theo dõi 1.000 hàng, trong đó có 101 NULL |
| S5 | Trên phiên giữ mở, thử lại R12.02 và R12.04 xen kẽ, rồi đổi mẫu, OID và epoch. Đối chiếu prepare, cache và phạm vi `force_generic_plan`. Thử riêng hủy, client đọc chậm, lỗi dòng 1.001 và quay lui. Không trộn lượt có lỗi dự kiến vào phân vị thành công |
| S6 | Trên ứng viên khóa SHA đã qua chức năng, chạy lại `quick`, `regression` rồi `full` của BENCH-94. D kiểm từ clone sạch, bàn giao tình trạng từng phép đo, cảnh báo và việc còn mở |

**Ba đường đo.** Một ô xác định ca, client TDS, format, dữ liệu và số phiên của cặp A/B. Một phiên TDS dùng một kết nối PG. Không trộn client trong một lượt.

1. **PG trực tiếp.** C dùng cùng role đọc, TLS, PG, dữ liệu và bind, đọc đến hết kết quả qua driver Rust. Tách riêng thời gian PG trực tiếp vì còn khác giao thức, thư viện và kiểm catalog. Không lấy hiệu hai p95 làm chi phí compiler. Không trộn mẫu PG vào A/B.
2. **A, mốc so.** Trên format 3 dùng G9.3 `b439cd3` với [hash release đã khóa](acceptance.md#nhóm-kiểm-bắt-buộc-ngoài-ma-trận). Trên format 4 ghim bản đầu tiên đúng theo từng ca. Tại bước mở ca, lưu định danh commit, bản Release trong kho lab, hash và bằng chứng thực thi đủ ba client của nhóm chức năng cùng kết quả tiền kiểm trên dữ liệu đo. Nếu lần đầu A và B trùng binary thì ghi `initial`, kiểm độ lặp, không suy ra cải thiện. G9.3 không nhận format 4.
3. **B, ứng viên.** Cùng cấu hình Release, máy, phiên bản client, fixture, SQL logic và kiểu bind với A. Chạy A mới trong cùng đợt, không dùng p95 cũ thay cho A. Khi đổi ngữ nghĩa, dữ liệu, driver, cấu hình hoặc phương pháp đo, tách phiên bản và tạo mốc có lý do. Nếu mất binary đã ghim hoặc hai phía khác điều kiện, báo `blocked` và giữ lịch cũ.

## Lịch có thể kiểm đếm

[bench.toml](bench.toml) xác định ca, số hàng, client, số phiên và bước mở. D lọc `stage ≤ bước hiện tại` trước khi chạy, ghi lịch và hash vào manifest. Trong S0–S4 chạy `quick` khi sửa chức năng, `regression` khi ghép. Ca không nằm trong lịch đo vẫn phải qua ma trận chức năng. Thử đơn lẻ phục vụ chẩn đoán phải ghi `partial`.

| Profile | Dữ liệu, phiên và mục đích | Làm nóng + đo mỗi lượt | Lịch đủ từ S4 | Mục tiêu tổng thời gian |
|---|---|---:|---:|---:|
| `quick` | S, 1 phiên, ba client, chỉ B, chẩn đoán | 1 + 2 giây | 21 ô, 21 lượt, 63 giây | 2–5 phút |
| `regression` | M, 1 và 10 phiên, Dapper, so cặp khi ghép | 3 + 7 giây | 14 ô, 122 lượt, 20 phút 20 giây | 15–30 phút tùy bước |
| `full` | L, 1 và 10 phiên, Dapper đủ 15 ca, LINQ và Tedious mỗi bên 4 ca chọn trước | 5 + 15 giây | 46 ô, 394 lượt, 2 giờ 11 phút 20 giây | Dự trù tới 3 giờ |

S0 có 9 lượt `quick` và 66 lượt `regression`. Chỉ chạy `full` tại S6. Các tổng giây trên tính phần làm nóng và đo, chưa gồm nạp dữ liệu, khởi động, kiểm đúng, dọn phiên, chẩn đoán và chạy lại. D đo thời gian thực từ S0. Nếu vượt dự kiến, ghi nguyên nhân, không bỏ mẫu hoặc tự rút ngắn lịch.

- Mỗi ô so cặp gồm một lượt PG trực tiếp và ba cặp **AB, BA, AB**. Mở gateway mới cho từng phía, làm nóng lại. Mỗi nhóm cùng format, client, số phiên và cỡ dữ liệu có ba cặp A/A riêng trên ca đầu theo thứ tự TOML, luân phiên thứ tự hai tiến trình cùng binary. Vậy `lượt = 7 × ô + 6 × nhóm`. Lịch đủ có 4 nhóm regression và 12 nhóm full. Chọn ca hiệu chuẩn theo thứ tự mảng client sau khi lọc, không dựa vào thứ tự duyệt bảng băm. Lượt A/A hiệu chuẩn máy, mỗi cặp vẫn ghi đúng SHA đối chứng của chính ca đó.
- Ví dụ S0 có 3 ca Dapper × 2 mức phiên, 4 nhóm. S1–S4 lần lượt thêm R17, R20, R21 và R24. Các lượt riêng kiểm cache, streaming và profiling có mã con, không tính vào các tổng trên.
- Phiên khởi động xong cùng báo sẵn sàng. Sau làm nóng, chờ mọi truy vấn hoàn tất rồi lấy bộ đếm đầu. Bắt đầu đo đồng loạt, ngừng phát lệnh khi hết cửa sổ, đợi lệnh cuối xong rồi lấy bộ đếm cuối. Dùng thời gian thực tới khi thu đủ kết quả. Tính riêng kết nối và dọn.

## Dữ liệu tách khỏi ma trận chức năng

Dựng lại lab cho mỗi cỡ. Giữ cấu trúc sáu bảng từ S0, 9 khách, 2 vùng và 6 sản phẩm ban đầu theo [hướng dẫn dựng schema](fixture.md#cách-dựng-và-kiểm-độc-lập). Để Orders, OrderLines và Payments rỗng trước khối sau. Chỉ role tạo dữ liệu chạy SQL này. Biến psql `orders` lần lượt là 1000, 100000, 1000000 cho S, M, L. Không chạy trong database chứa ca chức năng.

```sql
INSERT INTO public.customers(customer_id, customer_name, region_id)
SELECT j, 'Lab ' || j, CASE WHEN j % 2 = 0 THEN 10 ELSE 20 END
FROM generate_series(10,109) AS c(j);
INSERT INTO public.orders
SELECT i, CASE WHEN i <= 500 THEN 1 + (i-1) % 8 ELSE 10 + (i-501) % 100 END,
       NULLIF(i-1,0)
FROM generate_series(1,:orders) AS t(i);
INSERT INTO public.order_lines
SELECT i, k, 1 + (i+k-2) % 6, k, (i % 100 + k)::numeric / 100
FROM generate_series(1,:orders) AS t(i) CROSS JOIN generate_series(1,2) AS s(k);
INSERT INTO public.payments
SELECT j, CASE WHEN i % 5 <> 0 THEN i END,
       CASE WHEN j % 11 <> 0 THEN (j % 101)::numeric / 100 END
FROM (SELECT j, (j+1)/2 AS i FROM generate_series(1,2*:orders) AS p(j)) q;
ANALYZE public.customers, public.regions, public.products,
        public.orders, public.order_lines, public.payments;
```

- Hai phía dùng cùng dữ liệu đã phân tích thống kê. Lưu phiên bản PG, cấu hình, số bản ghi, hash trình sinh và dữ liệu theo thứ tự PK. Không thêm index riêng cho một phía. Tải xong kiểm 109 khách, N đơn, 2N dòng, 2N thanh toán. Không suy rộng phân bố tổng hợp này sang ứng dụng thật.
- Với R15–R26, dùng [12 câu PG](fixture.md#mười-hai-phép-đọc-đối-chứng) và `n` trong TOML. Với R06.02 và R12.04 dùng bind theo [G9.2](../g9.2/cases.json) và [G9.3](../g9.3/cases.json) theo đúng thứ tự dưới đây. Đo R12.02 riêng ở bước kiểm cache. C giao SQL tham số hóa cho driver, không lấy SQL từ gateway làm kỳ vọng.

```sql
PREPARE r06(int) AS
SELECT c.customer_id, r.region_id, r.region_code, r.is_active
FROM customers c LEFT JOIN regions r USING (region_id)
WHERE c.customer_id <= $1 ORDER BY c.customer_id;
PREPARE r12(smallint,int) AS
SELECT product_id, product_id::bigint AS wide, COALESCE(stock,$1),
       CASE WHEN is_active THEN 1 ELSE 0 END
FROM products WHERE product_id <= $2 ORDER BY product_id;
EXECUTE r06(4);
EXECUTE r12(-32768,6);
```

**Kiểm thiết kế ngày 26-12-2026.** Trên PG 17.12 tạm, dưới role đọc, 15 ca × 3 cỡ đều trả đúng số hàng trong TOML. Hai mã R12 dùng chung SQL PG. R17 trả 900 hàng do mỗi đơn có hai dòng và có thể thiếu thanh toán khớp. R20 trả 108 nhóm với tổng COUNT bằng N ở từng cỡ. R24 trả 1.000 hàng với 101 NULL. Số đếm là kiểm tra ban đầu. Khi triển khai phải đối chiếu từng trường, metadata TDS, NULL, thứ tự và số lần lặp theo [nghiệm thu](acceptance.md#metadata-và-tham-số). R22–R26 so đa tập. Không dùng LIMIT trên dữ liệu đầu vào để lách trần 1.000 hàng hoặc 1 MiB ROW.

## Cách đo và đọc kết quả

1. Trước khi đo, từng client chạy ca trên dữ liệu được chọn, so kết quả với PG và mẫu đã khóa. Đối chiếu tiền bằng số thập phân chính xác. Tách raw SQL và LINQ thật. Sau đó tắt `POSQL_PROFILE` ở cả hai phía. Dùng phiên đã mở, một lệnh đang chạy mỗi phiên, giữ cùng kiểu bind và không tự thử lại khi lỗi. Lưu riêng thời gian xử lý lượt đầu khi cache còn trống. Phân vị so sánh chỉ tính sau khi làm nóng.
2. Đo từ lúc gọi API truy vấn đến khi đọc xong và đóng reader. Mỗi lệnh trả đúng một tập kết quả. Kiểm số hàng và dấu kiểm nội dung từng lượt, đối chiếu bộ đếm đầu/cuối của gateway với số lệnh và hàng đã xác minh. Áp dụng cùng công việc kiểm tra cho A và B. Ghi riêng thời gian mở phiên, hàng đầu tiên nếu client quan sát được, toàn lệnh, lỗi và hủy. Không suy ra thời điểm hàng đầu từ `ToListAsync` hoặc gán 0 cho tập rỗng.
3. Theo từng ô và lượt, báo số mẫu, p50, p95, p99 theo thứ hạng `ceil(p × n)` trên dãy tăng dần, truy vấn/giây, hàng/giây, CPU gateway, RSS đỉnh, phiên PG và khóa còn lại. p99 dưới 1.000 mẫu chỉ để tham khảo. Không cộng phân vị từng tầng, không gộp các client. Giữ thời gian đo bằng số nguyên trước khi tính tỉ số.
4. Chỉ lượt chẩn đoán riêng mới bật `POSQL_PROFILE=1`. [A](../streams/a-tds.md#bàn-giao-g94) tách decode, mã hóa và ghi TLS. [B](../streams/b-compiler.md#bàn-giao-g94) bổ sung phân rã `compile_us`. [C](../streams/c-postgres.md#bàn-giao-g94) đối chiếu [thời gian PG](../../crates/posql-postgres/src/profile.rs), cache và `EXPLAIN (ANALYZE, BUFFERS)`. [D](../streams/d-integration.md#bàn-giao-g94) ghép theo mã lượt, phiên và yêu cầu. Nếu sự kiện PG chưa có khóa tương quan thì chạy tách một phiên, cấm suy đoán theo thứ tự log khi đồng thời.

### Quyết định khi ghép

| Tín hiệu | Xử lý |
|---|---|
| Sai giá trị, metadata, lỗi bất ngờ, thiếu lệnh, rò khóa hoặc phiên, sai hash | Dừng và giao tầng gây lỗi. Giữ báo cáo thất bại, chạy lại sau sửa. Hiệu năng tốt không bù ca sai |
| `quick` hoặc `initial` | Chỉ xác nhận công cụ và số liệu. Không chặn ghép theo p95, không ghi đạt hồi quy |
| Khi so cặp, dưới 100 lệnh hoàn tất trong một lượt của A hoặc B, thiếu cặp, mẫu số bằng 0 hay A/A nhiễu | Ghi `inconclusive`. A/A dùng lại quy tắc ổn định của G8, cả ba tỉ số p95 phải trong [0,90–1,10] và ít nhất hai trong [0,95–1,05]. Kiểm CPU, GC, I/O, môi trường và chạy lại nhóm có lưu lý do. Không chọn cặp đẹp |
| Đủ mẫu và A/A ổn định | Tính `R = p95(B)/p95(A)` và `T = truy vấn/giây(B) / truy vấn/giây(A)` từng cặp. Cảnh báo nếu cùng chỉ số xấu ở ít nhất 2/3 cặp, `R > 1,10` hoặc `T < 0,90`. Ghi đủ ba cặp và trung vị. D hiệu chỉnh ngưỡng theo nhóm sau S0 bằng dữ liệu A/A, khóa phiên bản trước khi so bản mới |
| Có cảnh báo | Chạy lại có chẩn đoán, chỉ rõ chủ trì, ca tái hiện và quyết định tại bàn giao. Ngưỡng là tín hiệu điều tra trong lab. Không tự đổi mốc, giảm số mẫu hay nới giới hạn để xóa cảnh báo |

## Bằng chứng và khả năng tiếp tục

D lưu dưới `docs/evidence/g9/<sha>/g9.4/bench/<run-id>/`. Mỗi thư mục có `manifest.json` (SHA, hash binary A/B, runner, client, lockfile, catalog, cấu hình, lịch, dữ liệu và máy), `progress.json` (nhóm, ô, pha, số lượt xong/tổng, UTC, ETA), `samples.jsonl` (nén thành `samples.jsonl.gz` trong Git), `summary.json` (thống kê, cảnh báo, xử lý) và `attempts.json`. Không ghi SQL ứng dụng, giá trị bind, hàng thực, mật khẩu hay chuỗi kết nối.

D cập nhật tiến độ khi đổi pha và ít nhất mỗi 10 giây trong lượt dài. Khi gián đoạn chỉ dùng lại nhóm đã hoàn tất, cùng manifest, mẫu nguyên vẹn và kiểm được. Chạy lại toàn nhóm dang dở, gồm A/A. Đổi SHA, driver, fixture, máy hoặc workload tạo lượt mới. Không ghi đè kết quả cũ.

Từ S0, kiểm bằng Rust cho bộ sinh lịch, chiều tỉ số khi đảo BA, phân vị, thiếu mẫu và lỗi đếm hàng. Đến S5, thử ngắt giữa cặp, khôi phục và từ chối hồ sơ đổi hash, mất mẫu hoặc trộn SHA. Tại S6, `verify` tính lại số liệu từ clone sạch. Hồ sơ thiếu hoặc `inconclusive` phải ghi rõ BENCH-94 còn mở. Chốt riêng [nghiệm thu chức năng](acceptance.md#hồ-sơ-và-quyết-định-qua-mốc) và kết luận hiệu năng, không mở staging từ kết quả lab.
