<!-- posql-review: source-branch=g98/integration reviewed-commit=278d42c3d705f7eb1d6cfd6b6fd980cb219fb92d updated=2026-12-31T17:11:32Z -->

# Review `g98/integration` (G9.8 — tải quan hệ và scalar có thứ tự)

## Nền và cách nhánh này ghép

Giống G9.7, `g98/integration` đã chứa đầy đủ bốn đầu nhánh A/B/C/D trong một commit duy nhất khi tôi phát hiện ra nó — không có chuỗi merge tuần tự nhỏ để tách riêng từng lần ghép. Ứng viên sạch là `71f3c4b` ("Merge branch 'g98/d-integration' into g98/integration"), theo sau là hai commit tài liệu (`09c1466`→đã review ở `g98/d-integration`, rồi `278d42c` — commit đang review ở đây) ghi lại kết quả S6 trên chính `71f3c4b`.

## Kết quả tích hợp

Theo `docs/g9.8/results.md@278d42c`: trên bảy bảng tổng hợp PostgreSQL 17.12, cả ba client đọc đúng **62 nghiệp vụ, 186/186 tổ hợp, 756/756 lượt đọc**, cộng **16 CTE và 18 quy trình**; trong 96 lượt mới có 84 lượt mà bản G9.7 từng từ chối (tức format 8 mở đúng tập các câu lệnh mà format 7 không hỗ trợ, không mở rộng ngoài ý). REG-98 đạt **52/53** bước hồi quy — bước còn mở là `default` ở LOAD-01, **không phải** bị giấu đi: bảng kết quả liệt kê cả ba lần đo mặc định đều vượt ngưỡng 10ms p95 (23.807ms / 20.116ms / 17.180ms, 1–4 trên 9 lượt vượt), trong khi cấu hình CI (làm nóng lâu hơn: 3s/8s so với 1s/4s) đạt 0/9 lượt vượt. Đây là đúng kỷ luật minh bạch đã thấy ở REG-97 (51/53, cũng để mở thay vì ép qua).

**Tôi tự chạy độc lập `docs/g9.8/verify.py` cả hai chế độ** để xác nhận không có sự khác biệt giữa những gì script thực sự làm và những gì tài liệu mô tả:

```
python3 -B docs/g9.8/verify.py --evidence-only   → exit 0  (chỉ xác nhận chức năng, bỏ qua cổng hồi quy)
python3 -B docs/g9.8/verify.py                    → exit 1, in "REG-98 remains open for default"
```

Khớp chính xác với mô tả ở `docs/g9.8/results.md`: "Chế độ nghiệm thu trả 1 với thông báo `REG-98 remains open for default`."

## Kiểm độc lập bằng probe tự biên dịch (không cần `dotnet`)

`docs/g9.8/inputs.sha256` khớp hash SHA-256 thực tế của cả năm file đầu vào đã commit (`cases.json`, `commands.jsonl`, `compiler-v7.jsonl`, `flows.json`, `tsql.json`) — xác nhận các file này không bị sửa tay sau khi sinh.

Build `posql-core`/`posql-catalog`/`posql-compiler`/`posql-postgres`/`posql-bench` qua `cargo build --offline --locked --message-format=json`, trích rlib bằng `jq`, biên dịch `docs/g9.8/preflight.rs` bằng `rustc --extern` (bỏ qua duy nhất bước `python3 lab.py --build-client` cần `dotnet` — không có trong môi trường review — và dùng trực tiếp `commands.jsonl` đã commit làm input thay thế, đúng phương pháp đã áp dụng cho G9.6/G9.7):

```
PASS (so khớp byte-for-byte với compiler-v7.jsonl, không có diff)
32 EF commands, 8 shapes, 40 int parameters, peak 80 tokens, 4 compiled with v7
T98.01–T98.06: đúng 4× "Unsupported SELECT feature" và 2× "Ambiguous output label" như acceptance mô tả
```

