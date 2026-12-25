# G8.1 · Hoàn thành PERF-08

**Chủ trì D81.2 và D81.4.** [G8](../g8/results.md) đạt 21/24 cặp nhỏ và 24/24 cặp trên một triệu đơn. Mục tiêu là **48/48 cặp** cùng **8/8 trung vị** trên một SHA mới. Giữ [công thức, thứ tự và ngưỡng G8](../g8/benchmark.md). Thực hiện hai lượt chẩn đoán trước khi dành máy cho 207 đường chính thức.

**[Cập nhật sau kiểm chức năng](results.md).** Lượt sàng lọc trên bản review đạt 8/9 cặp. Hoãn lịch 207 đường của G8.1, giữ PERF-08 mở và ưu tiên [G9](../g9.md). Các bước dưới đây lưu lịch gốc.

## Tái hiện ba cặp trượt

Số đường tính trong từng nhóm gồm cả hiệu chuẩn. Ở bảng này, A là G7 `f31d5a7`, B là G8 `b5d0933`. R là p95 B/A, T là thông lượng B/A, đo theo lượt đọc trọn tập tới trang rỗng.

| Nhóm · cỡ × phiên | Cặp · đường · thứ tự | p95 G7 → G8 (ms) | R | T | Cần kiểm trước |
|---|---|---:|---:|---:|---|
| [Customers](../evidence/g8/b5d0933/lab-20261224/perf/customers/trials.jsonl) · 1.000 × 1 | 2 · 21–22 · B/A | 10,328 → 17,492 | 1,6936 | 0,9526 | Cả bốn RPC cùng tăng p95. G8 ở hai cặp kề có p95 9,894 và 9,844 ms |
| [Sales L](../evidence/g8/b5d0933/lab-20261224/perf/sales/trials.jsonl) · 256 × 1 | 3 · 11–12 · A/B | 57,550 → 67,531 | 1,1734 | 0,8544 | K1, J1 và các J2. G7 cùng cỡ dao động 31,509–64,372 ms |
| Sales L · 256 × 10 | 1 · 13–14 · B/A | 121,636 → 160,237 | 1,3173 | 0,8507 | G8 ở đường 12 và 13 chạy liên tiếp. Đối chiếu theo thời gian và từng phiên |

[Giới hạn mới](limits.md) giữ SQL của cả ba trường hợp. Sáu cặp Sales 1.000 trong lịch chính đều đạt. Giá trị R = 1,0748 trong [quick đã lưu](../evidence/g8/b5d0933/lab-20261224/quick/result.json) và 1,23 trong lượt riêng của reviewer chỉ dùng để đề xuất điều tra. Theo dõi riêng p99 Customers 256 × 1 ở REG-08. Trên M, G8 đã giảm p95 trung vị 91,76%–99,72% tùy tổ hợp. Giữ lợi ích đó bằng kiểm tra kế hoạch và tốc độ riêng.

### Kiểm chứng dữ liệu gốc

Chạy từ gốc repo với công cụ ở `eaa4db2`. [Bộ chấm](../../tests/g8_verify.py) ghi kết quả vào thư mục đầu vào nên phải dùng bản sao. Kỳ vọng mã thoát 1, tệp trùng từng byte và [ba quyết định đã lưu](../evidence/g8/b5d0933/lab-20261224/load-result.json) gồm REG và LOAD đạt, PERF trượt. Đây là phép tính lại điểm từ dữ liệu đã lưu.

```bash
set -eu
old=docs/evidence/g8/b5d0933/lab-20261224
tmp=$(mktemp -d)
cp -R "$old" "$tmp/run"
rc=0
python3 tests/g8_verify.py "$tmp/run" --perf \
  "$tmp/run/perf/customers" "$tmp/run/perf/sales" "$tmp/run/perf/million" || rc=$?
test "$rc" -eq 1
cmp "$old/load-result.json" "$tmp/run/load-result.json"
```

## Tuần 1 và 2 · Hai lượt chẩn đoán

D bổ sung `tests/g81_diagnose.py`. Lọc [lịch hiện có](../../tests/g8_load.py) theo nhóm, cỡ và phiên, giữ số đường gốc. Dùng một máy riêng. Ghi phiên bản, giờ UTC, thời gian đơn điệu, CPU, giới hạn cgroup, RSS, I/O và phiên PG. Dựng đối chứng và ứng viên bằng thư mục build riêng. Tắt profiling trong hai lượt so cặp. Đo chi tiết từng công đoạn ở lượt bổ sung.

