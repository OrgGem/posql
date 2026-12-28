<!-- posql-review: source-branch=g97/integration reviewed-commit=72b5b5832fe7b7ee5be17846c7b627b80b24faa4 updated=2026-12-28T19:22:08Z -->
# Review: `g97/integration`

**Commit đã review:** `72b5b58` · **So với:** `plan/g9.7` (`5c7e8be`, nền kế hoạch đã chốt) và bốn nhánh `g97/a-tds` (`9a42049`), `g97/b-compiler` (`c1d54fa`), `g97/c-postgres` (`8d24525`), `g97/d-integration` (`3c62e6d`) đã review riêng.

## Phần thực sự thuộc về bản ghép: chỉ một commit

`git log g97/integration ^g97/a-tds ^g97/b-compiler ^g97/c-postgres ^g97/d-integration` chỉ còn đúng một commit nội dung: `72b5b58` ("publish verified ORM results, four handoffs and unsealed 51/53 regression record") — toàn bộ còn lại là merge thuần túy. Khác G9.6 (hai lần bàn giao cách nhau), lần này toàn bộ chu trình review-phản hồi-bàn giao diễn ra **trong cùng một lượt**: tôi phát hiện 5 nhánh mới, viết 5 review, và khi đọc bản ghép thì cả 5 review đã được xử lý và dẫn chiếu ngược trong tài liệu bàn giao — nghĩa là nhóm đã đọc review ngay khi tôi vừa push, không đợi lượt quét kế tiếp.

## Bản ghép đạt chức năng đầy đủ, minh bạch về phần chưa đạt

`docs/g9.7/results.md` công bố: ba client (EF Core/Dapper/Tedious) đạt **162/162 tổ hợp, 660/660 lần đọc, 16/16 CTE riêng, 12/12 quy trình** trên 54 nghiệp vụ (bao gồm R43–R54 mới). Không có ca bị chặn hay bỏ qua trong mẫu chức năng. Đồng thời **REG-97 còn mở**: 2/53 bước hồi quy vượt ngưỡng độ trễ LOAD-01 (chênh lệch p95 tối đa 10ms/lượt, quan sát được ở cả cấu hình chạy riêng lẫn chung tải), và tài liệu nói thẳng "Không có đủ bằng chứng quy nguyên nhân cho môi trường hoặc thay đổi mã... Dừng tại đây để bảo toàn kết quả... Chưa niêm phong 53 bước, chưa đạt tiêu chí chung của mốc." — không gộp mờ hai trạng thái "chức năng đạt" và "hồi quy chưa đạt" thành một kết luận chung, và không thử chạy lại tới khi lọt ngưỡng.

## Một lỗi thật được rà soát chéo phát hiện và sửa cả hai phía trước khi niêm phong

Đáng chú ý nhất trong đợt này: khi B tự thêm test cho COMPOSE-97 (`ad77990`, đổi mapping logic/vật lý), phát hiện **nullability của một `ReadOp::Slot` (tham số RPC đặt tên) được tính từ giá trị bind hiện tại thay vì từ khai báo cấu trúc** — nghĩa là cùng một câu CASE có thể được coi là "không NULL" ở lần bind đầu rồi cache lại, trong khi về bản chất tham số đó vẫn có thể nhận NULL ở lần gọi sau trên cùng statement đã prepare. Cả hai phía đều sửa độc lập, cùng nguyên tắc ("Nullability belongs to the declaration"):

- B (`ffeaa4d`, `crates/posql-compiler/src/catalog/resolve/relational/read/expressions.rs`): `Expr::Identifier` dạng `@name` luôn tạo `(ReadOp::Slot(slot), kind, true)` — nullable cố định `true`, không đọc giá trị bind hiện tại.
- C (`58e49ca`, `crates/posql-postgres/src/catalog/read.rs`): tách `Op::Slot` (luôn `nullable=true`) khỏi `Op::Literal` (hằng, luôn `Int(Some(_))`, không nullable), và test `case_cache_hit_survives_null_rebind_but_not_a_literal_for_a_named_slot` xác nhận hai plan có cùng văn bản SQL cuối cùng (một từ slot, một từ literal) **không được** khớp khóa cache — đúng nguyên tắc cache theo cấu trúc, không theo chuỗi SQL bề mặt.

