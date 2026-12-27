<!-- posql-review: source-branch=g95/d-integration reviewed-commit=a9f27982967962e5ece06e8e8e7d5285c14cf09e updated=2026-12-27T19:00:00Z -->
# Review: `g95/d-integration`

**Commit đã review:** `a9f2798` · **Base:** cross-merge liên tục khiến d-integration không có một tổ tiên tên nhánh duy nhất với A/B/C (giống G9.3/G9.4) — dùng `git log g95/d-integration ^g95/a-tds ^g95/b-compiler ^g95/c-postgres ^plan/g9.5` để tìm commit riêng của D.

## Commit D thực sự sở hữu

`c71afb0` (S0 — core/fixture/lịch), `1974d11`/`90fbb37` (ghi nhãn lịch BENCH-95), `f05a56f` (lịch BENCH-95 theo format, fixture bảy bảng), `dc4c809` (test TDS mức ứng dụng cho cú pháp mới), `6160019` (ghi nhận review kế hoạch), `a9f2798` (hand-off). Commit lõi `e4ff764` (`ScopedPlan` trong `posql-core`) và fixture `d7f0b54` được D viết nhưng bị cross-merge sang A/B/C ngay khi cần để build — review nội dung kỹ thuật chính đã nêu ở `review/g95/b-compiler`/`review/g95/c-postgres`, ở đây chỉ nhấn mạnh phần D sở hữu rõ ràng.

## `f05a56f` — mở rộng `posql-bench` đúng cấu trúc, không viết lại

Thêm 8 fixture SQL tham chiếu (`r27.sql`…`t2.sql`) và `workloads/g95.toml` cho BENCH-95, tái sử dụng nguyên khung `posql-bench` đã xây ở G9.4 (CLI, seal theo máy/fixture, ba cặp A/A-A/B-B/A). Không có kiến trúc mới nào trong công cụ đo — đúng tín hiệu tốt rằng hạ tầng BENCH-94 đã đủ tổng quát cho một dạng truy vấn hoàn toàn khác (truy vấn lồng thay vì JOIN phẳng).

## `dc4c809` — kiểm mức ứng dụng độc lập với ma trận đóng băng

`guards95.mjs`/`guards95.py` dùng Tedious thô (không qua ORM) để xác nhận lại SQLBatch/RPC cho các ranh giới ngữ nghĩa ba trị và cardinality — tiếp nối đúng mẫu `guards91`-`guards94` đã có, không phát minh cách tiếp cận mới mỗi mốc.

## Xử lý sự cố môi trường trong chiến dịch BENCH-95 — tiếp tục kỷ luật đã thấy ở G9.4

`docs/g9.5/results.md` (đọc ở nhánh ghép) ghi nhận: giữa chiến dịch đo S6, môi trường chạy bị gián đoạn và **đổi định danh máy** (`3fb5b917` → `03e80006`). D không vá dữ liệu hay nối hai nguồn đo khác máy — toàn bộ 476 lượt `full` được đo lại từ đầu trên máy mới, và 16 hồ sơ đã hoàn thành trước đó được kiểm lại độc lập để xác nhận không bị ảnh hưởng ngầm. Đồng thời phát hiện CLI build lại cho S6 có hash khác S0-S5 (do khác build ID của `.NET` DLL, mã nguồn client giữ nguyên) — được kiểm và ghi chú rõ thay vì bỏ qua một khác biệt hash nhỏ. Đây là ví dụ cụ thể cho việc "seal" (niêm phong theo máy + fixture) được xây ở G9.4 — tôi từng khen là "chống kết quả giả" — thực sự phát huy tác dụng: phát hiện đúng lúc một chiến dịch đo bị nhiễu bởi thay đổi hạ tầng, thay vì âm thầm trộn lẫn.

## Kết quả BENCH-95: 17 ô chưa kết luận, không có cảnh báo thật

61 ô so sánh ở S6, 44 ổn định, 17 chưa kết luận — toàn bộ 17 ô đều do nhiễu A/A (hiệu chuẩn chính nó không ổn định), không phải chênh lệch A/B thật. D không cố quy kết các ô này thành "đạt" hay "có hồi quy" khi chưa đủ căn cứ ("Không dùng kết luận cũ thay bằng kết quả chọn lọc"). Một cảnh báo p95 ở bước trung gian (S4, Dapper R16 một phiên) được ghi nhận nhưng không đủ dữ liệu S6 để xác nhận hay bác bỏ — giữ nguyên trạng thái mở thay vì tự ý đóng.

## Đã chạy kiểm để xác minh

`posql-core`/`posql-bench` được tính trong tổng 286 test của bản ghép `g95/integration` (**7/7** posql-core, **9/9** posql-bench, xác nhận ở `review/g95/integration`). Phần benchmark thật và test ứng dụng qua Docker/PG/.NET/Node không chạy được trong môi trường review này.

## Kết luận

D tiếp tục đúng vai trò sở hữu core + công cụ đo + đối chiếu ứng dụng thật, không viết lại kiến trúc đã chứng minh ổn định (chỉ mở rộng fixture/workload). Cách xử lý sự cố đổi máy giữa chiến dịch đo (đo lại toàn bộ thay vì vá) và việc không quy kết 17 ô chưa kết luận thành kết quả giả là thực hành kỹ thuật đáng ghi nhận, tiếp nối đúng kỷ luật đã thấy ở G9.4. Không có vấn đề cần chặn.
