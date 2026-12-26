<!-- posql-review: source-branch=g94/d-integration reviewed-commit=41839491882fa903442489f7edc61fd6038b3392 updated=2026-12-26T20:00:00Z -->
# Review: `g94/d-integration`

**Commit đã review:** `4183949` · **So với:** cross-merge liên tục khiến d-integration không có một tổ tiên tên nhánh duy nhất với A/B/C (giống trường hợp các bản ghép trước) — xem "Lưu ý" bên dưới.

## Lưu ý về cách xác định phạm vi review

G9.4 cross-merge liên tục giữa bốn luồng — `g94/a-tds`, `g94/b-compiler`, `g94/c-postgres` đều là tổ tiên của `g94/d-integration` nhưng không ai là tổ tiên của ai (kiểm tra `merge-base --is-ancestor` theo cả hai chiều cho mọi cặp đều âm tính), nên áp dụng thuật toán cho nhánh tích hợp: lấy `git log g94/d-integration ^g94/a-tds ^g94/b-compiler ^g94/c-postgres ^plan/g9.4` để tìm commit riêng của D. Kết quả: `4183949`, `534d956`, `96ec08a` — cộng với các commit lõi (`a948a46`, `5c8283f` trong `posql-core`) và công cụ `posql-bench` (`a344031`, `8eea783`) được D viết nhưng bị cross-merge sang A/C ngay sau đó (vì A/C cần kiểu `RelationPlan`/dữ liệu benchmark để tự kiểm), nên không còn "độc quyền" theo thuật toán loại trừ dù vẫn là nội dung D viết — attribut theo đường dẫn file/tiền tố commit, nhất quán với cách đã làm ở `review/g93/d-integration`.

## `a948a46`/`5c8283f` — mô hình `RelationPlan` nền tảng cho toàn bộ G9.4

`posql-core/src/relational.rs` (107 dòng, mới) định nghĩa cách biểu diễn một kế hoạch quan hệ nhiều nguồn cực kỳ gọn: JOIN chỉ là một **chuỗi tuyến tính** (`valid_shape()` buộc mỗi cạnh giới thiệu đúng occurrence kế tiếp — `a.min(b) <= i && a.max(b) == i+1`), không phải đồ thị tùy ý — đủ cho phạm vi đã duyệt (tối đa 6 nguồn, 5 cạnh, tự-JOIN dùng occurrence khác nhau của cùng bảng) nhưng từ chối sạch mọi cấu trúc ngoài phạm vi đó. `null_extended(occurrence)` tính đúng việc NULL lan truyền qua nhiều cạnh JOIN không liền kề (RIGHT JOIN ở cạnh sau mở rộng NULL cho mọi occurrence phía trước nó) — có test riêng xác nhận đúng kịch bản tôi nêu ở review `plan/g9.4` (một self-JOIN rồi một RIGHT JOIN khiến cả hai occurrence đầu cùng nullable). `5c8283f` thêm đúng một dòng chặn: catalog cũ (format < 4) không được chấp nhận `relation.is_some()` — ranh giới tương thích ngược rõ ràng, một dòng, dễ kiểm.

## `posql-bench` — công cụ đo hiệu năng mới, thiết kế cẩn trọng chống kết quả giả

Crate mới hoàn toàn (`main.rs`, `runner.rs`, `metrics.rs`, `postgres.rs`, `workload.rs`, ~1.6K dòng qua `a344031`/`534d956`/`4183949`/`8eea783`), đúng vị trí kiến trúc đã định ở kế hoạch (`crates/posql-bench/`, ngoài image gateway). Điểm thiết kế đáng chú ý nhất: **mỗi nhóm mẫu đo được "niêm phong" (seal) gắn với cả fixture, manifest và nhận dạng máy** — `group_seal()` băm cùng lúc `manifest.json`, `fixture.json` và dữ liệu mẫu; hàm `inputs()` còn băm thêm danh sách CPU được phép chạy (`/proc/self/status: Cpus_allowed_list`) và phiên bản `node`/`dotnet`/`python3`. Hệ quả: không thể vô tình so sánh hai lượt đo thu thập trên cấu hình CPU hoặc runtime khác nhau mà tưởng là cùng điều kiện — đúng bài học mà `docs/g9.4/results.md` tự ghi nhận ("Lượt phát triển dùng CPU 1-3... S6 giữ máy riêng").

## Quy trình xử lý cảnh báo hiệu năng R17 là điểm sáng về kỷ luật đo lường

Đọc `docs/g9.4/results.md` (ở nhánh ghép) cho thấy D không chỉ chạy benchmark rồi báo cáo số — khi lịch `full` phát hiện p95 R17 (Dapper 10 phiên) vượt ngưỡng ở hai trong ba cặp so sánh, D **không kết luận ngay là hồi quy**: thay vào đó đo lại có kiểm soát (máy riêng, không chia sẻ CPU với build khác) và xác nhận cảnh báo không lặp lại (tỷ số p95 giảm từ 1,144/1,293/0,924 xuống 1,004/1,041/0,896). Việc này đòi hỏi kỷ luật thực sự: dễ dàng hơn nhiều nếu chỉ báo "đạt" hoặc "có hồi quy nhẹ" dựa trên lần đo đầu, nhưng D chọn cách tốn công hơn — đo lại, cô lập biến nhiễu, rồi mới kết luận "chưa có cơ sở kết luận hồi quy bền vững, giữ BENCH-94 mở". Đây là thực hành đo hiệu năng tốt hơn hẳn mức tối thiểu cần thiết để "qua được" một review.

## `96ec08a`/fixture — mở rộng bộ kiểm biên

`guards94.py`/`guards94.mjs` (171 dòng) kiểm các ranh giới SQLBatch/RPC qua JOIN/nhóm/tập hợp — tiếp nối đúng mẫu `guards92`/`guards93` đã có từ các mốc trước, không phát minh lại cách tiếp cận.

## Đã chạy kiểm để xác minh

`posql-core`/`posql-bench` không có nhiều unit test riêng ngoài phần được tính trong tổng 250 test của bản ghép `g94/integration` (**5/5** `posql-core`, **7/7** `posql-bench`, xác nhận ở `review/g94/integration`). Phần benchmark thật qua Docker/PG/.NET/Node không chạy được trong môi trường review này.

## Kết luận

D tiếp tục đúng vai trò "sở hữu core + công cụ đo + đối chiếu ứng dụng thật". Mô hình `RelationPlan` là nền tảng gọn và đúng cho toàn bộ tính năng JOIN/nhóm/tập hợp của G9.4, và cách D xử lý cảnh báo hiệu năng R17 (đo lại có kiểm soát thay vì kết luận vội) là một thực hành kỹ thuật đáng ghi nhận. Không có vấn đề cần chặn.
