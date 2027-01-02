<!-- posql-review: source-branch=g910/c-postgres reviewed-commit=3fa29614aa4534dd7c74d02a51e7475c8e82494b updated=2027-01-02T18:11:40Z -->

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

## Cập nhật 02-01-2027 · `3fa2961`

Hai việc kể từ lượt review trước:

1. **Đã hợp nhất `f8266d5` của B** (qua `335fb7e` — Merge commit 'f8266d5' into g910/c-postgres) — vấn đề `cargo test` đỏ tôi nêu ở lượt trước nay đã hết. Tôi tự chạy lại và xác nhận `invalid_graph_edits_never_produce_an_approved_paged_statement` pass.
2. **`495c68b` + `3fa2961` — một phần fix hiệu năng thật, gắn với hai bước REG-910 đang mở (`g5-lab`/BACK-05, LOAD-01 CI).** ADR 0017 (`docs/decisions/0017-static-select.md`) ghi rõ căn cứ: executor gọi `prepare_typed` lại **mỗi lần** cho các SELECT tĩnh không đọc bảng (`Source::NoTable`) vì cache hiện tại (`prepared.rs`) chỉ giữ SELECT có quan hệ đã kiểm — p95 chuẩn bị câu nhỏ đo được 2,771–3,514ms trên hàng nghìn lần gọi ở cả hai chẩn đoán G9.9/G9.10. `3fa2961` thêm một ô cache thứ ba (`Prepared.table_free: Option<(TableFreeKey, Statement)>`) dành riêng cho loại SELECT này.

   **Đánh giá thiết kế của `TableFreeKey`:** điều kiện `eligible()` yêu cầu đồng thời `source == Source::NoTable`, đúng `mapping_version`, không có `catalog` (không phải truy vấn động), và SQL ≤ 8KiB — khớp `(None,None)` trong `Key::matches` cũ nhưng nay đã tách hẳn thành slot riêng không tranh chấp với ô SELECT có bảng (comment "A lookup never consults the other slot, even on a miss" — tôi xác nhận đúng bằng cách đọc `prepare()`: nhánh `table_free` chỉ được thử khi `relations.is_none()`, không rơi qua ô kia). So khớp **chính xác** cả chuỗi SQL (không cắt/rút gọn khi vượt 8KiB — `TableFreeKey::new` trả `None` thay vì cắt, tránh lỗi âm thầm dùng nhầm statement cũ cho SQL mới dài hơn) lẫn kiểu bind (chỉ INT4, qua `static_binds_match`). Test `table_free_key_checks_static_source_mapping_sql_and_int4_slots` kiểm đủ các điều kiện loại trừ (đổi source, đổi mapping version, có catalog) và `table_free_key_limits_bytes_without_truncation` kiểm đúng biên byte không bị cắt ngầm.

   **Xác minh qua PG thật** (`sales.rs`): test mới `table_free_reuse` dùng `pg_prepared_statements` để xác nhận cùng một statement được tái sử dụng qua nhiều lần bind khác giá trị (kể cả NULL), bị thay thế đúng khi đổi SQL (alias khác), và **quan trọng**: khi một bind gây tràn số (`i32::MAX` overflow) làm statement lỗi, nó bị loại khỏi cache ngay (không giữ một statement đã biết lỗi), lần gọi kế tiếp là cold start — đúng nguyên tắc "lỗi thì không giữ lại, không giả định nó vẫn hợp lệ".

   **Kết quả đo độc lập đã công bố** (qua `docs/status.md@1cb7191`, tôi đã tự xác nhận bằng `verify.py`): p95 chuẩn bị câu nhỏ giảm từ 9,519ms xuống **0,001ms**; BACK-05 giờ dọn xong trong 1.158ms (hạn 10.000ms); cả hai cấu hình LOAD-01 đạt 9/9. REG-910 từ 51/53 lên **52/53** — chỉ còn `quick` (đối chứng G7) mở, và tài liệu tự ghi rõ chưa xác định được nguyên nhân của lần dừng ở bước 24 (không suy diễn, không đóng mốc sớm).

## Rủi ro và giới hạn còn lại

1. Không tìm thấy lỗi đúng/sai nào trong phần code thuộc luồng C kỳ này. Cả lỗi xác minh đã tìm ở lượt trước (`916755d`) và bản vá hiệu năng mới (`3fa2961`) đều có test hồi quy/tích hợp đầy đủ, bao gồm xác minh qua PostgreSQL thật.
2. **`quick` (đối chứng G7) vẫn mở** — không phải lỗi của C, C chỉ giữ nguyên SQL đối chứng như tài liệu ghi ("B giữ cặp SQL đối chứng"). D tiếp tục điều tra.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g910update/wt-c-postgres`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 438 passed; 0 failed (bảy crate, sạch sau khi nhận f8266d5)
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

Độc lập biên dịch một harness liên kết trực tiếp `posql-catalog`/`posql-compiler` build từ chính nhánh này, nạp `docs/g9.10/commands.jsonl`: **32/32 lệnh biên dịch thành công với catalog v10**. Độc lập chạy `docs/g9.10/verify.py` cả hai chế độ trên ứng viên `e5f193e`: khớp chính xác `REG-910 52 of 53`.

## Kết luận

C tìm và sửa một lỗ hổng xác minh thật sự ở lượt trước (`916755d`), và ở lượt này đóng góp phần lớn vào việc đóng hai bước REG-910 còn mở bằng một bản vá hiệu năng có căn cứ đo lường rõ ràng, thiết kế cẩn trọng (không tranh chấp cache, không cắt SQL ngầm, loại bỏ khi lỗi) và xác minh qua PostgreSQL thật. Nhánh nay tự đứng vững độc lập (`cargo test` sạch). Chỉ còn `quick` (đối chứng G7) mở, không phải việc của C.