1. **Trước khi sửa.** So G7/G8. Với Customers rồi Sales L, mở đầu mỗi nhóm bằng 3 cặp G7/G7 cỡ 256 × 10 phiên theo thứ tự A/B, B/A, A/B. Áp dụng cùng tiêu chí hiệu chuẩn như bên dưới. Sau hiệu chuẩn Customers chạy 1.000 × 1 theo A/B, B/A, A/B. Sau hiệu chuẩn Sales chạy 256 × 1 cùng thứ tự, rồi 256 × 10 theo B/A, A/B, B/A. Giữ đường 12–13 liên tiếp. Mỗi đường mở gateway mới, làm nóng 15 giây và đo 60 giây. Ghi tối thiểu 100 lượt hoàn tất. Tổng 12 đường hiệu chuẩn + 18 đường so = **37 phút 30 giây** tối thiểu.
2. **Phân tích.** Nếu một tổ hợp trượt, giữ cả ba cặp và chạy lại tổ hợp đó với đo chi tiết. Nếu chưa tái hiện, ghi rõ và kiểm một lần có đo chi tiết cho mỗi tổ hợp. Dùng mã lượt tạm, số thứ tự phiên và trang trong lab để khớp các đoạn của cùng lượt chậm với lượt điển hình. Không cộng p95 của các đoạn. Tách thời gian mở kết nối khỏi thời gian đọc. Lưu phân bố thời gian của từng trang, cả trang rỗng. Không đưa dữ liệu hàng hoặc SQL client vào log.
3. **Sau khi ghép.** Thay B bằng G8.1 trên đúng máy, chạy đủ 30 đường mới với cùng giao thức. Tổng hai lượt tối thiểu **75 phút**, chưa gồm lượt đo chi tiết. Chỉ đề cử khi hai nhóm hiệu chuẩn đạt, 9/9 cặp đạt R và T, dữ liệu cùng số đếm đúng. Dùng kết quả để quyết định có chạy lịch dài. Không nhập các đường này vào kết quả chính thức.

### Chọn thay đổi theo bằng chứng

| Dấu hiệu quan sát cùng các lượt chậm | Người kiểm và phép phân biệt | Quyết định |
|---|---|---|
| Thời gian PG tăng trước khi nhận hàng đầu | C so thời gian khóa, catalog, chuẩn bị, kế hoạch nóng, buffer, I/O và worker theo [C81.4](postgres.md) | Đo riêng bước làm tăng thời gian. Kiểm lại chỉ mục PK và số lần chuẩn bị. Giữ kiểm quyền, khóa và số ô cache |
| PG ổn định, thời gian chờ kênh hoặc ghi tăng | A/C so thời gian mã hóa, ghi TLS, độ sâu hàng đợi và log với số gói. So G8 và bản chỉ ghép LOG-81 | Kiểm đường ghi không chờ trước. Nếu còn tăng do số lần ghi, thử gộp ghi trong giới hạn gói và lô hiện có, kiểm CAN và thời gian hàng đầu |
| Mẫu, bind, số lần prepare hoặc thời gian compile đổi | B/C so từng mã mẫu và băm với G8, cô lập commit B | Sửa sai khác ngoài V2 trước. Đo tách compiler nếu thời gian tăng, giữ quy tắc từ chối và metadata |
| Hai bản cùng chậm, GC client, CPU hoặc I/O máy thay đổi | D đối chiếu đồng hồ máy với CPU từng tiến trình, throttling, GC, trạng thái PG, lượt A/A và thứ tự hai phía | Xử lý tranh tài nguyên có bằng chứng rồi hiệu chuẩn lại. Nếu chưa rõ, báo chưa xác định. Không loại cặp đã chấm hợp lệ |
| Thông số từng đoạn ổn định nhưng cả lượt vẫn chậm | D kiểm thời gian giữa lệnh, đóng reader và chờ lịch chạy theo từng phiên | Tách thời gian client và server. Thay đổi công cụ đo phải khóa lại phiên bản và kiểm cả hai phía |

Mỗi thay đổi chỉ để tối ưu cần có phép thử riêng đối chiếu bản trước và sau với 3 cặp đảo thứ tự trên tổ hợp liên quan. Yêu cầu chỉ số đang xử lý tốt lên ở ít nhất 2/3 cặp và không làm trượt ngưỡng còn lại. Ghi cả trường hợp không giữ bản sửa. Nếu vẫn trượt sau vòng ghép, dừng đề cử và bàn giao hồ sơ theo tổ hợp cho người phụ trách. Không suy ra nguyên nhân chỉ từ một lượt tăng hoặc giảm.

## Tuần 3 · Đo chính thức

