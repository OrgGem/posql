<!-- posql-review: source-branch=g97/d-integration reviewed-commit=3c62e6d95c25eee6c9de650ef293533c42b0d84d updated=2026-12-28T19:22:08Z -->
# Review: `g97/d-integration`

**Commit đã review:** `3c62e6d` · **So với:** `plan/g9.7` (`5c7e8be`, nền kế hoạch đã chốt)

**Lưu ý về cách G9.7 tổ chức nhánh.** Cross-merge liên tục. `git log g97/d-integration ^plan/g9.7 ^g97/a-tds ^g97/b-compiler ^g97/c-postgres` còn lại 2 commit D thực sự sở hữu (`3c62e6d`, `9c8b424`), cộng các commit nền chung (`PageSpec`/`ReadProof` ở `posql-core`) đã merge sớm sang A/B/C. Review đọc `crates/posql-core/src/{paging,read}.rs`, `tests/clients/orm/{g97.py,compose97.py}`, `tests/test_g97.py`.

## Luồng xử lý: `ReadProof`/`PageDomain::{JoinedGroup,UniqueLookup}` là phần lõi D giao cho cả ba luồng

Giống G9.6 (`PageSpec` do D khởi xướng rồi B/C tiêu thụ), `posql-core/src/read.rs` và hai biến thể `PageDomain` mới (`JoinedGroup`, `UniqueLookup`) là phần D đưa ra trước để A/B/C cùng build. `PageSpec::valid_shape` có một nhánh rẽ sớm cho `UniqueLookup`: chỉ hợp lệ khi `order` rỗng, `bounds == Top{take: 1}` và tham số đầu tiên là `BindValue::Int(Some(2))` — khớp đúng ADR 0013 ("Giữ TOP(2) qua bind, không tự ép về 1 hoặc tự thêm ORDER BY"). Test `unique_lookup_only_relaxes_order_for_the_bound_two` (tôi đã đọc trực tiếp diff) phủ cả hai chiều: nới lỏng yêu cầu `order` nhưng vẫn khóa chặt giá trị bind phải đúng `2`, và xác nhận `JoinedGroup` thì ngược lại — bắt buộc `order` không rỗng.

## `tests/test_g97.py`: kiểm ngay cả chính bộ kiểm FLOW-97, không chỉ kiểm chức năng

Đáng chú ý nhất ở nhánh D: `tests/test_g97.py` không chỉ chạy `g97.verify_flows`/`verify_reads` trên dữ liệu đúng — nó còn **mutation-test chính bộ kiểm đó**, dựng các bản sao dữ liệu cố ý sai (bỏ/lặp/đảo thứ tự một bước trong quy trình, đổi cùng một ô nguồn ở cả hai phía để kiểm bộ kiểm không chỉ so sánh hai bản đã hỏng giống nhau, đổi SQL độc lập để giả lập "trôi" giữa hai nguồn) và khẳng định `verify_flows`/`verify_reads` phải **tự nó** `raise RuntimeError` đúng thông điệp (`"bad link"`, `"wrong SQL"`) cho từng trường hợp. Đây đúng tinh thần "Kiểm bộ chấm bằng cách đổi một ô nguồn trên dữ liệu thử và yêu cầu phát hiện sai lệch" mà `docs/g9.7/acceptance.md` đặc tả cho FLOW-97 — và D đã làm việc này như một bộ test riêng, tách khỏi test chức năng thông thường, giảm rủi ro "bộ kiểm tự nó có lỗi nên luôn báo đạt".

## LOAD-01: giữ nguyên bằng chứng thất bại thay vì chạy lại tới khi qua

Commit `3c62e6d` ("retain failed LOAD-01 trials and verify application evidence without a regression seal") thêm `docs/g9.7/verify_regression97.py` và sửa `verify_history97.py` để **tách** việc xác minh bằng chứng chức năng khỏi yêu cầu niêm phong hồi quy — `verify.py --evidence-only` bỏ qua cổng LOAD-01 trong khi `verify.py` (không cờ) vẫn báo lỗi và trả mã thoát khác 0. Đây là cơ chế kỹ thuật cho phép `docs/g9.7/results.md` công bố "162/162, 660/660" (chức năng) đồng thời giữ "REG-97 còn mở" (hiệu năng) mà không phải chọn một trong hai — đúng kỷ luật tách "trạng thái hiệu năng khỏi chức năng" đã có từ G9.6.

## Rủi ro / góp ý

1. `tests/clients/orm/g97.py::STAGE` ánh xạ R43/R48 → giai đoạn 1, R44/R51 → 2, R46/R54 → 3, R49/R50 → 4 — khớp đúng thứ tự mở cú pháp của `docs/g9.7.md` ("Thứ tự ghép") nhưng không thấy test nào xác nhận *thứ tự ánh xạ này không đổi khi ai đó sắp xếp lại bảng kế hoạch* — một thay đổi tài liệu vô tình đảo thứ tự hai dòng trong bảng S0–S6 sẽ không tự động được `g97.py` phát hiện trừ khi người viết cũng nhớ sửa `STAGE`. Rủi ro nhỏ, mang tính quy trình hơn là kỹ thuật.

## Đã chạy kiểm để xác minh

Từ worktree sạch, **target riêng** (không dùng chung `CARGO_TARGET_DIR` với các worktree khác — xem chi tiết ở review `g97/integration`: lần đầu tôi dùng target dùng chung đã cho một kết quả test sai do cache chéo giữa các nhánh, phải dựng lại từ đầu để có số liệu đáng tin) tại `3c62e6d`: `cargo test --locked --workspace --all-features` → 327 passed, 13 ignored. `cargo clippy --workspace --all-targets --all-features -- -D warnings` và `cargo fmt --all --check` đều sạch.

## Kết luận

Không có vấn đề chặn. Phần D giao đúng phần lõi dùng chung, và đặc biệt đáng khen vì tự mutation-test chính bộ kiểm FLOW-97 thay vì chỉ tin nó đúng, cùng cách xử lý LOAD-01 minh bạch (giữ bằng chứng thất bại, không tìm cách chạy lại tới khi qua).