Đây là một lỗi correctness thật (không phải giả định/rủi ro lý thuyết), bị bắt bởi chính kỷ luật "C không tin cờ của B" + "B/C đều tự viết test đối kháng cho tổ hợp rủi ro cao" mà dự án đã xây dựng từ G9.3, và đã được xử lý cả hai phía trước khi đóng mốc.

## Tự kiểm lại, không chỉ đọc báo cáo

Chạy đúng lệnh `docs/g9.7/dispatch.sh` (xem chi tiết ở review `g97/b-compiler`) — khớp `PASS three distinct EXISTS routes, two invalid forms, 20 independent IN slots`. Chạy `docs/g9.7/verify.py` (cả `--evidence-only` và không) trên worktree sạch tại `72b5b58`:

```
FAIL LOAD-01 default, attempts (over 10 ms, peak delta): [(3, 43.5), (1, 16.94), (2, 33.276), (2, 28.069), (1, 11.35), (1, 19.702)]
FAIL LOAD-01 ci, attempts (over 10 ms, peak delta): [(2, 14.641)]
PASS Rust 353 default / 356 all features, 14 separately exercised, Python 77
REG-97 51/53 steps, unsealed. PASS v1–v6 applications
PASS S0–S6, 162 combinations, 660 reads + 16 CTE, 12 flows, 8 count replays, 16 alternate checks
PASS RPC + SQLBatch v6/v7, metadata, prefix, lifecycle, PG drift, cache, v6 rollback
```

Khớp **chính xác** từng con số `results.md` công bố. Quan trọng hơn: `python3 -B docs/g9.7/verify.py` (không cờ) thoát với **mã 1** (xác nhận bằng `echo $?`), còn `--evidence-only` thoát **mã 0** — đúng khớp mô tả "Không có tùy chọn này, trình kiểm báo hai lỗi LOAD-01 và trả mã 1" của chính tài liệu. Đây là xác nhận hành vi thực tế của công cụ, không chỉ đọc lời mô tả.

**Một ghi chú về phương pháp của chính tôi**: lần đầu tôi chạy `cargo test --workspace` cho năm nhánh này bằng một `CARGO_TARGET_DIR` dùng chung giữa các worktree (để tiết kiệm thời gian build) — phát hiện một lần test FAILED giả trên `g97/d-integration`, hóa ra do cache build bị lẫn giữa các worktree có nội dung gần giống nhau (ví dụ B và C từng báo cùng "138 passed" cho `posql-compiler` trong lần chạy dùng chung target, nhưng con số đúng khi dựng riêng lại khác nhau: 142 so với 142 — tức cả hai đã bị lẫn, không phải chỉ d-integration). Đã dựng lại toàn bộ năm con số bằng target riêng cho từng worktree; số liệu trong các review từng nhánh đã được cập nhật theo kết quả dựng riêng, không phải lần chạy dùng chung đầu tiên.

## Cuối cùng: `cargo test --locked --workspace --all-features` trên `72b5b58`, target riêng

356 passed, 14 ignored (default: 353 passed) — khớp chính xác `results.md`. `cargo clippy --workspace --all-targets --all-features -- -D warnings` và `cargo fmt --all --check` đều sạch.

## Kết luận

Không có vấn đề chặn. Milestone đạt đủ phần chức năng (162/162, 660/660, 16/16, 12/12), giữ đúng kỷ luật tách biệt chức năng/hồi quy khi REG-97 chưa đạt, và một lỗi correctness thật (cache/nullability theo giá trị bind) đã được rà soát chéo phát hiện và sửa ở cả hai phía trước khi công bố — đúng minh chứng cho giá trị của kiến trúc "không tin lẫn nhau giữa các luồng" mà dự án theo đuổi từ G9.3.
