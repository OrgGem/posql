<!-- posql-review: source-branch=g910/d-integration reviewed-commit=fca88da51bf059674d01a0af3c7597c96aa94445 updated=2027-01-02T14:11:34Z -->

# Review `g910/d-integration` (G9.10 — lọc theo danh sách khóa)

## Nền và cách nhánh này ghép

Tách từ `plan/g9.10@dd4dd74`, cross-merge sâu với A/B/C — nhánh D chứa gần như toàn bộ lịch sử commit của cả bốn luồng, đúng mẫu hình đã thấy từ G9.7 trở đi. Commit thuộc về D riêng (theo đường dẫn `tests/clients/orm/` và `docs/g9.10/regression.py`):

- `9c4df27` test(integration): kiểm đọc tám bảng đã đổi tên, từ chối đúng kiểu, phục hồi và tính độ phủ.
- `b0ff528` test(orm): phát lại khóa liên kết sau khi đổi dữ liệu, kiểm biên 30/40-bind thật của EF.
- `aca7e33` test(regression): tách các công việc nhạy cảm về thời gian, giữ mẫu lỗi không thử lại (`docs/g9.10/regression.py` — hạ tầng cho hai bước REG-99 cũ).
- `fca88da` docs(orm): commit đang review.

## Luồng dữ liệu luồng D

D tiếp tục vai trò nơi ba client ORM thật (EF Core/Dapper/Tedious) chạy cùng 80 nghiệp vụ R73–80 và đối chiếu PostgreSQL độc lập. Điểm đáng chú ý nhất ở G9.10: **D khởi động song song việc chẩn đoán hai bước hồi quy còn mở từ G9.9 (`quick`, LOAD-01 mặc định) ngay từ S0**, như kế hoạch yêu cầu, thông qua `aca7e33` (tách lịch chạy các bước nhạy thời gian ra khỏi luồng chính, giữ mẫu lỗi thay vì thử lại để không che giấu flakiness thật). Theo `docs/status.md@e48a37c` mà tôi đã đọc ở review `plan/g9.10`, cả hai bước cũ **đã qua** trên ứng viên `fa4b6f2` (`quick` 32/32, LOAD-01 mặc định 9/9) — nhưng **hai vấn đề mới xuất hiện thay thế**: `g5-lab` vượt hạn dọn 10 giây, và LOAD-01 cấu hình CI lần này trượt 1/9 (đỉnh chênh p95 15.623ms, ngược lại với G9.9 nơi CI luôn đạt 0/9). D tiếp tục đúng kỷ luật minh bạch: REG-910 vẫn được báo cáo 51/53, không bị che giấu chỉ vì hai vấn đề cũ đã đóng.

## Phát hiện: `cargo test --workspace` thất bại trên nhánh này (giống A, C)

```
test catalog::paging_tests::mapping::invalid_graph_edits_never_produce_an_approved_paged_statement ... FAILED
```

Cùng nguyên nhân đã nêu ở review `g910/a-tds` và `g910/c-postgres`: nhánh D nhận commit `398ec52` (B mở format 10 hợp lệ) qua cross-merge nhưng chưa nhận `f8266d5` (B tự sửa test dùng `format = 11` thay vì `format = 10` đã không còn sai). Xác nhận bằng `git merge-base --is-ancestor f8266d5 origin/g910/d-integration` → `no`. D là nơi tổng hợp bốn luồng ở bước ghép, nên đây là điểm D cần tự xử lý (hợp nhất `f8266d5`) trước khi chốt SHA ứng viên S6 — may mắn là ứng viên tích hợp `fa4b6f2` (đã ghép) có đủ cả hai commit nên không bị ảnh hưởng, nhưng bản thân nhánh `g910/d-integration` độc lập thì có.

## Rủi ro và giới hạn còn lại

1. **Vấn đề `cargo test` đỏ nêu trên** — D cần hợp nhất `f8266d5` vào cả ba nhánh A/C/D trước khi coi chúng tự đứng vững độc lập với `integration`.
2. **Hai vấn đề REG-910 mới (`g5-lab` timeout dọn, LOAD-01 CI 1/9)** — đã ghi nhận minh bạch theo đúng kỷ luật đã thấy xuyên suốt từ REG-97. Không phải lỗi của D, chỉ là tín hiệu hiệu năng/hạ tầng cần A/C/D tiếp tục điều tra như `docs/status.md` tự ghi ("A/C/D điều tra đỉnh p95, B giữ cặp SQL đối chứng").
3. Không tìm thấy lỗi đúng/sai mới trong phần tooling tích hợp của D kỳ này.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g910verify/wt-d-integration`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 185 passed, 1 FAILED (posql-compiler, thiếu f8266d5), các crate khác pass
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

Độc lập biên dịch một harness liên kết trực tiếp `posql-catalog`/`posql-compiler` build từ chính nhánh này, nạp `docs/g9.10/commands.jsonl`: **32/32 lệnh biên dịch thành công với catalog v10**. Không chạy được `g910.py`/`pg910.py`/`life910.py` thật (cần `dotnet`, Docker/PostgreSQL và driver Dapper/Tedious thật — không có trong môi trường review).

## Kết luận

D tiếp tục đúng vai trò trung tâm: tổng hợp bốn luồng, chủ động khởi động chẩn đoán hai vấn đề hồi quy cũ ngay từ S0, và báo cáo minh bạch khi chúng được thay thế bởi hai vấn đề mới thay vì đóng mốc sớm. Cần xử lý một việc trước khi ghép: hợp nhất `f8266d5` vào A/C/D để mỗi nhánh tự đứng vững độc lập, không chỉ bản ghép cuối cùng.
