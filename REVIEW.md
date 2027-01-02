<!-- posql-review: source-branch=g910/d-integration reviewed-commit=991e94ecdda134220e3451fd55733698c00f8383 updated=2027-01-02T18:11:40Z -->

# Review `g910/d-integration` (G9.10 — lọc theo danh sách khóa)

## Nền và cách nhánh này ghép

Tách từ `plan/g9.10@dd4dd74`, cross-merge sâu với A/B/C — nhánh D chứa gần như toàn bộ lịch sử commit của cả bốn luồng, đúng mẫu hình đã thấy từ G9.7 trở đi. Commit thuộc về D riêng (theo đường dẫn `tests/clients/orm/` và `docs/g9.10/regression.py`):

- `9c4df27` test(integration): kiểm đọc tám bảng đã đổi tên, từ chối đúng kiểu, phục hồi và tính độ phủ.
- `b0ff528` test(orm): phát lại khóa liên kết sau khi đổi dữ liệu, kiểm biên 30/40-bind thật của EF.
- `aca7e33` test(regression): tách các công việc nhạy cảm về thời gian, giữ mẫu lỗi không thử lại (`docs/g9.10/regression.py` — hạ tầng cho hai bước REG-99 cũ).
- `fca88da` docs(orm): commit đang review.

## Luồng dữ liệu luồng D

D tiếp tục vai trò nơi ba client ORM thật (EF Core/Dapper/Tedious) chạy cùng 80 nghiệp vụ R73–80 và đối chiếu PostgreSQL độc lập. Điểm đáng chú ý nhất ở G9.10: **D khởi động song song việc chẩn đoán hai bước hồi quy còn mở từ G9.9 (`quick`, LOAD-01 mặc định) ngay từ S0**, như kế hoạch yêu cầu, thông qua `aca7e33` (tách lịch chạy các bước nhạy thời gian ra khỏi luồng chính, giữ mẫu lỗi thay vì thử lại để không che giấu flakiness thật). Theo `docs/status.md@e48a37c` mà tôi đã đọc ở review `plan/g9.10`, cả hai bước cũ **đã qua** trên ứng viên `fa4b6f2` (`quick` 32/32, LOAD-01 mặc định 9/9) — nhưng **hai vấn đề mới xuất hiện thay thế**: `g5-lab` vượt hạn dọn 10 giây, và LOAD-01 cấu hình CI lần này trượt 1/9 (đỉnh chênh p95 15.623ms, ngược lại với G9.9 nơi CI luôn đạt 0/9). D tiếp tục đúng kỷ luật minh bạch: REG-910 vẫn được báo cáo 51/53, không bị che giấu chỉ vì hai vấn đề cũ đã đóng.

## Cập nhật 02-01-2027 · `991e94e`

Hai việc kể từ lượt review trước:

1. **Đã hợp nhất `f8266d5`** (qua `60a19db` — Merge commit 'f8266d5' into g910/d-integration). Tôi xác nhận lại bằng `cargo test --workspace`: `cargo test` nay sạch trên nhánh này.
2. **`6b88c6f` + `991e94e` — tự sửa đúng nguyên nhân gốc của BACK-05 thay vì chỉ ghi nhận.** Theo `docs/g9.10/regression.md` (mục "Lượt khắc phục sau review"), D tự đo tách từng bước của BACK-05 và phát hiện: bài thử cũ coi mọi lỗi mạng (timeout, reset, kết nối-rồi-từ-chối) là tương đương "đã đóng cổng", trong khi thực tế phải mất ~8.010ms trong tổng 9.117ms chờ driver SqlClient thử kết nối lại trước khi hết hạn — không phải do gateway chậm dọn. `6b88c6f` sửa `tests/g5_lab.py` để **bắt buộc đúng `ECONNREFUSED` ngay sau SIGTERM**, từ chối mọi lỗi mạng khác (timeout, reset) làm pass giả. Đây là một cải thiện chất lượng bộ kiểm thật sự: siết chặt assertion để phân biệt "cổng đã đóng đúng cách" khỏi "có lỗi mạng bất kỳ", tránh việc một triệu chứng khác (driver chờ quá lâu) bị nhầm là cùng nguyên nhân với vấn đề gateway.
3. **`991e94e`** tách biệt chẩn đoán cache (`docs/g9.10/cache.py`, đo số lần chuẩn bị/tái dùng statement ngoài phạm vi chấm điểm) khỏi 53 bước chính thức — đúng kỷ luật "không để phép đo chẩn đoán ảnh hưởng tới kết quả tính điểm" đã nhất quán từ các mốc trước.

**Kết quả sau cả hai phần fix (B's cache, D's test tightening):** REG-910 từ 51/53 lên 52/53 trên ứng viên `e5f193e`. BACK-05 và cả hai cấu hình LOAD-01 đều đạt. Chỉ còn `quick` (đối chứng G7) mở — dừng ở bước 24 (trước là 19-20) vì lỗi 50002 lúc làm nóng; D tiếp tục giữ lịch lỗi và không suy diễn nguyên nhân khi chạy lại riêng cặp 23-24 không tái hiện được.

## Rủi ro và giới hạn còn lại

1. **`quick` (đối chứng G7) vẫn mở**, dừng ở một bước khác với lần trước (24 thay vì 19-20) — cùng hạng mục bất ổn định đã thấy xuyên suốt G9.7 trở đi khi so với binary G7 cũ. D tiếp tục giữ bằng chứng, không đóng mốc sớm. Không phải lỗi của D.
2. Không tìm thấy lỗi đúng/sai mới trong phần tooling tích hợp của D kỳ này.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g910update/wt-d-integration`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 432 passed; 0 failed (sạch sau khi nhận f8266d5)
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

Độc lập biên dịch một harness liên kết trực tiếp `posql-catalog`/`posql-compiler` build từ chính nhánh này, nạp `docs/g9.10/commands.jsonl`: **32/32 lệnh biên dịch thành công với catalog v10**. Độc lập chạy `docs/g9.10/verify.py` trên ứng viên `e5f193e`: khớp chính xác `REG-910 52 of 53`, mở đúng `quick`.

## Kết luận

D tiếp tục đúng vai trò trung tâm: tổng hợp bốn luồng, hợp nhất commit còn thiếu từ B, và — quan trọng hơn — tự sửa đúng nguyên nhân gốc của BACK-05 (một bộ kiểm lỏng lẻo coi mọi lỗi mạng là tương đương) thay vì chỉ ghi nhận vấn đề. Cả hai phần fix (hiệu năng từ C, độ chính xác bộ kiểm từ D) cùng đóng góp vào việc REG-910 tiến từ 51/53 lên 52/53. Nhánh nay tự đứng vững độc lập. Chỉ còn `quick` mở, không phải việc của D.