Số liệu khớp chính xác với cả `plan/g9.8@a41478b` (verify trên `72b5b58`) lẫn chính commit này — tức compiler v7 không bị thay đổi hành vi giữa lúc lập kế hoạch và lúc ghép xong bốn luồng.

## Review citation xuyên suốt bốn luồng

`docs/status.md@278d42c` cập nhật bảng "Đồng bộ review G9.8" trỏ đúng tới các review tôi đã viết (`review/g98/a-tds@7905f1c`, `review/g98/b-compiler@d16d52f`, `review/g98/c-postgres@0f37ed1`, `review/g98/d-integration@8ac01d1`), và xác nhận tường minh: "B đã kiểm [bảng phân tuyến v7 và v8]... C đã kiểm [đếm theo cha xen kẽ COUNT toàn câu]... `Checked.scoped_counts` đã có ở nền `a5db713`" — đúng hai điểm rủi ro tôi nêu ở review kế hoạch (`a41478b`), nay cả hai đều dẫn chiếu tới commit cụ thể (`block_tests/dispatch.rs` của B, `catalog_lab/blocks.rs` của C) thay vì chỉ nói chung chung.

## Rủi ro và giới hạn còn lại

1. **LOAD-01 `default` chưa qua ngưỡng 10ms p95 ở cả ba lần đo**, trong khi cấu hình `CI` (làm nóng dài hơn) qua trót lọt. Đây không phải lỗi đúng/sai — là tín hiệu hiệu năng thật, và nhóm đã chọn cách đúng: để mở, không nới ngưỡng, không ép benchmark qua bằng cách thay đổi cấu hình đo. Đáng ghi nhận: chênh lệch peak giảm dần qua ba lần (23.8 → 20.1 → 17.2ms) nhưng số lượt vượt lại **tăng** ở lần 3 (1 → 1 → 4/9) — không đơn điệu, gợi ý nhiễu môi trường đo hơn là một hồi quy hệ thống; cần thêm lần đo hoặc cô lập tải nền trước khi kết luận.
2. **Phạm vi còn lại** (đã tự ghi trong "Phạm vi tiếp theo"): không hỗ trợ `SaveChanges`/DML/migration/transaction phía client/MARS/split query/stored procedure, tối đa ba khối và một cạnh nhân hàng. Đây là ranh giới milestone đã công bố, không phải thiếu sót.
3. Không tìm thấy lỗi đúng/sai mới ở tầng tích hợp ngoài những gì đã nêu riêng ở bốn review A/B/C/D.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g98verify/wt-integration`, `CARGO_TARGET_DIR` cô lập hoàn toàn khỏi bốn worktree A/B/C/D khác (bài học từ sự cố cache lẫn lộn giữa worktree ở G9.7).

```
cargo test --locked --workspace        → 382 passed; 0 failed (crate posql-postgres: 68 bao gồm các ca mới 7075073/32459da của C)
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

382 khớp đúng tổng của nhánh C (380, nhiều nhất trong bốn luồng) cộng hai test mà chỉ bản ghép mới có (xuất hiện khi A/B/C/D nằm chung một cây nguồn). Không có `0 failed` nào bị che giấu — log đầy đủ được lưu tại `/tmp/g98verify/integration-test-default.log` và `/tmp/g98verify/integration-clippy.log` trong phiên làm việc này.

## Kết luận

G9.8 ghép thành công bốn luồng với phần lõi (dispatch `blocks` tách biệt, bảng slot toàn câu, chặn row-multiplication theo khoá cha trước) được kiểm chứng độc lập ở nhiều lớp: test Rust, probe compiler tự biên dịch, và script xác minh hồ sơ ngoại tuyến — tất cả đều khớp số liệu công bố. REG-98 còn mở đúng một bước (`default` LOAD-01) và được để mở minh bạch thay vì ép qua, tiếp nối đúng kỷ luật đã thấy ở REG-97. Không có lỗi đúng/sai nào được tìm thấy ở tầng tích hợp.
