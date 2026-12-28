# BENCH-96 · Chi phí đọc từng trang

[Giới hạn](../g9.6.md#giới-hạn-kế-hoạch-và-review) · [Lịch đã chạy](bench.toml) · [Kiểm dữ liệu](check_scales.py) · [Chức năng](acceptance.md) · [Hồ sơ G9.5](../g9.5/results.md#bench-95)

**[Đã chạy từ S0 đến S6](results.md#bench-96).** [937 lượt và kết luận từng ô](comparisons.md). Chưa đủ 55 ô ổn định. Tái dùng trình đo Rust và quy tắc của BENCH-95. Tách hai câu hỏi. Bản mới có làm chậm cùng một nghiệp vụ so với bản đối chứng không? Khi ứng dụng đã biết khóa cuối, chi phí đọc tiếp khác bao nhiêu so với bỏ qua cùng số dòng? Không dùng số đo thay chứng cứ đúng dữ liệu. Không chạy PERF-08, `screen` hay 207 đường. Staging mở 0/11.

## Dữ liệu và mốc

- [Lịch](bench.toml) phiên bản 1 có SHA-256 `4f6171a27aab2fb27f0c376e289f7649434b4d410996f078c04bd5f76f28cf17`. D đưa nguyên tệp vào `tests/performance/workloads/g96.toml` khi triển khai, kiểm trùng byte và hash. Đổi lịch cần phiên bản và mốc mới. `status = "planned"` là metadata đã ghim.
- [Dữ liệu G9.5](../../tests/performance/fixtures/scale95.sql) có 109 khách, 2 vùng, 6 sản phẩm, N đơn, 2N−200 dòng hàng, 2N thanh toán, N lượt giao. S/M/L lần lượt N = 1.000, 10.000, 100.000. Ngày 27-12-2026 [đối chiếu trực tiếp PG](check_scales.py) đạt 33/33 phép đọc, 5.430 hàng, gồm cả NULL đầu tiên của R40. Kiểm lại bằng `python3 -B docs/g9.6/check_scales.py`. Đây là phép đối chiếu SQL PG và kỳ vọng độc lập, không chạy TDS.
- **Control v5** chạy R16v5 cùng cấu hình bảy bảng ở M với Dapper 10 phiên. A là [G9.5](../evidence/g9/7aa2d04/g9.5/manifest.json) tại `7aa2d04`, B là Release mới ở v5. Mỗi lần đo lại cả hai phía. Giữ nguyên 17 ô chưa kết luận S6 và cảnh báo R16 một phiên ở S4 của [BENCH-95](../g9.5/comparisons.md). Lịch này không thay các kết luận đó.
- **So sánh v6**. Với từng mã, A là Release đầu tiên đã đạt chức năng cùng format tại bước gắn trong TOML. S0 giữ R16v6. S1 thêm R35, R42 và O42. S2 thêm R36–R38. S3 thêm R39–R40. S4 thêm R41. Ghim bước, commit, hash và manifest riêng kể cả khi binary trùng. B là Release của bước đo. Không so A v5 với B v6. Thiếu binary gốc thì `blocked`, hai phía trùng hash thì `initial`.
- Dùng Release build cùng feature và example như [G9.5](../g9.5/runbook.md#chuẩn-bị-lab), tắt `POSQL_PROFILE` và `catalog-lab`. Khóa CPU, bộ nhớ, phiên bản, cấu hình, tình trạng máy, driver, cỡ dữ liệu, hash từng bảng, chứng cứ tiền kiểm và cả hai binary cho từng profile. Đo tuần tự khi máy rảnh. Kiểm dung lượng trước khi dựng PG và Docker. Không chạy build trên máy đo.

## R42 và O42

O42 là biến thể đối chứng ngoài 516 ca. Giữ đúng các cột, nguồn INNER, nhãn, chiều và thứ tự của R42. Bỏ điều kiện mốc và TOP, thêm OFFSET/FETCH. Cả hai dùng 100 hàng. Ở S1, ba client phải trả đúng cùng 100 hàng ở cả ba cỡ trước khi đo cặp trên cỡ tương ứng. So từng dòng với SQL PG độc lập và thứ tự của [kết quả chuẩn](check_scales.py).

```sql
SELECT o.Id AS OrderId, l.LineNo, l.Quantity
FROM dbo.Orders AS o INNER JOIN dbo.OrderLines AS l ON o.Id = l.OrderId
ORDER BY o.Id, l.LineNo
OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY
```

| Cỡ | R42 sau mã đơn, dòng | O42 bỏ qua | Mã đơn đầu trả về |
|---|---|---:|---:|
| S | 800, 2 | 1.600 | 801 |
| M | 8.000, 2 | 15.800 | 8.001 |
| L | 80.000, 2 | 159.800 | 80.001 |

Đơn 901–1.000 không có dòng nên cần trừ 200 ở M và L. C lưu riêng kế hoạch generic và custom của SQL gateway thực phát, kiểu bind, số dòng đã đọc, Sort, bộ đệm, spill, thời gian lập kế hoạch và thực thi. Với L thu thêm trang đầu cùng SQL. Tách chi phí tìm mốc của ứng dụng. So sánh O42 và R42 trên cùng B, client, scale và số phiên chỉ để chẩn đoán. Không coi đây là cặp hồi quy A/B, không yêu cầu PG chọn một loại scan cố định.

## Lịch và thời gian

Một lượt gồm làm nóng và đo. Mỗi nhóm cùng client, số phiên, format và mốc A chạy ba cặp hiệu chuẩn A/A theo thứ tự 12, 21, 12. Mỗi ô sau đó có một tham chiếu PG và ba cặp AB, BA, AB. Như vậy có 6 lượt mỗi nhóm cộng 7 lượt mỗi ô. `quick` chỉ chạy B một lần mỗi ô. [Tiền kiểm Rust](preflight.rs) tính lại số ô và số lượt từ TOML.

| Profile | Phiên và cỡ | Giây khởi động + đo | Lượt S0 / S1 / S2 / S3 / S4 / S5 / S6 | Ô so cặp S6 |
|---|---|---|---|---:|
| control | 10, M | 5 + 30 | 13 / 0 / 0 / 0 / 0 / 0 / 13 | 1 |
| quick | 1, S, ba client | 1 + 2 | 3 / 12 / 21 / 27 / 30 / 30 / 30 | — |
| regression | 1 và 10, M, Dapper | 3 + 7 | 0 / 0 / 0 / 0 / 0 / 200 / 200 | 20 |
| full | 1 và 10, L, theo TOML | 5 + 15 | 0 / 0 / 0 / 0 / 0 / 0 / 358 | 34 |

- Tổng kế hoạch **12 hồ sơ, 937 lượt**. Tối thiểu 3 giờ 28 phút 49 giây, chưa gồm dựng PG, tiền kiểm, khởi động process, chờ, dọn và phục hồi. S0 có 16 lượt. S5 có 230. S6 gồm 601 lượt trong ít nhất 2 giờ 41 phút 45 giây, 55 ô so cặp. Ghi cả thời gian thực. S6 chạy quick, control, regression, full.
- S5 thử dừng `regression` sau lượt 21. Giữ nhóm 1 đã khóa gồm 13 lượt. Nhóm 2 có 6 hiệu chuẩn, 1 PG và lượt A đầu đã chạy, phải làm lại từ lượt 14. Từ chối thay SHA, đường chạy, tham số, dữ liệu, hash, máy hoặc mẫu. Khi danh tính máy đổi, bỏ cả profile dở, đo lại A và B trên cùng máy trong thư mục mới. Không nối các nửa cặp. Ghi tiến độ tối đa 10 giây mỗi lần.

## Thay đổi công cụ và quy tắc kết luận

1. **D** mở `g96:` trong [workload.rs](../../crates/posql-bench/src/workload.rs) và [runner.rs](../../crates/posql-bench/src/runner.rs). Thêm record có phiên bản cho nhiều đối số thay vì trường `n` đơn. Kiểm đúng một trong `args` hoặc `by_scale`, đúng arity, kiểu, cỡ, giới hạn trang và tên thao tác bằng bảng tường minh. Ghi dạng tham số thực tế của từng client, kể cả khi skip và take dùng chung tên. Không suy SQL từ chuỗi mã hoặc nhúng giá trị vào SQL. Khóa thứ tự client Dapper, LINQ, Tedious, phiên tăng dần, nhóm theo format rồi bước, ca theo thứ tự ghi trong profile. Giữ đường cũ đọc lại 14 hồ sơ G9.4 và 17 hồ sơ G9.5 với cùng kết luận.
2. **D/C** mở [cầu nối](../../tests/performance/lab.py), [worker PG Rust](../../crates/posql-bench/src/postgres.rs), worker Dapper, LINQ và Tedious tương ứng. Phải so đúng giá trị, NULL, nhãn, kiểu và thứ tự trước từng ô. Hash gồm mã, đối số đã chọn theo cỡ, hàng theo thứ tự. Ghi số lệnh hoàn tất, p50, p95, p99, truy vấn/giây, hàng/giây và lỗi. Ghi p99 dưới 1.000 mẫu là chẩn đoán. Ghi thời gian hàng đầu chỉ với driver quan sát được. Không coi ToListAsync là mốc hàng đầu.
3. **D** giữ [cách tính](../../crates/posql-bench/src/metrics.rs). Mỗi phía cần ít nhất 100 lệnh. Ba tỷ số p95 A/A phải trong [0,90–1,10], ít nhất hai trong [0,95–1,05]. Thiếu mẫu hoặc nhiễu thì `inconclusive`. Nếu đủ điều kiện, cảnh báo khi ít nhất hai cặp p95 B/A > 1,10 hoặc ít nhất hai cặp thông lượng B/A < 0,90. Ghi cả ba tỷ số và trung vị theo cặp. Không bỏ cặp xấu, chọn lại mẫu hoặc nới ngưỡng. Dữ liệu sai, timeout, lỗi bất ngờ, phiên hay khóa tồn đọng buộc dừng và điều tra.
4. **A/B/C** tách lượt chẩn đoán khi có cảnh báo. A đo thời gian tới hàng đầu, ghi TLS và DONE. B ghi thời gian parse, resolve, emit và slot. C kiểm trang sâu, bội số JOIN, cache, kế hoạch và thời gian chờ PG. Không cộng các khoảng thời gian chồng nhau hoặc suy chi phí compiler bằng cách trừ p95.
5. Lưu `docs/evidence/g9/<sha>/g9.6/bench/<run-id>/` theo [bộ chứng cứ G9.5](../g9.5/runbook.md). Chỉ nghiệm thu BENCH-96 khi đủ lịch, cả 55 ô S6 đều ổn định và clone sạch tính lại được. Mỗi ô còn mở cần mã, người nhận, lý do và cách lặp lại. Không biến kết luận tải thành chứng nhận ứng dụng thật.
