<!-- posql-review: source-branch=g910/c-postgres reviewed-commit=916755dbac4141c5f9d52f894aa331cd576ea10d updated=2027-01-02T14:11:34Z -->

# Review `g910/c-postgres` (G9.10 — lọc theo danh sách khóa)

## Nền và cách nhánh này ghép

Tách từ `plan/g9.10@dd4dd74`, cross-merge với A/B/D. Commit riêng của C:

- `fd384f1` — adapter mảng `Vec<Option<i32>>` dưới dạng `int4[]` (OID 1007), kiểm chứng trước BEGIN phân biệt slot hằng/biến/mảng.
- `0254558` test(postgres): kiểm cây, cache và vòng đời giao dịch TLS thật cho collection.
- `5d1fcbc` test(postgres): từ chối tái dùng cache giữa vai trò collection và scalar.
- `916755d` **fix(postgres): verify G9.10 collection sources and primary keys before BEGIN** — commit đang review, sửa một lỗ hổng xác minh thật.

## Lỗi xác minh thật đã tìm và sửa (`916755d`)

Đây là phát hiện quan trọng nhất của nhánh C kỳ này, cùng hạng mục nghiêm trọng với các lỗi `expression_read`/thứ tự-JOIN-ẩn đã sửa ở G9.9.

**Trước khi sửa:** `Check::sources` trong `catalog/read.rs` chỉ có một dạng — `&[&Verified<'_>]` — tức danh sách bảng đã được khóa và xác minh vật lý (OID/attnum thật), **chỉ tồn tại sau khi đã `BEGIN` và lock bảng**. Nhưng đường `collection.rs` (format 10 — phép lọc qua mảng JSON) cần xác minh lại cấu trúc cây (`ReadProof`), kiểu, FK, PK, nullable, thứ tự **trước khi BEGIN**, để quyết định vai trò slot (hằng/biến/mảng) khi chuẩn bị bind — nhưng trước bản vá này, bước chuẩn bị đó **không gọi `verify_read` nào cả** (xác nhận bằng diff: lời gọi `verify_read(proof, spec, rel, Sources::Snapshot(catalog), columns)?` ở `collection.rs` là hoàn toàn mới). Nghĩa là một `CatalogPlan`/`ReadProof` bị lỗi hoặc giả mạo cho truy vấn dùng danh sách khóa có thể không được kiểm cấu trúc (FK có khai báo thật không, thứ tự "lần-gặp-đầu" đúng không, node count trong giới hạn không, nullable đúng quy tắc LEFT JOIN không...) cho tới tận bước xác minh sau-khóa — và comment mới thêm còn chỉ rõ nguy cơ "kể cả khi trúng cache" (statement cache có thể khiến bước xác minh sau-khóa bị bỏ qua ở một số đường).

**Cách sửa:** thêm enum `Sources<'a> { Snapshot(&'a CatalogSnapshot), Locked(&'a [&'a Verified<'a>]) }`, cho phép cùng một hàm `verify_read()` chạy ở **cả hai ngữ cảnh** — `Snapshot` (trước BEGIN, dùng catalog snapshot trực tiếp, trả origin rỗng `(None,None)` vì chưa có OID/attnum thật) và `Locked` (sau khóa, như cũ). `collection.rs` giờ gọi `verify_read` với `Sources::Snapshot` ngay khi chuẩn bị bind mảng — tức **toàn bộ logic xác minh cấu trúc (FK declared, order, nullable, node-count cap) giờ chạy sớm hơn và chạy độc lập với việc có trúng statement cache hay không**.

**Bằng chứng kiểm:** test đổi tên từ `reverse_join_requires_nullable_child_and_all_key_and_filter_columns` thành `reverse_join_checks_snapshot_origins_nullability_and_key_order_before_begin`, mở rộng từ 1 mutation lên **9 mutation riêng biệt** (đổi nullable cột, đổi tên cột trùng, đổi kiểu cột, node-count vượt 128, đổi node nullable không khớp cột, đổi table ID, gắn một FK không được khai báo, đổi thứ tự ORDER BY field, đảo nullable của một field node) — mỗi mutation đều phải bị `valid_plan()` từ chối. Tôi đã đọc toàn bộ diff test và xác nhận các mutation bao phủ đúng từng trường cấu trúc mà `verify_read` kiểm.

## Rủi ro và giới hạn còn lại

1. **Nhánh `g910/c-postgres` có `cargo test --workspace` đỏ giống `g910/a-tds`** — cùng nguyên nhân: thiếu commit `f8266d5` của B (sửa một test catalog-format đã lỗi thời sau khi format 10 được mở). Xác nhận bằng `git merge-base --is-ancestor f8266d5 origin/g910/c-postgres` → `no`. Không liên quan tới phần code của C, nhưng cần D hợp nhất trước khi ghép.
2. Không tìm thấy lỗi đúng/sai nào khác trong phần code thuộc luồng C kỳ này — lỗi đã tìm (`916755d`) đã được sửa và có test hồi quy đầy đủ.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g910verify/wt-c-postgres`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 185 passed, 1 FAILED (posql-compiler, do thiếu f8266d5 — không phải lỗi của C), các crate khác pass
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

Độc lập biên dịch một harness liên kết trực tiếp `posql-catalog`/`posql-compiler` build từ chính nhánh này, nạp `docs/g9.10/commands.jsonl`: **32/32 lệnh biên dịch thành công với catalog v10**.

## Kết luận

C tìm và sửa một lỗ hổng xác minh thật sự: đường lọc-theo-mảng (format 10) thiếu hoàn toàn một bước xác minh cấu trúc trước BEGIN mà đường scalar đã có — nay cả hai dùng chung một hàm kiểm, với 9 ca mutation xác nhận. Đây đúng vai trò "lớp phòng thủ độc lập với compiler" mà C đảm nhiệm xuyên suốt từ G9.6. Vấn đề `cargo test` đỏ là do thiếu một commit cross-merge từ B, không phải lỗi của C, nhưng cần D xử lý trước khi ghép.
