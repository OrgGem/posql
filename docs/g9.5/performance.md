# BENCH-95 · Đo truy vấn lồng và theo dõi R16, R17 từ S0

[Giới hạn kế hoạch và review](../g9.5.md#giới-hạn-kế-hoạch-và-review) · [Lịch đã khóa](bench.toml) · [Công cụ G9.4](../performance/README.md) · [Số liệu còn mở](../g9.4/results.md#bench-94)

**[Kết quả S6](results.md#bench-95) · [Các ô so sánh](comparisons.md) · [Chạy lại](runbook.md)**. Đã triển khai CLI Rust từ S0. [Lịch chạy](../../tests/performance/workloads/g95.toml) giữ nguyên từng byte của đề xuất. Trường `status` là metadata của bản thiết kế đã băm. Dùng `posql-bench plan g95:regression 0` để xem lịch, `verify` để đọc lại hồ sơ. Số ca ứng dụng và kết quả đo được đánh giá độc lập. Giữ PERF-08, `screen` và 207 đường ở trạng thái hoãn, staging mở 0/11.

## Hai phép so độc lập

| Phạm vi | Mốc A | Ứng viên B và quyết định |
|---|---|---|
| `control`, format 4, sáu bảng | Release G9.4 `41839491882fa903442489f7edc61fd6038b3392`. SHA-256 trong [manifest gốc](../evidence/g9/4183949/g9.4/bench/full6/manifest.json) và [lịch](bench.toml) | G9.5 cùng format. Tại S0 và S6, xác minh lại 324 ca trên cả hai bản rồi so R12.04, R16 và R17 trên một triệu đơn. Đo lại A ngay trong đợt này |
| `quick`, `regression` và `full`, format 5, bảy bảng | Khóa một Release chung cho các mã mới trong từng bước S0–S4 sau khi tất cả đúng trên ba client, riêng T1 và T2 trên Dapper và Tedious. Khóa `baseline` gồm bước, SHA và hash binary. Giữ riêng hai bước dù trùng hash | Chạy trên ứng viên cùng cấu hình bảy bảng. `quick` chỉ chạy B. Khi A và B cùng binary, ghi `initial`. Ở S6 đây vẫn chỉ là số đo ban đầu và chưa chứng minh ổn định qua hai phiên bản. Giữ đối chứng PG trực tiếp riêng ở mỗi ô đo cặp |

A và B trong bảng là hai bản gateway. Chủ trì các luồng ghi ở phần bàn giao. Dùng Release của bước hồi quy cùng các example theo [lệnh build thứ hai của G9.4](../performance/README.md#chạy) cho mọi mốc kể cả S0. Khóa Rust, profile, target, cờ build, danh sách feature thực tế của Tokio gồm `test-util`, lockfile và hash từng tệp thực thi. Tắt `catalog-lab` và `POSQL_PROFILE` khi đo. Kiểm trước mọi thay đổi phụ thuộc. Nếu thiếu binary gốc hoặc khác điều kiện, ghi `blocked` cho phép so tương ứng. Không thay mốc bằng một bản build khác cùng SHA.

R16 Dapper 10 phiên trên tập lớn từng chỉ thu 75–76 mẫu mỗi lượt. R17 từng tăng p95 14,4% và tăng 0,4% khi đo lại riêng. Vì vậy `control` cố định 10 phiên, tăng cửa sổ đo lên 30 giây và giữ ngưỡng 100 mẫu. R12 kiểm độ ổn định của máy. So A/B trong lịch mới, giữ nguyên lịch sử BENCH-94 kể cả khi cảnh báo không lặp lại. Chưa kết luận cho R16 một phiên hoặc các ô G9.4 ngoài lịch.

## Lịch và ngân sách

SHA-256 của `docs/g9.5/bench.toml` phiên bản 1 là `2497923bd26454a4ff7c05214e69d0eee7f88cd88dc4cb46478fc97f0ffd3069`. D đưa nguyên lịch vào `tests/performance/workloads/g95.toml` tại S0, kiểm hai tệp trùng byte và đưa hash vào manifest. Mọi thay đổi lịch cần phiên bản và mốc so mới.

| Profile | Cỡ và phiên | Làm nóng + đo | Lượt S0 / S1 / S2 / S3 / S4 | Lượt S6 | Thời gian tối thiểu S6 |
|---|---|---|---|---:|---:|
| `control` | L94, 10, Dapper | 5 + 30 giây | 27 / — / — / — / — | 27 | 15 phút 45 giây |
| `quick` | S, 1, ba client theo TOML | 1 + 2 giây | 9 / 12 / 15 / 17 / 20 | 20 | 1 phút |
| `regression` | M, 1 và 10, Dapper | 3 + 7 giây | 54 / 80 / 106 / 132 / 158 | 158 | 26 phút 20 giây |
| `full` | L, 1 và 10, ba client theo TOML | 5 + 15 giây | — / — / — / — / — | 476 | 2 giờ 38 phút 40 giây |

S0 gồm 90 lượt, ít nhất 25 phút 12 giây. S5 dùng `quick` và `regression` của S4 để thử dừng và khôi phục. S6 chạy tuần tự `quick`, `control`, `regression`, `full` trên một SHA sạch, tổng **681 lượt, ít nhất 3 giờ 21 phút 45 giây**. Cộng thêm thời gian dựng PG, tiền kiểm, khởi động, thu mẫu, dọn và thử lại. Ghi thời gian thực từ S0. Dùng máy riêng khi đo, cùng tập CPU và hạn mức cho PG, gateway, client. Không chạy song song với build hay tải khác.

Dùng `stage` của mã trong TOML làm chỉ mục của mốc khi chốt lịch. Chỉ profile `control` dùng một mốc G9.4 cố định. Mỗi profile lọc `stage ≤ bước hiện tại` và kiểm danh sách bước được phép. Duyệt client theo tên tăng dần, số phiên theo TOML, rồi format và mốc A theo thứ tự tăng. Mỗi nhóm cùng bốn khóa đó hiệu chuẩn ba cặp A/A trên mã đầu tiên còn lại theo thứ tự trong TOML. Tách theo mốc để tránh hiệu chuẩn binary S0 cho nhóm S4. Sau hiệu chuẩn, mỗi ô có một lượt PG trực tiếp và ba cặp AB, BA, AB trên phiên mới. Công thức `7 × ô + 6 × nhóm` cho `control` là 3 ô và 1 nhóm, `regression` S6 là 14 ô và 10 nhóm, `full` là 44 ô và 28 nhóm. `quick` chỉ có một lượt mỗi ô.

## Dữ liệu và kiểm trước khi đo

PG 17.12 tạm, TLS hai chặng, role `posql_reader` và MARS tắt. `control` dùng nguyên [scale94.sql](../../tests/performance/fixtures/scale94.sql) với L94 = 1.000.000 đơn. Ba profile còn lại dùng cơ sở dữ liệu riêng. S = 1.000, M = 10.000 và L = 100.000 đơn. R32 tính MAX tương quan trên từng đơn nên cần kiểm kế hoạch và thời hạn truy vấn trước khi mở tải nhiều phiên. Không ngoại suy kết quả trên L sang một triệu đơn.

Dùng cùng cách tạo khách, vùng, sản phẩm, đơn và thanh toán như G9.4. Bắt đầu với OrderLines và [Shipments](fixture.md#bảng-thứ-bảy) rỗng. Thay khối nạp OrderLines, thêm Shipments trong fixture đo format 5. Chỉ tài khoản quản trị lab chạy khối dưới đây. Lập cùng index FK cho cả hai phía và PG trực tiếp để R34 không cần quét toàn bảng từng lần tra. Lưu DDL và hash dữ liệu theo PK, kiểm đủ 109 khách, 2 vùng, 6 sản phẩm, N đơn, 2N−200 dòng hàng, 2N thanh toán và N lượt giao. Chạy `ANALYZE` cả bảy bảng sau khi nạp.

```sql
INSERT INTO public.order_lines
SELECT i, k, 1 + (i+k-2) % 6,
       CASE WHEN k = 2 AND i BETWEEN 301 AND 800 THEN 3 ELSE k END,
       (i % 100 + k)::numeric / 100
FROM generate_series(1,:orders) AS t(i) CROSS JOIN generate_series(1,2) AS s(k)
WHERE i NOT BETWEEN 901 AND 1000;

INSERT INTO public.shipments
SELECT 2*i, i, CASE WHEN i % 2 = 1 THEN i END
FROM generate_series(1,:orders) AS t(i) WHERE i % 5 <> 0
UNION ALL
SELECT 2*i+1, i, i+1 FROM generate_series(1,:orders) AS t(i)
WHERE i % 5 <> 0 AND i % 4 = 1;
CREATE INDEX shipments_order_id ON public.shipments(order_id);
```

**Tiền kiểm dữ liệu ngày 26-12-2026.** Trên PG 17.12, [check_scales.py](check_scales.py) đã kiểm 39/39 lượt tham chiếu riêng lẻ, 13 mã ở mỗi cỡ S/M/L. Công cụ còn tính lại số lượt từ lịch TOML cho từng bước và kiểm mốc G9.4 từ manifest. Đối chiếu số hàng, nhóm, NULL và phân bố khóa. Lặp lại bằng `python3 -B docs/g9.5/check_scales.py` với Python 3.11+ và Docker như [fixture](fixture.md#tái-hiện-phép-đối-chiếu). Đây là kiểm tra dữ liệu trước triển khai. L94, client TDS và đo tải được kiểm riêng trong S0–S6.

Mỗi mã chỉ tham gia sau khi đúng trên dữ liệu chức năng và qua tiền kiểm trên đúng cỡ đo. C chạy SQL PG độc lập dựa trên [phép đối chiếu](fixture.md). D so từng cột, NULL, kiểu, thứ tự và số lần xuất hiện ở mọi lượt. Dùng các giá trị bind trong TOML, riêng R12.04 giữ `smallint = -32768` và `int = 6`. Không giới hạn đầu vào bằng LIMIT.

| Bước | Số hàng đầu ra và dấu hiệu phải kiểm trên dữ liệu đo |
|---|---|
| S0 | R12 có 6 hàng. R16 trả 501 hàng gồm khách 9 chưa đặt hàng. R17 giữ 900 tổ hợp |
| S1 | R27 và R30 mỗi ca 108 khách. R28 trả 100 đơn từ 901 đến 1.000. R29 trả 6 sản phẩm duy nhất |
| S2 | R31 trả 1.000 đơn, trong đó 100 đơn có LineCount bằng 0. R32 trả 500 đơn từ 301 đến 800 |
| S3 | [T1](cte.sql) trả 800 nhóm, 400 LastDay bằng NULL. T2 trả 400 nhóm, trong đó 200 nhóm có DeliveredCount bằng 2. Mỗi CTE chạy riêng |
| S4 | R33 trả 400 đơn. R34 trả 1.000 đơn, trong đó 600 LastDay bằng NULL gồm 200 đơn thiếu lượt giao và 400 đơn chỉ có ngày NULL |

## Bàn giao và quyết định

- **D** mở phiên bản lịch trong [workload.rs](../../crates/posql-bench/src/workload.rs), [runner.rs](../../crates/posql-bench/src/runner.rs) và [cầu nối lab](../../tests/performance/lab.py). Ghim SHA và hash A/B, dữ liệu, driver, công cụ, máy và lịch. Kiểm CLI mới đọc lại đủ 14 hồ sơ BENCH-94, đối chiếu với lệnh `verify` của bản gốc. Từ chối lịch, định danh hoặc baseline thiếu, sai phiên bản hay lẫn format. Trong lab, chọn format 3/4/5 tường minh, chặn format khác. Loader v5 riêng phải nhận M = 10.000, đếm đúng 2N−200 và băm cả Shipments. [Loader G9.4](../../tests/clients/orm/fixture94.py) và dữ liệu cũ giữ nguyên. Thêm test Rust cho số nhóm, thứ tự BA, sai hash, mẫu thiếu và sai hàng. Dùng bảng ánh xạ mã tường minh trong Rust và các worker. Loại bỏ cách cắt ba ký tự hoặc so `op >= "R22"` ở lịch mới. T1, T2 chỉ dài hai ký tự, mọi mã BENCH-95 đều yêu cầu so đúng thứ tự.
- **A** xác nhận bộ đếm, thời điểm ROW đầu, DONE và trạng thái phiên. **C** cùng D cho phép đúng cửa sổ 30 giây của `control` trong [worker PG](../../crates/posql-bench/src/postgres.rs) và [Dapper](../../tests/clients/orm/efcore/Bench94.cs), vốn giới hạn 15 giây. Cầu nối bắt đầu tính thời hạn chờ FINISHED sau khoảng đo đã định, giữ nguyên giới hạn chờ đồng bộ 30 giây. Không đổi thời hạn truy vấn PG 5 giây hoặc giới hạn phiên. Giữ tách thời gian đọc lạnh và toàn lệnh. Chỉ Dapper và Tedious quan sát được hàng đầu.
- **B** kiểm cây truy vấn, vị trí bind, tên che khuất, số lần dùng tham số và SQL thực phát. **C** đối chiếu OID, cache, số vòng lặp của SubPlan, bộ đệm và thời gian chờ PG. Khi có cảnh báo, tách chẩn đoán cho R16/R17 và mã liên quan, xem kế hoạch generic và custom của SQL do gateway phát trên dữ liệu lab. Đo thời gian PG, compiler, chờ hàng và ghi TLS ở lượt riêng. Không suy chi phí compiler bằng hiệu hai p95.
- **D** áp dụng [quy tắc đã kiểm](../g9.4/performance.md#quyết-định-khi-ghép). A/A cần cả ba tỷ số p95 trong [0,90–1,10] và ít nhất hai trong [0,95–1,05]. Mỗi phía của từng cặp cần ít nhất 100 lệnh. Thiếu mẫu hoặc A/A nhiễu thì ghi `inconclusive`. Khi đủ điều kiện, cảnh báo nếu ít nhất hai cặp có cùng chỉ số p95 B/A > 1,10 hoặc thông lượng B/A < 0,90. Ghi cả ba tỷ số và trung vị. Không đổi ngưỡng, chọn lại cặp hoặc sửa kết luận cũ khi thử lại. Sai dữ liệu, timeout, lỗi bất ngờ hoặc rò phiên và khóa thì dừng nhóm và điều tra.

S5 thử ngắt giữa cặp và chỉ dùng lại nhóm hoàn tất có manifest, dữ liệu và mẫu còn nguyên. Chạy lại nhóm dở từ A/A, từ chối đổi binary hoặc dữ liệu. Đo riêng hủy, cache, reload, đọc chậm và quay lui. S6 lưu dưới `docs/evidence/g9/<sha>/g9.5/bench/<run-id>/` theo [cấu trúc bằng chứng](../g9.4/performance.md#bằng-chứng-và-khả-năng-tiếp-tục), ghi tiến độ tối đa 10 giây mỗi lần và kiểm lại số liệu từ clone sạch. Chỉ đóng BENCH-95 khi đủ lịch, mọi ô so cặp S6 ổn định và xác minh ngoại tuyến đạt. Ghi riêng từng mã còn mở, nguyên nhân đã biết, chủ trì và cách tái hiện. Bàn giao chức năng độc lập với kết luận hiệu năng.
