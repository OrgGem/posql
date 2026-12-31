<!-- posql-review: source-branch=g98/d-integration reviewed-commit=8ac01d1a53eb3a8dbb01f0737aca5288cfde9547 updated=2026-12-31T17:11:32Z -->

# Review `g98/d-integration` (G9.8 — tải quan hệ và scalar có thứ tự)

## Nền và cách nhánh này ghép

Tách từ `plan/g9.8@a5db713`, cross-merge với A/B/C. Commit riêng của D:

- `d3aed8d` feat(core): giao kiểu khối và xuất cột theo vị trí (nhận chung với B làm nền).
- `9e025f3` test(orm): chạy EF Include thật, Dapper multi-mapping có kiểu và đọc Tedious theo vị trí trên cùng một phiên.
- `dee35fc` test(orm): kiểm R01–R62 và SQL batch, phát lại điều hướng liên kết từ chính ô dữ liệu đồ thị gốc.
- `713afc5` test(orm): từ chối các lần "pass giả" ở đồ thị, metadata, thứ tự scalar và đọc liên kết.
- `3ea056b` test(orm): kiểm chứng cứ ứng dụng và lõi qua v8, v7 và quay lui.
- `ab10186`, `ce62fa1`, `09c1466` docs(g98): ba commit tài liệu, commit cuối (`09c1466`) là commit đang review (`8ac01d1` chỉ sửa một dòng test MAP-96 không liên quan G9.8).

## Luồng dữ liệu luồng D

D là nơi duy nhất chạy ba client ORM thật (`EF Core`/`Dapper`/`Tedious`) trên cùng một session TDS và đối chiếu từng ô với dữ liệu gốc, không qua trung gian giả lập. `9e025f3` thêm `GraphReads.cs` (EF Include thật dùng `DbContext` riêng cho mỗi test, tránh rò rỉ tracking giữa các ca) và `tedious/g98.mjs` (đọc cột theo vị trí, không theo tên, khớp đúng cách A đóng gói COLMETADATA cho `OutputOrigin::Block`). Trình tự kiểm theo `D98.1-5` (từ `docs/streams/d-integration.md@ce62fa1`):

1. **D98.1** — kiểm kiểu khối và vị trí cột đến tay cả ba client giống nhau trước khi dùng LINQ thật (`d3aed8d` → `9e025f3`), 4/32 ca R61 qua trên v7, S0 với v8 giữ nguyên 660 lượt đọc cũ và 16 CTE — tức D xác nhận format 8 không phá vỡ bất kỳ hành vi v6/v7 nào đã có trước khi kiểm phần mới.
2. **D98.2** — `9e025f3`/`dee35fc`: Dapper dùng multi-mapping có khoá đầu đoạn (để gộp đúng cha-con mà không cần `SplitOn` tường minh phức tạp), Tedious giữ nguyên cột lặp tên (test cho đúng trường hợp B/C xử lý bằng `OutputOrigin::Block{ordinal}` theo vị trí). D kiểm từng ô trước khi gộp, sau đó gộp liên tiếp và đối chiếu từng đối tượng — hai lớp kiểm tách biệt để lỗi gộp sai không bị che bởi lỗi đọc ô sai hoặc ngược lại.
3. **D98.3** — S1–S4 lần lượt 16/24/28/32 ca cho cả ba client; sáu câu `T98` dùng 12 SQLBatch + 6 RPC, kiểm riêng hai chiều sắp xếp theo ngày nullable trên **từng** driver (không gộp chung một lần kiểm cho cả ba, vì cách mỗi driver biểu diễn NULL trong ORDER BY có thể khác nhau).
4. **D98.4** — `713afc5`/`3ea056b`: 24 truy vấn tracking, mỗi ca tạo lại `DbContext` để tránh cache tracking cũ làm sai kết quả; kiểm cùng instance, liên kết ngược (navigation property trỏ lại đúng cha), trạng thái `Unchanged` và số lượng entity. Đây là nơi `713afc5` ("từ chối pass giả") chủ động thử các biến thể sai nhãn/giá trị/liên kết/tổng hợp nhầm/sai SHA để xác nhận bộ kiểm **sẽ** fail khi nên fail, không chỉ pass khi nên pass — một bước tự-QA-bộ-kiểm hiếm thấy ở các luồng khác.
5. **D98.5** — `verify_d98.py`: ma trận và quay lui, tách báo cáo S0–S5 (chức năng) khỏi S6 (đánh giá ứng viên sạch, dùng binary Release riêng, không phải binary `dev` mà A/B/C dùng trong lab).

## Review citation

`docs/status.md@ab10186` xác nhận `plan/g9.8@a41478b` ("Review tự động...đề nghị hai ca hồi quy") đã được đọc trước khi tách năm nhánh triển khai. Không như B/C (không có mục citation trực tiếp bổ sung nào khác riêng cho D ngoài việc D là nơi tổng hợp sổ nhánh ở `status.md`).

## Rủi ro và giới hạn còn lại

1. **S6 dùng binary Release ứng viên sạch (`ef71c74`, nhận mã D tại `ce62fa1`) khác với binary `dev` mà A/B/C verify trong lab** — đây là chủ đích (giả lập đúng môi trường production) nhưng nghĩa là mọi kết quả S0–S5 (đã verify trong review của A/B/C) không tự động suy ra đúng cho S6; D phải tự chạy lại toàn bộ trên binary khác. Tôi không có quyền truy cập pipeline build Release ở môi trường review này nên không thể tự xác minh song song bước này — ghi nhận là giới hạn môi trường review, không phải lỗi của D.
2. **`09c1466` đổi dòng mô tả D98.1–5 từ "Đề xuất" thành "Đã kiểm S0–S5"** trong bảng nghiệm thu ở `docs/streams/d-integration.md`, nhưng không thấy cùng commit cập nhật trạng thái S6 (vẫn mô tả ở thì tương lai tại thời điểm `reviewed-commit` này: "D kiểm... giữ báo cáo S0–S5 riêng với S6"). Không phải lỗi, chỉ là S6 có vẻ chưa đóng tại thời điểm review này — nên khi marker `reviewed-commit` tiến lên ở lần sau, nên kiểm tra riêng xem S6 đã công bố số liệu cuối chưa.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g98verify/wt-d-integration`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 353 passed; 0 failed
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

(353 thấp hơn A/B/C vì D chưa merge các ca bổ sung mà A/B/C đã thêm riêng — 371/371/380 — đúng như kỳ vọng cho một nhánh triển khai chưa hoàn tất ghép chéo tại thời điểm `reviewed-commit` này; `g98/integration` đã có đủ 382.)

Không chạy được `tests/clients/orm/g98.py`/`pg98.py`/`life98.py` (cần `dotnet`, Docker/PostgreSQL và driver Tedious/Dapper thật — không có trong môi trường review này); chỉ xác minh được phần Rust thuần qua `cargo test`.

## Kết luận

D đúng vai trò "nơi sự thật cuối cùng gặp nhau": ba client thật, đối chiếu từng ô, và chủ động kiểm bộ kiểm của chính mình bằng cách thử pass giả trước khi tin kết quả. Chưa có lỗi đúng/sai nào được tìm thấy ở phần Rust; hai điểm trên là theo dõi cho lần cập nhật kế tiếp (đặc biệt là khi S6 công bố số liệu cuối).
