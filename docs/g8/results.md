# G8 · Kết quả kiểm thử và quyết định ngày 25-12-2026

**Giữ G7 `f31d5a7` làm mốc lab.** Ứng viên [`b5d0933`](https://github.com/OrgGem/posql/commit/b5d09333349d1d09e833607ef3f2cfa738d90a37) đạt **12/13** tiêu chí. Đã chạy đủ 207 đường. Trên một triệu đơn, bốn trang hết Sort và cả tám cấu hình giảm p95 trung vị từ 91,76% đến 99,72%. Ba cặp trên dữ liệu nhỏ vượt ngưỡng PERF-08, trong đó hai cặp còn thiếu thông lượng.

[Phạm vi so với yêu cầu ban đầu](scope.md) · [Tiêu chí](acceptance.md) · [Quyết định](../evidence/g8/b5d0933/lab-20261224/decision.md) · [Manifest](../evidence/g8/b5d0933/lab-20261224/manifest.json) · [Kết quả 13 mã](../evidence/g8/b5d0933/lab-20261224/result.json) · [Chấm lại 207 đường](../evidence/g8/b5d0933/lab-20261224/load-result.json) · [Bàn giao](../status.md#bàn-giao-g8)

## Ba cặp chưa đạt

Mỗi lượt đọc trọn tập nhỏ tới trang rỗng. R là p95 G8/G7, giới hạn 1,10. T là tỷ lệ lượt mỗi giây G8/G7, tối thiểu 0,90. Đánh giá từng cặp trước khi làm tròn theo [tiêu chí khóa tại f8a4a66](benchmark.md). Giữ cả cặp đạt và trượt.

| Tải | Cỡ | Phiên | Cặp | p95 G7 (ms) | p95 G8 (ms) | R | T |
|---|---:|---:|---:|---:|---:|---:|---:|
| Customers | 1000 | 1 | 2 | 10,328 | 17,492 | 1,6936 | 0,9526 |
| Sales L | 256 | 1 | 3 | 57,550 | 67,531 | 1,1734 | 0,8544 |
| Sales L | 256 | 10 | 1 | 121,636 | 160,237 | 1,3173 | 0,8507 |

- **Customers 1.000, một phiên.** Cặp 2 của G8 có 6.419 lượt, p50 là 8,365 ms và p99 là 28,833 ms. p95 của lượt G8 thứ nhất và thứ ba là 9,894 và 9,844 ms. p95 của cả bốn RPC trong lượt chậm đều tăng. [Mẫu cgroup](../evidence/g8/b5d0933/lab-20261224/perf/customers/cpu.json) ở đường 21 không ghi nhận thời gian bị giới hạn CPU trong các khoảng đã lấy mẫu. Chưa xác định nguyên nhân.
- **Sales 256.** Hai lượt G8 chậm liên tiếp ở đường 12 và 13 khi chuyển từ 1 sang 10 phiên. [Dữ liệu từng lượt](../evidence/g8/b5d0933/lab-20261224/perf/sales/trials.jsonl) còn cho thấy p95 G7 cỡ 256 một phiên dao động 31,509–64,372 ms. Cần tách độ trễ PG, hàng đầu, phần ghi TLS và tải máy trước khi quy nguyên nhân cho ORDER BY. Giữ [dữ liệu cgroup](../evidence/g8/b5d0933/lab-20261224/perf/sales/cpu.json) riêng để chẩn đoán.
- **Việc tiếp theo.** D tái hiện đúng ba cặp ngoài lịch chấm với thứ tự đảo hai phía. A đo hàng đầu và thời gian ghi, C đối chiếu plan và chi phí PG, B kiểm mẫu SQL và bind. Chỉ xét lại sau khi khóa ứng viên mới, chạy lại hồi quy và toàn bộ 207 đường. Giữ mở [Q-01, Q-03, Q-04](../g4/inputs.md) cùng [staging 0/11](../g4/acceptance.md).

## PERF-08 · 114 đường

Đã hiệu chuẩn 18 đường. Trong 48 cặp G7/G8, 45 cặp đạt cả hai ngưỡng. Các phép so này phản ánh toàn bộ gateway, gồm thay đổi vòng đăng nhập và compiler. Hai phía cùng dùng SqlClient, xác minh TLS hai chặng, một PG mỗi phiên, NOCOUNT OFF. Không bật profiling trong cửa sổ chấm.

### Một triệu đơn

[24/24 cặp đạt](../evidence/g8/b5d0933/lab-20261224/perf/million/result.json). Mỗi lượt lấy đúng một trang. Giữa là sau khóa 500.000. Hai cột p95 là trung vị của ba p95 riêng từng bản, tính bằng ms. Cột R là trung vị của ba tỷ số theo cặp, phải ≤ 0,80. Giảm bằng 1 − R. T thấp nhất lấy trên ba cặp của mỗi dòng.

| Trang | Cỡ | Phiên | p95 G7 | p95 G8 | R | Giảm | T thấp nhất |
|---|---:|---:|---:|---:|---:|---:|---:|
| Đầu | 256 | 1 | 246,754 | 2,636 | 0,01043 | 98,96% | 94,57× |
| Đầu | 256 | 10 | 3540,182 | 9,742 | 0,00275 | 99,72% | 240,69× |
| Đầu | 1000 | 1 | 246,347 | 4,359 | 0,01769 | 98,23% | 54,61× |
| Đầu | 1000 | 10 | 3611,936 | 20,640 | 0,00571 | 99,43% | 117,89× |
| Giữa | 256 | 1 | 171,229 | 2,730 | 0,01576 | 98,42% | 59,63× |
| Giữa | 256 | 10 | 2168,012 | 10,033 | 0,00463 | 99,54% | 149,98× |
| Giữa | 1000 | 1 | 52,847 | 4,357 | 0,08245 | 91,76% | 11,49× |
| Giữa | 1000 | 10 | 639,304 | 21,070 | 0,03305 | 96,70% | 23,67× |

Cùng [PG 17.12](plans.md), bốn trang theo thứ tự trong [hồ sơ G7](../evidence/g8/b5d0933/lab-20261224/plans/million-before.json) có lần lượt 8.434, 8.434, 8.434 và 9.189 lượt trúng bộ đệm tại nút gốc. [G8](../evidence/g8/b5d0933/lab-20261224/plans/million-after.json) còn 1.029, 4.011, 1.029 và 4.011. Mỗi cây G8 có Limit, Nested Loop và hai Index Scan. Cả hai phía đọc 0 khối từ đĩa ở lần lấy kế hoạch. Chỉ mục khóa chính đủ cho bốn trường hợp đã kiểm. Không ép planner.

### Tập 2.501 hàng

[Customers](../evidence/g8/b5d0933/lab-20261224/perf/customers/result.json) đạt 11/12 cặp, [Sales L](../evidence/g8/b5d0933/lab-20261224/perf/sales/result.json) đạt 10/12. Bảng ghi khoảng nhỏ nhất tới lớn nhất giữa ba lần đo.

| Tải | Cỡ | Phiên | R | T | Đạt |
|---|---:|---:|---:|---:|---:|
| Customers | 256 | 1 | 0,886–0,888 | 1,114–1,142 | 3/3 |
| Customers | 256 | 10 | 0,867–0,898 | 1,133–1,151 | 3/3 |
| Customers | 1000 | 1 | 0,911–1,694 | 0,953–1,070 | 2/3 |
| Customers | 1000 | 10 | 0,970–1,010 | 1,039–1,062 | 3/3 |
| Sales L | 256 | 1 | 0,418–1,173 | 0,854–1,499 | 2/3 |
| Sales L | 256 | 10 | 0,801–1,317 | 0,851–1,227 | 2/3 |
| Sales L | 1000 | 1 | 0,948–0,976 | 1,017–1,055 | 3/3 |
| Sales L | 1000 | 10 | 0,933–0,982 | 1,016–1,182 | 3/3 |

Trong 96 đường đối chiếu có ít nhất 279 lượt mỗi đường. G8 xác minh 1.060.065.479 hàng tính cả các lần đọc lặp và K1 của Sales L. Số phiên PG đỉnh là 10. Quan sát tối đa 7 worker PG chạy song song. RSS cao nhất trên G8 là 15972 KiB. Dọn chậm nhất trong hai phía hết 9,390 ms. Tất cả các đường đã chấm kết thúc với 0 phiên, 0 khóa thử, 0 lỗi dữ liệu và 0 từ chối. p99 dưới 1.000 mẫu chỉ dùng cho chẩn đoán. [Dữ liệu M](../evidence/g8/b5d0933/lab-20261224/perf/million/trials.jsonl) và [mẫu CPU](../evidence/g8/b5d0933/lab-20261224/perf/million/cpu.json) lưu riêng.

## 93 đường kế thừa

| Nhóm | Số đường | Kết quả |
|---|---:|---|
| [G5/G5](../evidence/g8/b5d0933/lab-20261224/legacy/calibration/result.json) | 6 | 3/3 cặp ổn định ở lần hiệu chuẩn thứ hai |
| [PG, G5, G8](../evidence/g8/b5d0933/lab-20261224/legacy/reg/result.json) | 27 | 9/9 bộ ba đạt. R p95 0,852–0,896. T 1,092–1,131. Δ p95 truy vấn nhỏ cao nhất 1,727 ms so với mức 10 ms |
| [Phân trang G5/G8](../evidence/g8/b5d0933/lab-20261224/legacy/pages/result.json) | 24 | 12/12 cặp đạt. R 0,753–1,070. T 1,210–1,357 |
| [G6/G6](../evidence/g8/b5d0933/lab-20261224/calibration/result.json) và [RPC G6/G8](../evidence/g8/b5d0933/lab-20261224/compat/result.json) | 12 | Hiệu chuẩn đạt, 3/3 cặp đạt. R 0,768–0,862. T 1,300–1,318 |
| [Sales L trực tiếp và qua G8](../evidence/g8/b5d0933/lab-20261224/sales/result.json) | 24 | 12/12 cặp đạt. Δ p95 tối đa 62,393/120 ms ở cỡ 256 và 34,040/50 ms ở cỡ 1.000. Tối thiểu 25,66% và 32,68% tốc độ PG, ngưỡng 20% |

**Cần theo dõi thêm.** Ở [phân trang Customers](../evidence/g8/b5d0933/lab-20261224/legacy/pages/trials.jsonl) 256, một phiên, cặp đầu, p99 tăng từ 28,174 lên 47,344 ms. Tiêu chí phân trang G6 áp dụng cho p95 và tốc độ. Tỷ số p95 1,046 và tốc độ 1,213 đạt. Nhóm bộ ba có kiểm p99 riêng, tỷ số cao nhất 1,065. Tên vị trí `g6` trong công cụ G6 và `g7` trong công cụ G7 chỉ ứng viên G8 ở các phép so. Dùng mã băm để xác nhận từng bản.

## Ma trận nghiệm thu

| Mã | Kết quả | Bằng chứng và phạm vi |
|---|---|---|
| ORD-08 | Đạt | [30 test compiler](../evidence/g8/b5d0933/lab-20261224/checks.log), thay thứ tự ở customer_id ASC/DESC và order_id ASC. Giữ quy tắc SortKey nullable, alias, metadata và bind |
| DATA-08 | Đạt | [Customers](../evidence/g8/b5d0933/lab-20261224/plans/customers.json) và [Sales](../evidence/g8/b5d0933/lab-20261224/plans/sales-l.json) khớp. 18 biến đổi catalog Sales, OID và quyền trên phiên nóng. SqlClient 4 lệnh, 18 hàng SortKey mỗi hồ sơ. [Probe Customers](../evidence/g8/b5d0933/lab-20261224/legacy/probe/result.json) và [Sales](../evidence/g8/b5d0933/lab-20261224/probe/result.json) giữ hai và ba lần chuẩn bị SELECT mỗi lượt |
| PLAN-08 | Đạt | [Bốn trang M](../evidence/g8/b5d0933/lab-20261224/plans/million-after.json) kiểm 2.512 hàng, 2.000 mã đơn, khớp dấu kiểm PG và SqlClient. 4/4 có Sort ở G7, 0/4 ở G8. L còn Sort tại middle1000, đúng phạm vi |
| ADM-08 | Đạt | [Cả hai hồ sơ](../evidence/g8/b5d0933/lab-20261224/functional/lab.json) cấp P và S độc lập, hạn đầu 3.004 và 3.001 ms, đầy S nhận 50002. Tranh chỗ cuối và hạn tổng 10 giây kiểm bằng đồng hồ Tokio và bộ mở PG giả |
| PEER-08 | Đạt | [Kiểm IP](../evidence/g8/b5d0933/lab-20261224/functional/lab.json) có từ chối theo I, 18456, tạm dừng, hết hạn và phục hồi. NAT 16+1, IPv4 ánh xạ, cửa sổ 60 giây và 1.024 mục kiểm bằng unit test |
| LIFE-08 | Đạt | [Probe và rút cưỡng bức](../evidence/g8/b5d0933/lab-20261224/functional/lifecycle.json) phân biệt phiên PG, probe TLS, P và S. Mỗi pha chờ trong quá trình đăng nhập có ca dừng hoặc hết hạn bằng mô phỏng |
| COMPAT-08 | Đạt | [G1–G6](../evidence/g8/b5d0933/lab-20261224/checks.log) 17 ca, 8 từ chối và 22 ca REJ-06. [G7](../evidence/g8/b5d0933/lab-20261224/lab.json) kiểm 24 ca REJ-07, hai phiên, bit, COUNT, ISNULL, NOCOUNT, đổi dữ liệu và thiếu Orders |
| CAN-08 | Đạt | [TLS và khóa PG](../evidence/g8/b5d0933/lab-20261224/checks.log) CAN-04/06 dưới 125 ms khi ghi dở. Tám ca Sales khi TLS hợp lệ 92,054–151,764 ms. CA sai 5.014,343 ms, dưới 7 giây |
| OPS-08 | Đạt | [Hai image](../evidence/g8/b5d0933/lab-20261224/images.log) UID/GID 65532, hai hồ sơ, chính sách khởi động, TLS, kiểm log, SIGTERM. [Số socket và tác vụ](../evidence/g8/b5d0933/lab-20261224/functional/lifecycle.json) và dữ liệu tài nguyên theo đường |
| REG-08 | Đạt | 69/69 đường theo lịch G6 và G7, gồm hai nhóm A/A và 3 cặp cùng RPC |
| LOAD-08 | Đạt | [24/24 đường](../evidence/g8/b5d0933/lab-20261224/sales/result.json) so với đường PG đã đồng bộ ORDER BY |
| PERF-08 | **Chưa đạt** | [114 đường](../evidence/g8/b5d0933/lab-20261224/load-result.json) đủ dữ liệu. 3/48 cặp đối chiếu vượt ngưỡng, đủ 8 trung vị trên M |
| BACK-08 | Đạt | [Quay về G7](../evidence/g8/b5d0933/lab-20261224/back/rollback.json) trên Customers và Sales. Cùng đối chứng đã băm, SIGTERM với P=1 và S=1, đọc lại trong 410,082 và 409,866 ms, kết thúc sau 425,975 và 420,227 ms, 0 phiên và khóa |

**Giới hạn quan sát.** Khi quay lui, G7 đọc lại 256 hàng rồi duyệt trọn 2.501 khách qua 11 RPC hoặc 2.501 đơn và K1 qua 12 lệnh. Kiểm NOCOUNT mặc định bằng byte trong test Rust trên vòng xử lý phiên và kiểm hành vi qua SqlClient. Bài quay lui không đọc trực tiếp bit DONE_COUNT trên đường truyền. Các điểm ngắt ở từng pha bắt tay dùng luồng mô phỏng. Bài thực dùng socket cục bộ, chặn probe bằng khóa thật rồi kiểm 503 và phục hồi 200 trên cả hai hồ sơ. Khi P=S=2, tiến trình có thêm 6 socket so với nền, gồm 4 TDS và 2 PG. SIGTERM ghi 4 tác vụ, còn 2 phiên cố tình giữ tới hạn 10 giây. Dọn PG sau khi tiến trình thoát trong 163 ms. Đây là bài dừng cưỡng bức riêng, tách khỏi thời gian rút tự nhiên của BACK-08.

## Hiệu chuẩn và tính toàn vẹn

Từng dòng là sai lệch p95 vị trí B so với A, cùng binary ở hai vị trí. Cả ba cặp phải trong ±10%, ít nhất hai cặp trong ±5%.

| Đối chứng | Cặp 1 | Cặp 2 | Cặp 3 | Kết quả |
|---|---:|---:|---:|---|
| [G5 · 01](../evidence/g8/b5d0933/lab-20261224/legacy/rejected/01/result.json) | 11,45% | 1,76% | 1,19% | Loại |
| [G5 · 02](../evidence/g8/b5d0933/lab-20261224/legacy/calibration/result.json) | 1,09% | 2,35% | -1,04% | Đạt |
| [G6 · 01](../evidence/g8/b5d0933/lab-20261224/calibration/result.json) | -0,86% | 1,78% | 0,01% | Đạt |
| [G7 · Customers](../evidence/g8/b5d0933/lab-20261224/perf/customers/result.json) | 1,64% | 2,51% | 1,78% | Đạt |
| [G7 · Sales L](../evidence/g8/b5d0933/lab-20261224/perf/sales/result.json) | -2,70% | 0,42% | -1,65% | Đạt |
| [G7 · Sales M](../evidence/g8/b5d0933/lab-20261224/perf/million/result.json) | -2,26% | -7,06% | -0,14% | Đạt |

- [Manifest](../evidence/g8/b5d0933/lab-20261224/manifest.json) ghi bản đo, công cụ, băm binary, thời gian UTC và image. Dùng Rust 1.95.0, .NET SDK 10.0.405, Microsoft.Data.SqlClient 6.1.8, Debian 13, cgroup 4 CPU và 32 GiB. PG tạm 17.12, shared_buffers 128 MiB, work_mem 4 MiB. PG của bộ G6 lịch sử dùng NoTls trên loopback, các lượt G7 và G8 dùng TLS xác minh hai chặng. Riêng so G7/G8 đặt vùng nhớ dùng chung Docker PG 512 MiB ở cả hai phía.
- Từ 19:46:49 UTC ngày 24-12 tới 02:27:28 UTC ngày 25-12-2026. 207 đường trong lịch, cộng 6 đường hiệu chuẩn G5 lần đầu bị loại. [Lượt M dở](../evidence/g8/b5d0933/lab-20261224/perf/interrupted/million-initial/reason.json) dừng ở bước làm nóng G7/G7 vì bộ kiểm không xác nhận được danh sách backend, TLS và số phiên. Chưa phân biệt được nguyên nhân, 0 đường hoàn tất. Đã lưu riêng, khởi động lại trọn nhóm M cùng băm và cấu hình. Không đo thay cặp G8 đã trượt.
- [Hồi quy cục bộ](../evidence/g8/b5d0933/lab-20261224/checks.log) đạt 105 test Rust mặc định, 48 test Python, fmt, Clippy `-D warnings`, doc test, actionlint cho 5 workflow, build .NET Debug/Release, kiểm PG và SQL tham chiếu. Bảy ca Rust chạy riêng gồm `measure_compile`, ba ca `postgres_stalled_*`, `postgres_pages`, `postgres_sales` và `postgres_sales_million`. Dựng image từ nguồn phải chạy lại sau khi dọn cache BuildKit cũ của PoSQL do hết dung lượng. Cả bản nguồn và offline đều đạt.
- [LOAD-01 mặc định](../evidence/g8/b5d0933/lab-20261224/legacy/load-default.json) và [cấu hình CI](../evidence/g8/b5d0933/lab-20261224/legacy/load-ci.json) mỗi bài 9 cặp. Δ p95 lớn nhất 3,187 và 1,688 ms. [32 đường thử G8](../evidence/g8/b5d0933/lab-20261224/quick/result.json), [chẩn đoán](../evidence/g8/b5d0933/lab-20261224/diagnose.json), các bài probe, kiểm tra image và diễn tập quay lui nằm ngoài lịch 207. Dùng lịch hồi quy G8 đã khóa, không chạy thêm các lịch đo dài độc lập trước G6. Không tải SQL Server, không chạy bộ MSSQL Rust riêng. [CI 3/3](https://github.com/OrgGem/posql/actions/runs/51650163435) thuộc commit kế hoạch. Push nhánh review không kích hoạt CI dành cho main.

## Tái hiện

Xem [lệnh hồi quy](../../README.md), [image](../../deploy/README.md), [PG](plans.md), [lịch đầy đủ](benchmark.md) và [lệnh đối chiếu hồ sơ hiện có](scope.md#review-độc-lập). Kiểm bổ sung về tài nguyên trên Linux dùng [bộ quan sát riêng](../evidence/g8/b5d0933/lab-20261224/functional/lifecycle.py), chạy từ checkout sạch `b5d0933` với binary Release và client Debug, truyền tệp JSON đầu ra ngoài Git. Tệp này nằm ở commit tài liệu sau bản ứng viên. Không trộn dữ liệu chạy lại với hồ sơ đã lưu.

Chạy ở thư mục nhánh review đã có bằng chứng. Biến `repo` bên dưới trỏ tới checkout sạch của ứng viên, trên Linux có Docker, PostgreSQL lab đã ghim, Rust và .NET như trên.

```bash
set -euo pipefail
runner="$PWD/docs/evidence/g8/b5d0933/lab-20261224/functional/lifecycle.py"
repo="$(mktemp -d)/candidate"
out="$(mktemp -d)"
git worktree add --detach "$repo" b5d09333349d1d09e833607ef3f2cfa738d90a37
cd "$repo"
export CARGO_TARGET_DIR="$repo/target"
cargo build --locked --release --bin posql-server
dotnet restore --locked-mode tests/clients/dotnet
dotnet build --no-restore tests/clients/dotnet
python3 "$runner" "$out/lifecycle.json"
```
