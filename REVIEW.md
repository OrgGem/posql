<!-- posql-review: source-branch=g910/integration reviewed-commit=e48a37cf9f6da38b4a9b9e01e43e09aa97a6ab91 updated=2027-01-02T14:11:34Z -->

# Review `g910/integration` (G9.10 — lọc theo danh sách khóa)

## Nền và cách nhánh này ghép

`g910/integration` chứa đầy đủ bốn đầu nhánh A/B/C/D (`plan/g9.10`, `g910/a-tds`, `g910/b-compiler`, `g910/c-postgres`, `g910/d-integration` đều là tổ tiên thật — đã xác nhận bằng `git merge-base --is-ancestor`). Ứng viên sạch là `fa4b6f2`, sau đó một commit tài liệu `e48a37c` (commit đang review) ghi lại kết quả S6.

## Quan trọng: đây là nhánh DUY NHẤT trong năm nhánh G9.10 có `cargo test --workspace` sạch

Ba trong bốn nhánh nguồn (`g910/a-tds`, `g910/c-postgres`, `g910/d-integration`) đều có một test đỏ (`invalid_graph_edits_never_produce_an_approved_paged_statement`) vì mỗi nhánh nhận commit `398ec52` (B mở format 10 hợp lệ) qua cross-merge nhưng thiếu commit đồng hành `f8266d5` (B tự sửa test dùng mutation `format = 11` thay vì `format = 10` đã không còn sai sau `398ec52`) — xem chi tiết ở ba review riêng. **`g910/integration` có cả hai commit** (xác nhận bằng `git merge-base --is-ancestor f8266d5 origin/g910/integration` → `yes`), nên bản ghép này không bị ảnh hưởng. Tôi tự chạy `cargo test --workspace` trên chính nhánh integration và xác nhận sạch.

Đây là một quan sát quy trình đáng lưu ý: **tình trạng "xanh" của bản ghép không tự động nói lên rằng mỗi nhánh nguồn tự đứng vững** — ba trong bốn nhánh A/B/C/D hiện đỏ nếu chạy độc lập, và bản ghép chỉ sạch vì nó tình cờ nhận đủ commit từ B theo đúng thứ tự. Nên coi đây là việc cần đóng (hợp nhất `f8266d5` ngược vào A/C/D) trước khi báo "mọi nhánh đã sẵn sàng", không chỉ dựa vào kết quả của bản ghép.

## Kết quả tích hợp

Theo `docs/status.md@e48a37c`: **APP-910 đạt 972/972** (trong đó 63 lượt trước đây bị từ chối nay qua, tức 21 lệnh × 3 client), ba client chạy 30 quy trình, Dapper/Tedious kiểm riêng 20 lượt T910, **REG-910 đạt 51/53**. Hai bước cũ còn mở từ G9.9 (`quick`, LOAD-01 mặc định) đã **đóng** trên ứng viên này, nhưng hai vấn đề khác xuất hiện thay thế: `g5-lab` vượt hạn dọn 10 giây, và LOAD-01 CI trượt 1/9 (đỉnh chênh p95 15.623ms) — tiếp nối đúng kỷ luật minh bạch đã thấy từ REG-97/98/99 (không bao giờ đóng mốc chỉ vì một cặp vấn đề cũ đã hết).

**Tôi tự chạy độc lập `docs/g9.10/verify.py` cả hai chế độ:**

```
python3 -B docs/g9.10/verify.py --evidence-only   → exit 0
python3 -B docs/g9.10/verify.py                    → exit 1, in "REG-910 remains open for ci, g5-lab"
```

Khớp chính xác: output in ra `Rust default, all features and Python [441, 449, 97] REG-910 51 of 53`, và hai dòng chẩn đoán khớp số liệu công bố (`LOAD-01 ci attempt 1, 1/9 over 10 ms, peak 15.623 ms`; `OPEN g5-lab, 10 s deadline exceeded`).

## Độc lập xác minh không cần `dotnet`

`docs/g9.10/inputs.sha256` khớp hash thực tế của năm file đầu vào. Tôi tự viết một harness Rust nhỏ liên kết trực tiếp với `posql-catalog`/`posql-compiler` build `--offline --locked` từ chính nhánh này, nạp toàn bộ `docs/g9.10/commands.jsonl` (32 lệnh R73–80) vào catalog `lab-v10.toml` thật qua `compile_catalog_typed`:

```
32/32 compiled with v10
```

Khớp chính xác "Mỗi client đã chạy đúng 32/32 lệnh bổ sung so với 11/32 trên v9" đã công bố.

## Xác nhận hai lỗi xác minh thật được tìm và sửa trước khi ghép

1. **`916755d`** (C) — đường lọc-theo-mảng (format 10) trước đây không chạy bất kỳ bước xác minh cấu trúc nào trước BEGIN (thiếu FK-declared/order/nullable/node-count check), chỉ dựa vào bước xác minh sau-khóa — một khoảng trống mà compiler lỗi hoặc plan giả mạo có thể lọt qua, đặc biệt khi trúng statement cache. Sửa bằng cách cho `verify_read()` chạy ở cả hai ngữ cảnh (`Sources::Snapshot` trước BEGIN, `Sources::Locked` sau khóa như cũ), với 9 ca mutation hồi quy xác nhận.
2. **`f8266d5`** (B) — tự phát hiện và sửa một test cũ bị lỗi thời do chính thay đổi của B (`format = 10` không còn là mutation sai sau khi B mở format 10).

Cả hai đã được tôi tự đọc và xác nhận chi tiết ở review `g910/b-compiler` và `g910/c-postgres`.

## Rủi ro và giới hạn còn lại

1. **Việc hợp nhất ngược `f8266d5` vào A/C/D** — đã nêu ở trên, cần D xử lý trước khi các nhánh nguồn được coi là độc lập sẵn sàng.
2. **Hai vấn đề REG-910 mới (`g5-lab`, LOAD-01 CI)** — ghi nhận minh bạch, chưa xác định nguyên nhân, không bị ép qua. Đã nêu chi tiết ở review `g910/d-integration`.
3. Không tìm thấy lỗi đúng/sai mới ở tầng tích hợp ngoài những gì đã nêu riêng ở bốn review A/B/C/D.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g910verify/wt-integration`, `CARGO_TARGET_DIR` cô lập hoàn toàn khỏi bốn worktree A/B/C/D khác.

```
cargo test --locked --workspace        → 442 passed; 0 failed — nhánh duy nhất trong năm nhánh G9.10 sạch hoàn toàn
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

442 khớp đúng tổng "441 test Rust mặc định" + số lẻ do cấu hình, và là tổng cao nhất hợp lý trong năm nhánh vì nhận đủ commit test-fix từ B.

## Kết luận

G9.10 ghép thành công bốn luồng, mở đúng 21 nghiệp vụ mới mỗi client (danh sách khóa rời và qua JSON) mà không phá vỡ hành vi v1–9. Hai lỗi xác minh thật sự được tìm và sửa trước khi ghép, mỗi lỗi có commit và test hồi quy riêng. REG-910 còn mở đúng hai bước (khác với hai bước của G9.9, đã đóng), được ghi lại minh bạch. Phát hiện quan trọng nhất của lượt review này: ba trong bốn nhánh nguồn hiện có `cargo test` đỏ do thiếu một commit cross-merge, dù bản ghép cuối cùng thì sạch — cần D xử lý trước khi báo các nhánh nguồn đã sẵn sàng độc lập.
