<!-- posql-review: source-branch=g910/b-compiler reviewed-commit=1d086043ee7ad8c3c010ae3ba5f35d825dccb29c updated=2027-01-02T14:11:34Z -->

# Review `g910/b-compiler` (G9.10 — lọc theo danh sách khóa)

## Nền và cách nhánh này ghép

Tách từ `plan/g9.10@dd4dd74`, cross-merge với A/C/D. Commit riêng của B:

- `398ec52` feat(catalog): mở format 10, kế thừa hỗ trợ truy vấn format 9.
- `843cfbd` feat(core): mô tả phép lọc danh sách, phân tích mảng int có giới hạn từ giá trị RPC có kiểu (nền chung, D cũng nhận làm core của mình).
- `359b86b` feat(compiler): phân giải phép thành viên int mở rộng có giới hạn cho format 10 (IN/NOT IN rời tới 32 phần tử).
- `2c50f7a` feat(compiler): hạ `OPENJSON` thành phép thành viên có kiểu và `EXISTS` bù NULL.
- `f8266d5` **test(compiler): pin collection scope, null compensation, slot limits and FK keys** — commit quan trọng, xem mục dưới.
- `40064e1` test(compiler): biên dịch 32 lệnh EF đã bắt và 10 câu T-SQL trên cả format 9 và 10.
- `22291c4` test(reg910): tách riêng bước 19-20 của đối chứng `quick` từ G9.9 trước khi dọn phiên (`docs/g9.10/quick.py`, mới).
- `1d08604` docs(compiler): commit đang review.

## Luồng dữ liệu luồng B

`collection.rs::applies()` là cổng dispatch: xét toàn bộ WHERE theo cây (đệ quy qua `AND`/`OR`/`NOT`/ngoặc), chọn đường format-10 khi gặp nguồn `OpenJsonTable` ở bất kỳ vị trí nào hoặc khi danh sách `IN`/`NOT IN` rời vượt miền cũ (trên 20 phần tử cho `IN`, trên 16 cho `NOT IN` hoặc khi có `NULL`/phủ định) — đúng tín hiệu thuần cấu trúc AST đã cam kết trong ADR 0016, không xét tên biến hay giá trị bind. `collection/packed.rs::Bag::parse()` rồi kiểm tra từng trường cấu trúc của `OPENJSON` (đúng một cột `WITH (v int '$')`, không alias cột, không `AS JSON`, đúng một tham số RPC) trước khi chấp nhận — khớp chính xác danh sách loại trừ trong ADR ("Không AS JSON, không biến thể coercion..."). `packed()` tự đếm số `ReadOp::IntList` đã có trong proof và từ chối khi ≥2 — đúng giới hạn "tối đa hai lần gọi OPENJSON".

## `f8266d5` — sửa đúng test đã lỗi thời do chính B gây ra

Khi B thêm `398ec52` (mở format 10 là một giá trị `format` hợp lệ), một test cũ ở `paging_tests/mapping.rs` (`invalid_graph_edits_never_produce_an_approved_paged_statement`) bị lỗi thời: test này mutate catalog thành `format = 10` để xác nhận `CatalogSnapshot::parse` từ chối một định dạng không hỗ trợ — nhưng sau `398ec52`, `format = 10` không còn là một giá trị sai nữa. **B đã tự phát hiện và sửa đúng vấn đề này trong cùng luồng của mình**, đổi mutation thành `format = 11` (một giá trị vẫn chắc chắn không hợp lệ) ở `f8266d5`. Tôi xác nhận bằng cách chạy `cargo test --workspace` trên cả năm nhánh: chỉ `g910/b-compiler` và `g910/integration` (nơi `f8266d5` đã có) pass sạch; `g910/a-tds`, `g910/c-postgres`, `g910/d-integration` đều đỏ đúng một test này vì thiếu commit `f8266d5` — đã ghi chi tiết ở ba review tương ứng.

Đây là một ví dụ tốt về kỷ luật tự-QA: B không chỉ thêm tính năng mới mà còn tự rà lại các test cũ có thể bị ảnh hưởng gián tiếp bởi thay đổi catalog-format validation, và sửa đúng nguyên nhân gốc (chọn một giá trị format khác vẫn-luôn-sai) thay vì xóa hay nới lỏng assertion.

## Rủi ro và giới hạn còn lại

1. **Commit `f8266d5` cần được hợp nhất vào ba nhánh còn lại (A/C/D) trước khi chúng được coi là tự đứng vững** — đã nêu chi tiết ở các review riêng. Đây không phải lỗi của B, nhưng là điều D cần xử lý ở bước ghép.
2. Không tìm thấy lỗi đúng/sai mới nào khác trong phần code thuộc luồng B kỳ này. Cả hai điểm tôi nêu ở review kế hoạch (`16d9a42`) — ý nghĩa cờ nullable của đường mảng và công thức cộng dồn ngân sách slot — đã được làm rõ thành ví dụ cụ thể trong ADR 0016 (`### Cờ nullable của bộ lọc`, `### Ngân sách slot trên cả câu`) trước khi B triển khai, và tôi xác nhận `collection.rs`/`packed.rs` hiện thực đúng khớp các ví dụ đó.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g910verify/wt-b-compiler`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 442 passed; 0 failed (bảy crate, gồm posql-compiler 191 passed)
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

Độc lập biên dịch một harness liên kết trực tiếp `posql-catalog`/`posql-compiler` build từ chính nhánh này, nạp `docs/g9.10/commands.jsonl`: **32/32 lệnh biên dịch thành công với catalog v10**.

## Kết luận

Nhánh B hiện thực đúng phần lõi khó nhất của G9.10: dispatch thuần cấu trúc cho cả hai dạng danh sách (rời và JSON), parse `OPENJSON` nghiêm ngặt đúng mọi ràng buộc cú pháp đã cam kết, và tự phát hiện + sửa một test cũ bị ảnh hưởng gián tiếp bởi thay đổi của chính mình. `cargo test --workspace` sạch trên chính nhánh B. Điểm duy nhất cần theo dõi là D hợp nhất `f8266d5` vào ba nhánh anh em trước khi ghép.