Theo [quy trình G8](../g8/benchmark.md) và [kế hoạch PG](../g8/plans.md). Dùng đúng G5 `316658d`, G6 `22b6e86`, G7 `f31d5a7` và một SHA ứng viên sạch. Rust 1.95.0, .NET SDK 10.0.405, SqlClient 6.1.8, khóa phụ thuộc, Release. Ghim PG 17.12, `shared_buffers=128MB`, `work_mem=4MB`, JIT bật, `plan_cache_mode=auto`. Dùng 512 MiB bộ nhớ chia sẻ cho container PG ở cả hai phía PERF. Ghi digest image và thông số thật trước khi chạy.

| Nhóm | Thành phần theo thứ tự | Đường | Thời gian tối thiểu |
|---|---|---:|---:|
| REG-08 | G5/G5 6, bộ ba PG/G5/ứng viên 27, phân trang 24, G6/G6 6, so RPC G6/ứng viên 6 | 69 | 214 phút 30 giây |
| LOAD-08 | PG trực tiếp và ứng viên trên L, 2 cỡ × 2 mức phiên × 3 cặp | 24 | 30 phút |
| PERF-08 | Customers 30, Sales L 30, Sales M 54. Mỗi nhóm gồm 6 đường G7/G7 trước các cặp G7/ứng viên | 114 | 142 phút 30 giây |
| **Tổng** | **93 đường kế thừa + 18 hiệu chuẩn + 48 đường nhỏ + 48 đường M** | **207** | **6 giờ 27 phút** |

- Giữ [ngưỡng lịch sử](../g8/benchmark.md#93-đường-kế-thừa) và cấu hình TLS riêng của 93 đường, gồm TDS TLS và PG NoTls ở phần G6. Bộ ba làm nóng 60 giây, đo 300 giây. Các đường còn lại làm nóng 15 giây, đo 60 giây. Chạy tuần tự, không chia cặp giữa hai máy. Nếu tách job 93 và 114, chuyển cùng bộ binary, xác minh băm và môi trường khi nhận.
- PERF dùng TLS xác minh cả hai chặng, S=16, ứng viên P=32 và I=16, một PG và một lệnh đang chạy mỗi phiên, NOCOUNT OFF, không pooling hay MARS. Không gửi probe, EXPLAIN hoặc lệnh phụ qua phiên tải. Tắt profiling khi chấm. Giữ phiên giám sát PG riêng đọc pg_stat_activity và pg_stat_ssl cùng tần suất ở hai phía. Chạy mỗi nhóm theo [đúng lịch](../../tests/g8_load.py) với 1 rồi 10 phiên, cỡ 256 và 1.000. Trên M chạy first256, first1000, middle256, middle1000, mốc giữa sau 500.000.
- Mỗi hiệu chuẩn PERF có 3 cặp G7/G7, 256 × 10, M dùng middle256. Tỷ lệ p95 B/A cả ba trong [0,90, 1,10], ít nhất hai trong [0,95, 1,05]. Trượt thì dừng nhóm phụ thuộc. Mỗi đường PERF cần ≥100 lượt hoàn tất. Tính phân vị theo thứ hạng làm tròn lên trên toàn bộ lượt sau làm nóng, tốc độ theo thời gian thực kể cả kết thúc lượt cuối. Dưới 1.000 mẫu dùng p99 để chẩn đoán.
- N lượt Customers phải có 11N hoặc 4N RPC và 2.501N hàng. Sales L cần 12N hoặc 5N lệnh và 2.502N hàng gồm K1. M cần N RPC và 256N hoặc 1.000N hàng. Không lỗi, sai số đếm hoặc sai dữ liệu. **Mỗi cặp** cần R ≤ 1,10 và T ≥ 0,90 trước làm tròn. **Mỗi tổ hợp M** cần trung vị của ba R ≤ 0,80. Báo đủ 48 cặp và 8 trung vị.
- [Điều phối](../coordination.md#điều-phối-g81) cập nhật tiến độ 30 giây một lần. Ghi riêng lần gián đoạn, phân biệt sai PID, TLS và ngân sách [theo C](postgres.md). Giữ cả dữ liệu dở. Sau khi xử lý nguyên nhân, chạy lại nguyên nhóm bị gián đoạn với băm không đổi. Riêng PERF, chạy lại cả hiệu chuẩn cùng nhóm Customers 30, Sales L 30 hoặc M 54 đường. Không ghép đường từ các lượt dở. Giữ kết quả trượt hợp lệ, tiếp tục nhóm độc lập khi an toàn. Đổi phiên bản ứng viên, SQL, client, fixture hay công thức phải chạy lại toàn bộ trên bản khóa mới.
- D dùng [ma trận 19 mã](acceptance.md) để kết luận. Kết quả PERF đạt riêng lẻ vẫn cần REG, LOAD, chức năng và bằng chứng trên cùng bản trước khi đổi mốc lab.
