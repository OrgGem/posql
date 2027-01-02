<!-- posql-review: source-branch=g99/d-integration reviewed-commit=f1617c9c12c9c83c0b216e87baec160c99172efe updated=2027-01-02T07:11:28Z -->

# Review `g99/d-integration` (G9.9 — biểu thức ngày và số tiền)

## Nền và cách nhánh này ghép

Tách từ `plan/g9.9@8a3941d`, cross-merge sâu với A/B/C — nhánh D chứa gần như toàn bộ lịch sử commit của cả bốn luồng (đúng mẫu hình đã thấy từ G9.7/G9.8, nơi D đóng vai trò "nơi sự thật cuối cùng gặp nhau"). Commit thuộc về D riêng (theo đường dẫn `tests/clients/orm/` và tiền tố docs D99):

- `a7069c7` test(orm): chạy LINQ, Dapper, Tedious, T-SQL và đọc liên kết thật qua các phiên bản format.
- `f48f6d6` test(orm): kiểm tổng hợp scalar, dữ liệu FK đổi, nguồn đổi tên và phục hồi cùng phiên (COMPOSE-99 gốc).
- `603bbee` test(integration): đối chiếu độ phủ theo lệnh, bác lệch kiểu hoặc luồng (`verify_d99.py`, `test_g99.py`).
- `691387e` test(orm): bảo vệ định tuyến chỉ-có-điều-kiện, tách phép trừ R72 khỏi phép chiếu của nó (mở rộng COMPOSE-99 sau kiểm chéo).
- `f1617c9` docs(D99): commit đang review.

## Luồng dữ liệu luồng D

D là nơi ba client ORM thật (EF Core/Dapper/Tedious) chạy cùng một tập 72 nghiệp vụ và đối chiếu từng ô với PostgreSQL độc lập. Điểm đáng chú ý nhất ở D99 so với các mốc trước là **D tự mở rộng bộ kiểm của chính mình ngay sau khi nhận kết quả kiểm chéo B/C**, không đợi đến S6: `691387e` thêm 6 ca mới vào `compose99.py` (nâng COMPOSE-99 từ 51 lên 57 lượt) để tái hiện đúng bốn hiện tượng vừa được sửa ở B (`1d870d3`) và C (`0bf882b`, `671bfef`):

1. **`"predicate-only"`** — `WHERE DATEDIFF(day,...)=1` với SELECT chỉ có cột trực tiếp — đúng kịch bản lỗi `0bf882b` (thiếu chứng cứ biểu thức khi output toàn Mapped).
2. **`"null-fallback"`/`"not-null-fallback"`** — `COALESCE(r.Paid,r.Paid) IS [NOT] NULL` — đúng kịch bản lỗi B đã sửa (bỏ sót COALESCE hợp lệ thuộc đường cũ).
3. **`"parentheses"`** — cột trong ngoặc `(i.Cost) AS Cost` cùng `DATEPART` — đúng kịch bản lỗi B thứ hai (phân giải sai cột còn ngoặc).
4. **`"mixed-difference"`** và **`"invalid-filter"`** — cả hai kỳ vọng `None`/từ chối: `(i.Cost+i.Cost)-e.LineTotal` (đúng phép tổng hợp ba toán hạng tôi nêu ở review kế hoạch, nay D tự kiểm độc lập trên schema **đã đổi tên/ánh xạ** — một lớp kiểm khác với test Rust nội bộ của B) và `DATEDIFF(hour,...)` (đơn vị không được hỗ trợ).

Đây là một thực hành tốt: thay vì chỉ tin các test Rust nội bộ mà B/C tự thêm, D tái hiện cùng hiện tượng ở tầng tích hợp, trên dữ liệu và schema đã đổi tên (để loại trừ khả năng test Rust "may mắn đúng" vì trùng tên cột/bảng với dữ liệu thật).

## Review citation

`docs/streams/d-integration.md@f1617c9` ghi rõ: "`bdb57e6` bổ sung `RelationPlan.expression_read`... `691387e` mở COMPOSE-99 lên 57 lượt... Đã chạy đủ 57 trên Release `4d7da84` sau sửa B/C." — xác nhận D đã tự chạy lại toàn bộ 57 ca trên đúng binary Release sau khi hai lỗi được sửa, không chỉ tin báo cáo của B/C.

## Rủi ro và giới hạn còn lại

1. **REG-99 còn 2/53 bước mở, cả hai đều được D ghi lại minh bạch thay vì ép qua**: (a) `LOAD-01` mặc định vượt ngưỡng 10ms p95 ở 1/9 lượt (đỉnh 11.764ms) trong khi cấu hình CI đạt 0/9 — cùng mẫu hình đã thấy ở LOAD-01 của G9.8; (b) bài đối chứng `quick` (không tính điểm) dừng hai lần ở đúng bước 20/32 trên binary G7, với quan sát "G7 có Sort ở cả bốn trang, ứng viên có 0 trên cùng tập" — D tự ghi rõ "Phép so kế hoạch này chưa xác nhận nguyên nhân lỗi", không suy diễn hay gán kết luận khi chưa đủ bằng chứng. Đây là kỷ luật minh bạch nhất quán, không phải một vấn đề của riêng D.
2. **Một lượt chẩn đoán tĩnh riêng** (không tính điểm, dùng `customers-v1`/10 client) không tái hiện được độ trễ đỉnh đã thấy lúc chấm LOAD-01 chính thức — D tự ghi "Chưa xác định nguyên nhân, chưa đủ để quy lỗi hoặc tuyên bố cải thiện tốc độ", đúng kỷ luật không lạm dụng benchmark để kết luận sớm.
3. Không tìm thấy lỗi đúng/sai mới trong phần tooling tích hợp của D kỳ này.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g99verify/wt-d-integration`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 409 passed; 0 failed
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

Độc lập biên dịch một harness liên kết trực tiếp `posql-catalog`/`posql-compiler` build từ chính nhánh này, nạp `docs/g9.9/commands.jsonl`: **40/40 lệnh biên dịch thành công với catalog v9**. Không chạy được `compose99.py`/`g99.py`/`life99.py` thật (cần `dotnet`, Docker/PostgreSQL và driver Dapper/Tedious thật — không có trong môi trường review); chỉ xác minh được phần Rust thuần qua `cargo test` và harness biên dịch độc lập.

## Kết luận

D tiếp tục đúng vai trò trung tâm: không chỉ tổng hợp kết quả A/B/C mà còn chủ động mở rộng bộ kiểm của chính mình ngay sau kiểm chéo, tái hiện độc lập cả bốn hiện tượng vừa được B/C sửa trên schema đã đổi tên. Hai bước REG-99 còn mở (LOAD-01 mặc định, đối chứng `quick`) được ghi lại minh bạch, không bị ép qua hay gán nguyên nhân khi chưa đủ bằng chứng. Không có lỗi đúng/sai nào được tìm thấy ở phần tooling D kỳ này.
