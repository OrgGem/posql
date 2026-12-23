# G6 · Tiêu chí nghiệm thu trong lab

**Tiêu chí đã khóa tại [14f35f4](https://github.com/OrgGem/posql/commit/14f35f40ef40eead74587e075cf4c401c0c87ccc).** Mười mã dưới đây áp dụng cho [kế hoạch bốn luồng](../g6.md). Xem [kết quả từng mã](results.md) và [cách chạy lại](benchmark.md). Mốc G5 là [316658d](https://github.com/OrgGem/posql/commit/316658d64fc55ce024c7e118ed583d2226f46cd1). Giữ [ma trận staging](../g4/acceptance.md) riêng ở 0/11.

## Điều kiện đạt trên cùng một SHA ứng viên

| Mã | Chủ trì và phối hợp | Điều kiện đạt và bằng chứng |
|---|---|---|
| PAGE-06 | D + B | SqlClient đọc đủ và đúng thứ tự từng giá trị trong [bộ chuẩn](workload.md), cả hai chiều, trang rỗng, biên int32, cỡ thay đổi, đổi phiên và hai client đồng thời. Với 256 hàng mỗi trang, 11 request, đúng 2.501 hàng duy nhất |
| PLAN-06 | B + C | Đúng SQL có kiểu, thứ tự bind, tham số lặp, NULL trong WHERE, alias và metadata. Kiểm tra cùng SQL đổi giá trị, khác SQL đổi statement. G5 vẫn đọc được trang hằng |
| REJ-06 | B + A/D | Đủ nhóm phủ định, 50001, không gọi executor, phiên tiếp tục đọc được. Không tăng giới hạn. Giữ lỗi muộn 50002 của kết quả quá lớn và đóng đúng phiên |
| LIVE-06 | C + B | Đọc đúng dữ liệu vừa commit. Không lẫn giá trị giữa phiên. Đổi quyền, kiểu, khóa chính, bảng cùng tên hoặc mapping sau làm nóng phải kiểm tra lại. Từ chối sai schema cả khi trang rỗng. Chỉ đọc bảng gốc |
| TDS-06 | A + D | So byte với G5 cho các trang hằng. So metadata và ROW của trang RPC tương đương. SQLBatch kết thúc DONE, RPC đúng DONEINPROC, RETURNSTATUS, DONEPROC. Đúng số hàng và EOM, không kết quả thừa. Giữ biên UTF-16 và phân mảnh TDS-05 |
| CAN-06 | A + C | Hủy, mất kết nối khi ghi bị chặn và PG chờ khóa, lỗi sau hàng đầu. Không công nhận trang dở, không ACK vào gói dở. Phiên còn lại đọc được. TLS hợp lệ dọn dưới 3 giây, TLS sai thất bại an toàn và dọn trong 7 giây theo CAN-05 |
| REG-06 | D + A/C | Độ nhiễu đạt, đủ 27 đường đo cũ, cả 9 cặp đạt ngưỡng bên dưới. Lưu riêng p99 ở 10 phiên, không bỏ lượt chậm |
| LOAD-06 | D + B/C | Đủ phép đo chuỗi trang mới ở cả hai cỡ. Đúng từng hàng và mốc, không lỗi, đủ mẫu, đạt ngưỡng thời gian cả lượt duyệt bên dưới |
| OPS-06 | D + A/C | Hồi quy, TLS hai chặng, image không đặc quyền, probe, số liệu, giới hạn phiên và SIGTERM đạt như G5. Mỗi đường đo về 0 phiên thử trong 5 giây. Không tăng trần gói 4.096 byte, kênh 8 hàng, kết quả 1.000 hàng và 1 MiB ước tính |
| BACK-06 | D + A/B/C | Khôi phục G5 cùng mẫu TOP hằng đã xác minh. Ghi diễn biến dừng, lần đọc thành công đầu tiên, kết quả duyệt lại và dọn hết phiên thử |

## REG-06 · Bảo toàn hiệu năng G5

1. Dùng cùng máy, build Release đã khóa, client, cấu hình PG, TLS, dữ liệu và đồng hồ như [phép đo G5](../g5/benchmark.md). Chạy hai bản G5 ở 10 phiên, ba cặp, mỗi đường làm nóng 15 giây và đo 60 giây. Chênh lệch tương đối p95 đọc đủ 256 hàng giữa hai vị trí phải trong ±5% ở ít nhất hai cặp và trong ±10% ở cả ba.
2. Giữ bài xen kẽ một hàng và 256 hàng trên bảng 256 hàng. Với mỗi mức 1, 5, 10 phiên, chạy nối tiếp ba lượt theo thứ tự PG/G5/G6, G6/PG/G5, G5/G6/PG. Mỗi đường làm nóng 60 giây và đo 300 giây, tối thiểu 10.000 mẫu mỗi loại mỗi đường. Tối thiểu 162 phút cho 27 đường.
3. Với mỗi cặp, tính R bằng chỉ số G6 chia G5 cùng mức và lượt, trước khi làm tròn. P95 đọc đủ 256 hàng có R ≤ 1,05. P95 hàng đầu và p99 đọc đủ có R ≤ 1,10. Thông lượng truy vấn 256 hàng có R ≥ 0,95. Đỉnh RSS và giây CPU gateway trên 1.000 hàng có R ≤ 1,10. Giữ LOAD-01 với p95 truy vấn nhỏ qua G6 trừ p95 PG trực tiếp ≤ 10 ms.
4. Đo thời gian tới hàng đầu, sau hàng đầu và đóng reader trên từng mẫu trước khi lấy phân vị. Khi p99 tăng, đối chiếu từng lượt với CPU, hàng đầu, thời gian ghi TLS và chờ kênh trong phép đo chẩn đoán riêng. Không suy ra chi phí một công đoạn bằng cách trừ hai phân vị.

## LOAD-06 · Giá của một lượt duyệt 2.501 hàng

- Chạy hai cỡ cố định 256 và 1.000 theo chiều tăng, ở 1 và 10 phiên, mỗi tổ hợp ba cặp. So G5 dùng TOP hằng với G6 dùng TOP tham số trên cùng dữ liệu, client và vòng lặp. G5 gửi trang đầu bằng SQLBatch, G6 gửi trang đầu bằng RPC. Từ trang thứ hai, cả hai dùng RPC và bind `@last`. Ghi rõ hình thức gửi trong manifest. G5 chưa hỗ trợ TOP tham số nên so sánh này đánh giá toàn bộ cách đọc mới.
- Đảo thứ tự hai đường sau mỗi cặp. Mỗi đường làm nóng 15 giây, đo 60 giây, tối thiểu 100 lượt duyệt hoàn chỉnh mỗi đường. Dành ít nhất 30 phút cho 24 đường này. Mỗi phiên chỉ thực hiện một request tại một thời điểm. Bắt đầu tính từ trước request đầu đến khi đóng reader của trang rỗng. Hoàn tất lượt đã bắt đầu, ghi thời gian thực và tách mẫu làm nóng.
- Mỗi lượt duyệt cần đúng 11 hoặc 4 request tùy cỡ. Mỗi cặp yêu cầu R p95 thời gian duyệt ≤ 1,10 và R số lượt duyệt hoàn chỉnh mỗi giây ≥ 0,90. Đây là ngưỡng kỹ thuật đề nghị. Ghi số mẫu, p50/p95/p99 từng trang theo vị trí và cả lượt, hàng/giây, CPU, RSS và số lần prepare. Trang rỗng không có thời gian hàng đầu. Ghi rõ khi p99 chỉ mang tính tham khảo vì ít mẫu.
- C lấy EXPLAIN trên PG với SQL do B sinh cho trang đầu, giữa và cuối, đối chiếu cách sắp xếp ở 1.000 hàng. Thử riêng việc thay cỡ và đổi mẫu liên tiếp. Dùng số liệu PG để phân tích. Không trộn các phép đo này vào hai bài xét đạt.

## Công cụ và hồ sơ D cần bàn giao

Chạy lại [hồi quy hiện hành](../../README.md) gồm fmt, Clippy, Rust, doc test, ca chạy riêng, Python, SqlClient với PG thật, hai tình huống CAN-04, G4, bộ chức năng G5 và [image](../../deploy/README.md). Ghi kết quả từng nhóm và ca bỏ qua. Chạy bộ mới trên checkout sạch. CI nhanh chỉ phát hiện lỗi sớm. Tách phép đo dài khỏi mỗi push.

D đã tạo `tests/g6_lab.py`, `tests/g6_load.py`, `tests/test_g6.py` và workflow thủ công cho G6. Giữ nguyên `tests/g5_load.py`, `tests/g5_lab.py` và `g5.yml` với mốc G4 của chúng. Kiểm tra bộ chấm mới tại biên, thiếu hoặc trùng đường, sai phiên bản, ít mẫu, sai số hàng, mẫu số 0, vượt p99 và bị gián đoạn. Bộ đếm cho lượt duyệt dùng tổng số trang kể cả rỗng, tách khỏi quy tắc hai câu mỗi cặp của G5.

Lưu riêng `docs/evidence/g6/<sha>/<run-id>/` với manifest, mã băm binary, phiên bản công cụ, lệnh tái hiện, ca theo mã, `progress.json`, `trials.jsonl`, `result.json` và quyết định. Ghi nguyên tử mỗi 30 giây gồm bài, đường hiện tại/tổng số, số phiên, giai đoạn, thời gian đã chạy và dự kiến còn lại. Không lưu bí mật, SQL thô, giá trị bind hoặc LOGIN7 vào log.

## BACK-06 · Điều kiện dừng và phục hồi

1. Dừng cấp lượt mới nếu sai dữ liệu, sai quyền, lỗi TLS, hủy không an toàn hoặc vượt ngân sách. Vô hiệu hóa mẫu TOP tham số ở client trước khi đổi gateway. Không phát lại trang đang dở.
2. Dùng hai cổng, hai role và binary G5 đúng SHA theo cách diễn tập [BACK-05](../g5/results.md). Xác minh ngừng nhận phiên, readiness 503 và dọn phiên G6 trong giới hạn 10 giây của lab. Đo riêng thời gian dừng G6 và thời gian tới lần đọc hợp lệ đầu tiên qua G5.
3. Mở kết nối mới trên G5, đọc mẫu 256 hàng, sau đó bắt đầu một lượt kiểm tra độc lập trên 2.501 hàng bằng TOP hằng. Đối chiếu cả trang cuối rỗng và `pg_stat_activity`. Xác nhận không còn phiên, lệnh hoặc khóa thử.

Chỉ giữ G6 trong lab khi cả 10 mã đạt trên cùng ứng viên. Nếu thiếu mẫu hoặc gián đoạn, ghi chưa đủ bằng chứng và chạy lại toàn bộ các lượt của tổ hợp bị ảnh hưởng. Khi đổi binary, chạy lại hồi quy và hai bài đo cho ứng viên mới. Nếu có lỗi, giữ G5 và giao lại mã ca cho luồng phụ trách. Không đóng Q-01, Q-03 hay Q-04 bằng kết quả lab.
