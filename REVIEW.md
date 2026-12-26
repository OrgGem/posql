<!-- posql-review: source-branch=g94/integration reviewed-commit=d35a2e1bc1f74f4ac5e5a527595983339562c518 updated=2026-12-26T20:00:00Z -->
# Review: `g94/integration`

**Commit đã review:** `d35a2e1` · **Base:** nhánh tích hợp (`g94/d-integration` là tổ tiên trực tiếp, bản thân nó cross-merge liên tục từ `g94/a-tds`/`g94/b-compiler`/`g94/c-postgres` trong suốt quá trình phát triển, không phải ghép một lần cuối) — review này chỉ xét commit riêng của việc ghép, không lặp lại nội dung đã review ở từng luồng (`review/g94/a-tds`, `review/g94/b-compiler`, `review/g94/c-postgres`, `review/g94/d-integration`).

## Commit riêng của tích hợp

```
git log origin/g94/d-integration..origin/g94/integration
d35a2e1  docs: seal G9.4 functional evidence, preserve BENCH-94 warnings and hand off all four Rust streams
```

Chỉ một commit — đúng mô hình tích hợp liên tục của G9.3/G9.4: không có "bước ghép cuối" mang code riêng, vì các luồng đã cross-merge nhau suốt quá trình phát triển (xem review từng luồng). D chỉ còn việc viết tài liệu kết quả cuối cùng.

## Đã build và test lại toàn bộ workspace trên đúng commit này

Không chỉ đọc diff — đã tự chạy lại trên `d35a2e1`:

- `cargo test --locked --workspace`: **250/250 pass** (7 posql-bench, 13 posql-catalog, 86+1 ignored posql-compiler, 5 posql-core, 34+4 ignored posql-postgres, 53+3 ignored posql-server, 52 posql-tds) — khớp chính xác "250 test Rust" mà `docs/g9.4/results.md` công bố, phân biệt đúng với "250 test cấu hình mặc định" (không cộng nhầm hai lượt build khác nhau thành một con số gấp đôi).
- `cargo clippy --locked --workspace --all-targets -- -D warnings`: sạch.
- `cargo fmt --all --check`: sạch.
- `cargo test --locked -p posql-postgres --features catalog-lab --lib --no-run`: biên dịch thành công (test thật cần Docker/PostgreSQL 17.12, không chạy được trong môi trường review này).

Đây là xác nhận quan trọng nhất: crate `posql-bench` mới hoàn toàn, cộng với mô hình `RelationPlan` xuyên sáu crate, thực sự ráp khớp và build/test sạch trên bản ghép cuối cùng — không chỉ theo lời khai tài liệu.

## `d35a2e1` — tài liệu kết quả, trung thực về cả phần chưa kết luận được

Phần lớn thay đổi là `docs/evidence/g9/4183949/**` (không đọc từng dòng, như thông lệ các mốc trước). Phần văn bản đáng đọc — `docs/g9.4/results.md` — đã được đọc kỹ ở các review từng luồng (đặc biệt phần "BENCH-94" và "Sự cố và cách kiểm lại" liên quan tới D). Điểm tổng hợp đáng nhấn mạnh:

1. **Tiêu đề tự nhận đúng mức độ hoàn thành**: "Chức năng đã đạt trong lab. BENCH-94 còn mở." — không tuyên bố mốc đã đóng hoàn toàn khi vẫn còn một cảnh báo hiệu năng và một số phép so sánh "chưa đủ căn cứ" (ghi rõ trong bảng S6: "10 chưa thể kết luận" ở `regression`, "19 chưa thể kết luận, 1 cảnh báo" ở `full`).
2. **78/78 tổ hợp, 324/324 biến thể** qua ba client được báo cáo đạt, cùng BASE-94 xác nhận cả G9.3 lẫn G9.4-trên-format-3 vẫn giữ đúng 180 ca cũ — không thể tái xác minh trong môi trường review này (cần Docker/PG/.NET/Node thật) nhưng nhất quán nội bộ với acceptance.md và kế hoạch.
3. Mục "Sự cố và cách kiểm lại" ghi nhận minh bạch các vấn đề vận hành gặp phải (tín hiệu sẵn sàng bị đệm trong lab, LOAD-01 trượt do chia sẻ máy, một ca R16 báo lỗi timeout mơ hồ khi máy bận) — không che giấu, và đúng tinh thần "để BENCH-94 mở thay vì đóng vội" đã nêu ở review `g94/d-integration`.

## Rủi ro / góp ý

1. Giống các mốc trước, phần phụ thuộc Docker/PostgreSQL/.NET/Node thật (78/78 tổ hợp chức năng, toàn bộ BENCH-94, 53 bước hồi quy) không thể tái chạy trong môi trường review này. Phần có thể xác minh độc lập (build, 250 test Rust, clippy, fmt) đều khớp tài liệu công bố.
2. Không phát hiện vấn đề kỹ thuật nào mới cần chặn trong commit riêng của tích hợp (chỉ là tài liệu).

## Kết luận

G9.4 ghép sạch qua đúng mô hình tích hợp liên tục đã dùng ở G9.3: toàn bộ 250 test Rust sẵn có xanh, clippy/fmt sạch trên bản ghép thật (tự xác minh). Ba trụ cột kỹ thuật mới (JOIN nhiều nguồn/tự-JOIN, GROUP BY/HAVING, phép tập hợp) cùng công cụ đo hiệu năng mới (`posql-bench`) đều đã được kiểm tra kỹ ở từng luồng con, với nhiều lớp phòng thủ vượt yêu cầu tối thiểu của ADR 0010 (C tái tạo độc lập kiểu/NULL của aggregate, khóa cache được kiểm hệ thống qua đột biến từng trường, cảnh báo hiệu năng được điều tra thay vì bỏ qua hay báo động giả). Không có gì cần chặn trước khi đưa vào `main`, với lưu ý phần phụ thuộc PostgreSQL/Docker/driver thật chưa được tái xác minh độc lập trong phiên review này.
