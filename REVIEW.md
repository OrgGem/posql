<!-- posql-review: source-branch=g93/integration reviewed-commit=1ebeec6912fb1601194eb8da31416d68d2a21f8b updated=2026-12-26T14:30:00Z -->
# Review: `g93/integration`

**Commit đã review:** `1ebeec6` · **Base:** nhánh tích hợp (hợp nhất liên tục từ `g93/a-tds`, `g93/b-compiler`, `g93/c-postgres`, `g93/d-integration` trong suốt quá trình phát triển, không có tổ tiên chung duy nhất) — review này xét các commit riêng của việc ghép, không lặp lại nội dung đã review ở từng luồng (`review/g93/a-tds`, `review/g93/b-compiler`, `review/g93/c-postgres`, `review/g93/d-integration`).

## Cấu trúc khác biệt so với G9.2: cross-merge liên tục, không phải một lần ghép cuối

G9.2 có một commit nền duy nhất rồi bốn luồng hoàn toàn độc lập, ghép một lần ở cuối. G9.3 ngược lại: 18 commit merge rải khắp lịch sử (`git log --oneline origin/g93/integration ^origin/g93/a-tds ^origin/g93/b-compiler ^origin/g93/c-postgres ^origin/g93/d-integration` cho thấy toàn bộ phần "riêng của tích hợp" chỉ là các merge commit cộng với một commit docs cuối `1ebeec6`) — tức **bản thân `g93/integration` không chứa code riêng nào**, chỉ liên tục kéo tiến độ của bốn luồng vào cùng một nơi khi mỗi phần hoàn thành, rồi D viết tài liệu tổng kết. Đây là mô hình tích hợp liên tục (continuous integration) hợp lý hơn so với "bốn nhánh biệt lập rồi ghép một lần" của G9.2, vì giảm rủi ro phát hiện xung đột API muộn — đúng như ADR 0009 đã lường trước và D đã thực hiện đúng kế hoạch đó.

## Đã build và test lại toàn bộ workspace trên đúng commit này

Không chỉ đọc diff — đã tự chạy lại trên `1ebeec6`:

- `cargo test --locked --workspace`: **209/209 pass** (12 posql-catalog, 64+1 ignored posql-compiler, 4 posql-core, 28+4 ignored posql-postgres, 50+3 ignored posql-server, 51 posql-tds, 0 posql-core doctest) — khớp chính xác "209 test Rust" mà `docs/g9.3/results.md` công bố.
- `cargo clippy --locked --workspace --all-targets -- -D warnings`: sạch.
- `cargo fmt --all --check`: sạch.
- `cargo test --locked -p posql-postgres --features catalog-lab --lib --no-run`: biên dịch thành công (test thật cần Docker/PostgreSQL 17.12, không chạy được trong môi trường review này).

Đây là xác nhận độc lập quan trọng nhất: toàn bộ API thay đổi xuyên sáu crate (đặc biệt `BindValue::Typed`, `OutputOrigin::Computed`, `CatalogPlan::dependencies` mới) thực sự ráp khớp và không có `match` nào bị bỏ sót gây lỗi biên dịch hay panic lúc chạy test.

## `1ebeec6` — tài liệu kết quả và bằng chứng

117 file, 65.669 dòng thêm — áp đảo là `docs/evidence/g9/b439cd3/**` (JSON kết xuất từ chạy thật với Docker/PostgreSQL), đúng như `docs/branch-review.md` đã tự cảnh báo từ G9.2, **không đọc từng dòng**. Phần văn bản thật sự đáng đọc là `docs/g9.3/results.md`, trong đó mục "Lỗi phát hiện và cách xử lý" liệt kê trung thực 5 vấn đề gặp phải khi ghép và tích hợp:

1. Lỗi phân tích cú pháp Dapper R09 (`<@` bị hiểu nhầm) — đã review chi tiết ở `review/g93/b-compiler` (`1ddf528`).
2. Driver Tedious chặn ca R09.04 do kiểm mốc năm 9999 theo giờ địa phương khi `useUTC: true` tại UTC+7 — đã review ở `review/g93/d-integration` (`b91e5d9`).
3. PostgreSQL tự fold nhánh CASE không được chọn trong custom plan, gây tràn giả — đã review chi tiết ở `review/g93/c-postgres` (`bb9747b`, kèm test riêng `6b21f3a` của D).
4. Sự cố công cụ lab (JSON nhiều dòng từ PG, sửa bằng `jsonb_agg`) — vận hành thuần túy, không ảnh hưởng gateway.
5. Hết dung lượng đĩa Docker khi build lại — vận hành thuần túy, đã dọn và resume đúng SHA, giữ lại lịch sử lần thử đầu.

Cả 3 phát hiện kỹ thuật thật (1-3) đều đã có người chịu trách nhiệm sửa đúng, có test hồi quy, và được tôi xác nhận độc lập khi đọc code ở review của từng luồng tương ứng — không có phát hiện nào trong tài liệu này mà code không phản ánh đúng.

## Đối chiếu số liệu then chốt

- `docs/g9.3.md`/`acceptance.md` đặt mục tiêu "42/42 tổ hợp và 180/180 biến thể" — `results.md` báo cáo đạt đúng con số này qua cả EF Core LINQ, Dapper và Tedious. Không thể tái xác minh (cần Docker/PG/.NET/Node thật), nhưng con số nội bộ nhất quán giữa kế hoạch, acceptance và kết quả.
- Đổi ánh xạ vật lý sang tên có khoảng trắng/ký tự đặc biệt (`"Product.Items"`, `"Mixed SKU"`) cho kết quả trùng cả 180 ca mà "không có nhánh xử lý riêng cho tên vật lý này" — nhất quán với thiết kế catalog độc lập tên vật lý mà tôi đã xác nhận khi đọc code ở B/C.

## Rủi ro / góp ý

1. Giống G9.2, phần phụ thuộc Docker/PostgreSQL/.NET/Node thật (42/42 tổ hợp, 180/180 biến thể, 9 ca PG-93 adversarial, hai image) không thể tái chạy trong môi trường review này. Phần có thể xác minh độc lập (build, 209 test Rust, clippy, fmt) đều khớp tài liệu công bố — tín hiệu tốt nhưng không thay thế việc chạy lại thật.
2. Không phát hiện vấn đề kỹ thuật nào mới cần chặn trong các commit riêng của tích hợp (chỉ là merge + docs).

## Kết luận

G9.3 ghép sạch qua mô hình tích hợp liên tục, đúng với rủi ro "đổi kiểu dùng chung" mà ADR 0009 đã lường trước và chủ động phòng ngừa. Toàn bộ 209 test Rust sẵn có xanh, clippy/fmt sạch trên bản ghép thật (tự xác minh, không chỉ tin tài liệu). Ba phát hiện kỹ thuật thật trong quá trình (lỗi parser, quirk driver, hành vi PG planner) đều được xử lý đúng mức với test hồi quy, và tài liệu đi kèm trình bày trung thực cả các sự cố vận hành không liên quan đến code. Không có gì cần chặn trước khi đưa vào `main`, với lưu ý phần phụ thuộc PostgreSQL/Docker/driver thật chưa được tái xác minh độc lập trong phiên review này.
