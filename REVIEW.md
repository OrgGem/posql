<!-- posql-review: source-branch=g910/integration reviewed-commit=1cb7191814665701025cd05e45f71abe69d18218 updated=2027-01-02T18:11:40Z -->

# Review `g910/integration` (G9.10 — lọc theo danh sách khóa)

## Nền và cách nhánh này ghép

`g910/integration` chứa đầy đủ bốn đầu nhánh A/B/C/D. Ứng viên sạch ban đầu `fa4b6f2`, sau đó ứng viên sạch thứ hai `e5f193e` (gồm A `2eda126`, B `1d08604`, C `3fa2961`, D `991e94e` — tất cả đã qua review), rồi một commit tài liệu `1cb7191` (commit đang review) ghi lại kết quả sau review.

## Cập nhật 02-01-2027 · `1cb7191`

Ba việc lớn kể từ lượt review trước, tất cả đều trực tiếp phản hồi các điểm tôi nêu ở bốn review A/C/D/integration trước đó:

1. **Cả ba nhánh A, C, D đã nhận `f8266d5` của B** — vấn đề "ba trong bốn nhánh nguồn có `cargo test` đỏ" tôi nêu ở lượt review trước nay đã đóng. `docs/status.md@1cb7191` tự ghi rõ: "A, C và D đã nhận thay đổi mở format 10 nhưng thiếu test đồng hành `f8266d5` của B... Đã ghép đúng commit này vào A `2eda126`, C `335fb7e`, D `60a19db`." Tôi tự chạy `cargo test --workspace` trên cả bốn worktree (A/C/D/integration) và xác nhận cả bốn đều sạch — không còn nhánh nào đỏ.
2. **C tự tìm và sửa nguyên nhân gốc của cả hai vấn đề REG-910 cũ** (`g5-lab`/BACK-05, LOAD-01 CI) bằng ADR 0017 + `3fa2961`: thêm một ô cache thống kê riêng cho SELECT tĩnh không đọc bảng (`Source::NoTable`), vốn trước đây bị `prepare_typed` lại mỗi lần gọi. Đã xem chi tiết thiết kế ở review `g910/c-postgres` (điều kiện `eligible()` đúng đắn, không tranh chấp cache với SELECT có bảng, không cắt SQL ngầm, loại bỏ khi lỗi) và xác nhận bằng test qua PostgreSQL thật (`pg_prepared_statements`).
3. **D tự sửa đúng nguyên nhân gốc của BACK-05 ở lớp bộ kiểm** (`6b88c6f`): bài thử cũ coi mọi lỗi mạng là tương đương "cổng đã đóng", trong khi thực tế là do driver SqlClient chờ ~8 giây thử kết nối lại trước khi hết hạn — không phải do gateway chậm. D siết chặt assertion để bắt buộc đúng `ECONNREFUSED`.

**Kết quả đo được (tôi tự xác nhận bằng `verify.py` trên ứng viên `e5f193e`):** p95 chuẩn bị câu nhỏ giảm từ 9,519ms xuống 0,001ms; BACK-05 dọn xong trong 1.158ms (hạn 10.000ms); cả hai cấu hình LOAD-01 đạt 9/9. **REG-910 tiến từ 51/53 lên 52/53** — chỉ còn `quick` (đối chứng G7) mở, dừng ở bước 24 (khác bước 19-20 của lần trước), lỗi 50002 lúc làm nóng, chưa xác định nguyên nhân.

```
python3 -B docs/g9.10/verify.py --evidence-only   → exit 0
python3 -B docs/g9.10/verify.py                    → exit 1, in "REG-910 remains open for quick"
```

Output khớp chính xác: `Rust default, all features and Python [443, 451, 100] REG-910 52 of 53`, `BACK-05 refused by 1.9 ms, read at 742.6 ms, clean at 1158.0 ms`.

`docs/status.md@1cb7191` cũng trích dẫn chính xác cả năm review tôi đã viết và cập nhật (A `454b2d7`, B `d23db81`, C `9488d2b`, D `4a7a557`, integration `1b10ea6` — đúng các SHA tôi đã push trước khi cập nhật lần này), xác nhận cargo test của A/B/C/D lần lượt 434/433/438/432 — khớp chính xác số tôi tự đo được ở từng worktree.

## Độc lập xác minh không cần `dotnet` (nhắc lại, không đổi)

`docs/g9.10/inputs.sha256` khớp hash thực tế. Harness Rust tự viết liên kết trực tiếp `posql-catalog`/`posql-compiler`, nạp `docs/g9.10/commands.jsonl` vào catalog v10 thật: **32/32 compiled with v10**.

## Xác nhận các lỗi xác minh thật được tìm và sửa trước khi ghép (tổng hợp)

1. **`916755d`** (C, G9.10) — đường lọc-theo-mảng thiếu xác minh cấu trúc trước BEGIN, đã sửa bằng `Sources::Snapshot`/`Locked`.
2. **`f8266d5`** (B, G9.10) — tự sửa test lỗi thời do chính thay đổi của B, nay đã hợp nhất vào cả A/C/D.
3. **`3fa2961`** (C, G9.10) — fix hiệu năng cache NoTable, căn nguyên của hai bước REG-910 cũ.
4. **`6b88c6f`** (D, G9.10) — siết chặt bộ kiểm BACK-05 để bắt đúng nguyên nhân thay vì chấp nhận mọi lỗi mạng là tương đương.

## Rủi ro và giới hạn còn lại

1. **`quick` (đối chứng G7) vẫn là bước REG-910 duy nhất còn mở** — ghi nhận minh bạch, D tiếp tục giữ bằng chứng, không suy diễn nguyên nhân khi chạy lại riêng không tái hiện được lỗi.
2. Không tìm thấy lỗi đúng/sai mới ở tầng tích hợp ngoài những gì đã nêu riêng ở bốn review A/B/C/D.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g910update/wt-integration`, `CARGO_TARGET_DIR` cô lập hoàn toàn.

```
cargo test --locked --workspace        → 443 passed; 0 failed
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

443 khớp chính xác "443 test Rust mặc định" mà `docs/g9.10/results.md` tự báo cáo cho ứng viên `e5f193e`.

## Kết luận

G9.10 ghép thành công bốn luồng, mở đúng 21 nghiệp vụ mới mỗi client mà không phá vỡ hành vi v1–9. Bốn lỗi/vấn đề thật sự được tìm và sửa trước khi chốt mốc — hai lỗi xác minh (C, B) và hai vấn đề hiệu năng/chất-lượng-bộ-kiểm (C, D) — mỗi việc có commit và bằng chứng riêng. Vấn đề quy trình tôi nêu ở lượt review trước (ba nhánh nguồn có `cargo test` đỏ) đã được xử lý triệt để: cả năm nhánh nay đều tự đứng vững độc lập. REG-910 từ 51/53 lên 52/53, chỉ còn `quick` mở, ghi nhận minh bạch.
