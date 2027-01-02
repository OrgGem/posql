<!-- posql-review: source-branch=g910/a-tds reviewed-commit=d5a6176d731130259ee5daeb5fde88ab64057d82 updated=2027-01-02T14:11:34Z -->

# Review `g910/a-tds` (G9.10 — lọc theo danh sách khóa)

## Nền và cách nhánh này ghép

`g910/a-tds` tách từ `plan/g9.10@dd4dd74`. Cross-merge với B/C/D — không ai là tổ tiên thật của ai. Commit riêng của A: `a7069c7`-kiểu (đã đổi tên ở nhánh này thành các commit wire-level), cụ thể `a556f59` (kiểm byte giới hạn dây), `bd0545f` (ATTENTION/snapshot qua Tedious TLS), `6196a5f` (từ chối vai trò RPC bị hỏng, ACK trên dây), `08621b6` (so RPC/slot/metadata giữa hai catalog version), `d5a6176` (docs, commit đang review).

## ⚠️ Phát hiện: `cargo test --workspace` THẤT BẠI trên nhánh này

```
test catalog::paging_tests::mapping::invalid_graph_edits_never_produce_an_approved_paged_statement ... FAILED
thread '...' panicked at crates/posql-compiler/src/catalog/paging_tests/mapping.rs:134:9:
assertion failed: CatalogSnapshot::parse(&broken).is_err()
```

**Nguyên nhân cụ thể:** test này mutate catalog `V6` bằng `V6.replace("format = 6", "format = 10")` để xác nhận `CatalogSnapshot::parse` từ chối một giá trị `format` không được hỗ trợ. Nhánh A đã nhận commit `398ec52` (feat(catalog): gate format 10...) qua cross-merge từ B — commit này làm cho `format = 10` trở thành **hợp lệ**, khiến test cũ (mutate thành "10") không còn là một mutation sai nữa, nên `parse` thành công và assertion `is_err()` thất bại. B đã tự sửa đúng vấn đề này ở chính nhánh B (đổi mutation thành `format = 11`, trong commit `f8266d5`), nhưng **nhánh A chưa nhận commit sửa đó** — tôi xác nhận bằng `git merge-base --is-ancestor f8266d5 origin/g910/a-tds` trả về `no`, trong khi `398ec52` thì có (`yes`).

Đây không phải lỗi logic trong code thuộc luồng A — A không sở hữu file này — nhưng nó có nghĩa là **`cargo test --workspace` trên chính nhánh `g910/a-tds` ở trạng thái hiện tại sẽ đỏ**, vì workspace build/test cả `posql-compiler`. Nhánh `g910/integration` đã có cả hai commit nên không gặp vấn đề này, nhưng nếu ai đó build/test trực tiếp từ `g910/a-tds` (ví dụ CI riêng của A, hoặc review viên khác không biết việc này), sẽ thấy một test đỏ gây hiểu lầm là lỗi thật.

## Luồng dữ liệu luồng A (phần sở hữu của A, không bị ảnh hưởng bởi lỗi trên)

A910 tập trung vào giao thức dây cho định dạng RPC/SQLBatch mang danh sách khóa: `a556f59` kiểm 32/33 tham số, 32 slot cộng một hằng, đảo thứ tự khai báo trên dây — xác nhận các ca từ chối (50001) vẫn giữ nguyên số lần gọi PG và cho phép đọc tiếp cùng phiên, đúng nguyên tắc "lỗi trước executor không phá phiên" đã nhất quán từ các mốc trước. `bd0545f`/LIFE-910 xác nhận đúng 16 ACK trên dây khớp 8 sự kiện sau-flush ở bản lab, và quan trọng: **phân biệt đúng hai luồng epoch khi reload** — "giữ luồng cũ ở epoch 1 trong khi phiên mới thấy epoch 2 của v10" — tức không có race giữa phiên đang đọc dở và phiên mới kết nối trong lúc chuyển catalog.

## Rủi ro và giới hạn còn lại

1. **Vấn đề nêu ở trên (test đỏ do thiếu một commit cross-merge)** — cần D đưa `f8266d5` vào `g910/a-tds` (và tương tự `g910/c-postgres`, `g910/d-integration` — xem review riêng của hai nhánh đó) trước khi coi các nhánh này là tự đứng vững độc lập.
2. **Job CI `rust-all-features` vẫn chưa có bằng chứng chạy thật** — tài liệu A tự ghi "Job GitHub Actions còn cần bằng chứng riêng", tiếp nối đúng điểm tôi đã nêu ở G9.9/G9.10 review kế hoạch.
3. Không tìm thấy lỗi đúng/sai nào khác trong phần code thuộc luồng A kỳ này.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g910verify/wt-a-tds`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 185 passed, 1 FAILED, 1 ignored (posql-compiler); các crate khác pass (tổng riêng của A: 74 server + 59 tds theo tài liệu, khớp)
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch, không cảnh báo (không bắt được lỗi assertion test)
cargo fmt --all --check                 → sạch
```

Độc lập biên dịch một harness liên kết trực tiếp `posql-catalog`/`posql-compiler` build từ chính nhánh này, nạp `docs/g9.10/commands.jsonl` vào catalog `lab-v10.toml` thật: **32/32 lệnh biên dịch thành công với v10**, khớp đúng số liệu công bố.

## Kết luận

Phần code do A sở hữu (giao thức dây, ACK, epoch reload) không có lỗi đúng/sai mới. Tuy nhiên nhánh này hiện có `cargo test --workspace` đỏ vì thiếu một commit test-fix (`f8266d5`) mà nhánh B đã có — cần D hợp nhất thêm commit đó (hoặc cập nhật tương đương) trước khi merge để `g910/a-tds` tự đứng vững một mình.
