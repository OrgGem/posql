<!-- posql-review: source-branch=g95/integration reviewed-commit=0d711ea712d346c0d7938a35cc01c695c5eaac91 updated=2026-12-27T19:00:00Z -->
# Review: `g95/integration`

**Commit đã review:** `0d711ea` · **Base:** `g95/d-integration` là tổ tiên trực tiếp, bản thân nó cross-merge liên tục từ `g95/a-tds`/`g95/b-compiler`/`g95/c-postgres` trong suốt quá trình phát triển — review này chỉ xét commit riêng của việc ghép, không lặp lại nội dung đã review ở từng luồng.

## Commit riêng của tích hợp

```
git log origin/g95/d-integration..origin/g95/integration
7aa2d04  Integrate Rust G9.5 catalog scopes, nonrecursive CTEs and BENCH-95 for S6
0d711ea  docs: seal G9.5 functional checks, replay BENCH-95 and hand off 17 inconclusive comparisons
```

Hai commit — nhiều hơn một chút so với G9.4 (chỉ 1 commit docs cuối) vì `7aa2d04` còn chứa kết quả hợp nhất thật của S6 (chạy lại toàn bộ lịch BENCH-95 trên bản ghép cuối cùng), không chỉ là merge code thuần túy.

## Đã build và test lại toàn bộ workspace trên đúng commit này

Không chỉ đọc diff — đã tự chạy lại trên `0d711ea`:

- `cargo test --locked --workspace`: **286/286 pass** (9 posql-bench, 14 posql-catalog, 105+1 ignored posql-compiler, 7 posql-core, 41+4 ignored posql-postgres, 56+3 ignored posql-server, 54 posql-tds) — khớp chính xác "286 Rust mặc định" mà `docs/g9.5/results.md` công bố.
- `cargo clippy --locked --workspace --all-targets -- -D warnings`: sạch.
- `cargo fmt --all --check`: sạch.
- `cargo test --locked -p posql-postgres --features catalog-lab --lib --no-run`: biên dịch thành công (test thật cần Docker/PostgreSQL 17.12, không chạy được trong môi trường review này).

Đây là xác nhận quan trọng nhất: cấu trúc kế hoạch thứ ba (`ScopedPlan`, cây truy vấn lồng/CTE) thêm vào bên cạnh `join`/`relation` đã có, xuyên sáu crate, thực sự ráp khớp và build/test sạch — và quan trọng hơn, như đã xác nhận chi tiết ở `review/g95/b-compiler`/`review/g95/c-postgres`, có test hệ thống riêng xác nhận ba biến thể này **không bao giờ** lẫn nhau, đúng đáp lại rủi ro tôi từng nêu ở review kế hoạch G9.5.

## `7aa2d04`/`0d711ea` — tài liệu kết quả, trung thực về phần chưa kết luận

Phần lớn là `docs/evidence/g9/7aa2d04/**` (344.772 dòng, phần lớn từ 1.489 lượt đo BENCH-95 — không đọc từng dòng). Phần văn bản đã đọc kỹ ở review từng luồng (đặc biệt `docs/g9.5/results.md`), điểm tổng hợp đáng nhấn mạnh:

1. **Tiêu đề tự nhận đúng mức hoàn thành**: "Đạt chức năng trong lab... BENCH-95 còn mở" — nhất quán với mẫu đã thấy ở G9.4, không tuyên bố mốc đóng hoàn toàn khi còn 17/61 ô so sánh chưa kết luận.
2. **102/102 tổ hợp, 420/420 biến thể, 16/16 lần CTE** qua ba client được báo cáo đạt — không thể tái xác minh trong môi trường review này (cần Docker/PG/.NET/Node thật) nhưng nhất quán nội bộ với acceptance.md và kế hoạch.
3. Mục xử lý sự cố (đổi định danh máy giữa chiến dịch đo, lịch BENCH-95 bị ngắt giữa chừng) đã được review chi tiết ở `review/g95/d-integration` — ghi nhận minh bạch, không che giấu.

## Rủi ro / góp ý

1. Giống các mốc trước, phần phụ thuộc Docker/PostgreSQL/.NET/Node thật (102/102 tổ hợp chức năng, toàn bộ BENCH-95, 53 bước hồi quy, hai image × năm format) không thể tái chạy trong môi trường review này. Phần có thể xác minh độc lập (build, 286 test Rust, clippy, fmt) đều khớp tài liệu công bố.
2. Không phát hiện vấn đề kỹ thuật nào mới cần chặn trong các commit riêng của tích hợp.

## Kết luận

G9.5 ghép sạch qua đúng mô hình tích hợp liên tục đã dùng ở G9.3/G9.4. Toàn bộ 286 test Rust sẵn có xanh, clippy/fmt sạch trên bản ghép thật (tự xác minh). Cấu trúc kế hoạch mới (`ScopedPlan` cho truy vấn lồng/CTE) được tích hợp cẩn trọng, có test hệ thống xác nhận không lẫn với hai biến thể kế hoạch cũ — đúng phản hồi cụ thể cho rủi ro kiến trúc tôi nêu ở review kế hoạch. BENCH-95 tiếp tục kỷ luật đo lường nghiêm ngặt đã thấy ở G9.4 (không quy kết nhiễu thành kết luận, đo lại toàn bộ khi môi trường thay đổi giữa chừng). Không có gì cần chặn trước khi đưa vào `main`, với lưu ý phần phụ thuộc PostgreSQL/Docker/driver thật chưa được tái xác minh độc lập trong phiên review này.
