<!-- posql-review: source-branch=g910/a-tds reviewed-commit=2eda126fb1c6a43a7996961f116e350916c202c6 updated=2027-01-02T18:11:40Z -->

# Review `g910/a-tds` (G9.10 — lọc theo danh sách khóa)

## Nền và cách nhánh này ghép

`g910/a-tds` tách từ `plan/g9.10@dd4dd74`. Cross-merge với B/C/D — không ai là tổ tiên thật của ai. Commit riêng của A: `a7069c7`-kiểu (đã đổi tên ở nhánh này thành các commit wire-level), cụ thể `a556f59` (kiểm byte giới hạn dây), `bd0545f` (ATTENTION/snapshot qua Tedious TLS), `6196a5f` (từ chối vai trò RPC bị hỏng, ACK trên dây), `08621b6` (so RPC/slot/metadata giữa hai catalog version), `d5a6176` (docs, commit đang review).

## Cập nhật 02-01-2027 · `2eda126`

Nhánh đã nhận commit `f8266d5` của B qua `2eda126` (Merge commit 'f8266d5' into g910/a-tds) — đúng commit tôi nêu còn thiếu ở lượt review trước. Tôi tự chạy lại toàn bộ `cargo test --workspace` trên worktree mới và xác nhận: **test `invalid_graph_edits_never_produce_an_approved_paged_statement` nay pass**, không còn ca đỏ nào. `docs/status.md@1cb7191` (bản ghép) cũng xác nhận đúng việc này, trích dẫn chính xác cả ba nhánh đã được sửa (A `2eda126`, C `335fb7e`, D `60a19db`) và khớp với review của tôi ở lượt trước.

## Luồng dữ liệu luồng A (phần sở hữu của A)

A910 tập trung vào giao thức dây cho định dạng RPC/SQLBatch mang danh sách khóa: `a556f59` kiểm 32/33 tham số, 32 slot cộng một hằng, đảo thứ tự khai báo trên dây — xác nhận các ca từ chối (50001) vẫn giữ nguyên số lần gọi PG và cho phép đọc tiếp cùng phiên, đúng nguyên tắc "lỗi trước executor không phá phiên" đã nhất quán từ các mốc trước. `bd0545f`/LIFE-910 xác nhận đúng 16 ACK trên dây khớp 8 sự kiện sau-flush ở bản lab, và quan trọng: **phân biệt đúng hai luồng epoch khi reload** — "giữ luồng cũ ở epoch 1 trong khi phiên mới thấy epoch 2 của v10" — tức không có race giữa phiên đang đọc dở và phiên mới kết nối trong lúc chuyển catalog.

## Rủi ro và giới hạn còn lại

1. **Job CI `rust-all-features` vẫn chưa có bằng chứng chạy thật** — tài liệu A tự ghi "Job GitHub Actions còn cần bằng chứng riêng", tiếp nối đúng điểm tôi đã nêu ở G9.9/G9.10 review kế hoạch.
2. Không tìm thấy lỗi đúng/sai nào khác trong phần code thuộc luồng A kỳ này.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g910update/wt-a-tds`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 434 passed; 0 failed (bảy crate, gồm posql-compiler 191 passed — sạch sau khi nhận f8266d5)
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

Độc lập biên dịch một harness liên kết trực tiếp `posql-catalog`/`posql-compiler` build từ chính nhánh này, nạp `docs/g9.10/commands.jsonl` vào catalog `lab-v10.toml` thật: **32/32 lệnh biên dịch thành công với v10**, khớp đúng số liệu công bố.

## Kết luận

Nhánh A nay tự đứng vững độc lập: `cargo test --workspace` sạch sau khi nhận commit sửa từ B. Phần code do A sở hữu (giao thức dây, ACK, epoch reload) không có lỗi đúng/sai mới. Điểm còn theo dõi duy nhất là bằng chứng chạy thật của job CI `rust-all-features`.
