<!-- posql-review: source-branch=g98/b-compiler reviewed-commit=d16d52f6e884a5782e59f825034ea6222bef3d38 updated=2026-12-31T17:11:32Z -->

# Review `g98/b-compiler` (G9.8 — tải quan hệ và scalar có thứ tự)

## Nền và cách nhánh này ghép

Tách từ `plan/g9.8@a5db713`, cross-merge với A/C/D trong suốt milestone (không ai là tổ tiên thật của ai). Commit thuộc về B theo tiền tố `feat(core)`/`feat(catalog)`/`feat(compiler)`/`test(compiler)`:

- `d3aed8d` feat(core): mô tả khối SELECT format 8 và nguồn gốc theo vị trí (`posql-core/src/blocks.rs`) — nền chung, D cũng nhận commit này làm "giao kiểu khối" của mình.
- `412b079` feat(catalog): mở format 8 với digest riêng, giữ nguyên ngữ pháp `read` cũ.
- `06b67ab` feat(compiler): phân giải nhãn join lặp theo lần xuất hiện, giữ metadata thứ tự.
- `2c7ecf6` feat(compiler): bind trang của cha trước khi mở rộng hàng, kiểm phạm vi FETCH.
- `8ba2160` feat(compiler): cô lập input bên phải đã lọc (LEFT JOIN), bind các khối anh em theo thứ tự nguồn.
- `cfb2230` feat(compiler): gộp COUNT tương quan và scalar TOP(1) có thứ tự trong các khối riêng.
- `6787b9a` test(compiler): ghim phân tuyến v7/v8, mapping thay thế và giới hạn toàn câu.
- `d16d52f` docs(compiler): commit đang review.

## Luồng dữ liệu luồng B

`catalog.rs:97-98` thêm nhánh dispatch đầu tiên của format 8: `resolve::blocks::applies(query)` — kiểm tra sớm và tách biệt với mọi đường cũ (derived-wrapper G9.6, tableless-CASE/EXISTS G9.7, relational cũ). `resolve/blocks.rs::compile()` dựng một `Resolver` duy nhất, giữ **một bảng slot tham số cho toàn câu lệnh** (`Bindings::new(params, true)`), đúng theo bài học rút ra từ lỗi `ReadOp::Slot` của G9.7 (nullability gắn theo giá trị bind thay vì khai báo cấu trúc) — slot được cấp phát một lần, dùng lại theo tên chứ không theo giá trị.

Thứ tự giải quyết một câu Include điển hình (`root()` trong `blocks.rs:97-155`):
1. Input gốc (`BlockRole::Root`) hoặc cha (`BlockRole::Parent`, khi FROM có JOIN) được resolve trước; `input()` (dòng 174) xử lý derived source ở FROM/JOIN và bắt buộc input đó phải khớp đúng một trong hai vai `Parent`/`Filtered` — nếu không khớp hình dạng mong đợi (ví dụ `Parent` phải có `bounds` và ORDER BY phủ đúng output) thì từ chối thẳng (dòng 208-225), không rơi xuống đường cũ.
2. Mỗi JOIN còn lại trong FROM (tối đa 2, dòng 105) phải tự chứng minh FK theo đúng một chiều (`fk()` dòng 235-238 tra `catalog.joins()`), từ chối nếu cả hai chiều đều đúng/sai (dòng 142-149) — tránh nhập nhằng hướng JOIN.
3. `local()` (dòng 240) phân giải từng cột output; nếu gặp subquery vô hướng ở tầng gốc, `scalar()` (trong `blocks/scalar.rs`) xử lý `TOP(1)` (→ `BlockRole::First(edge)`, yêu cầu ORDER BY phủ đủ PK của input qua `covers_pk`, dòng 90-97) hoặc `COUNT(*)` tương quan (→ `BlockRole::Count(edge)`, dòng 99-100) — hai vai này độc quyền lẫn nhau theo `top.is_some()`.
4. `check_order()` (`names.rs:178-200`) là nơi chặn row-multiplication: khoá PK của input đầu tiên phải được ORDER BY phủ đủ (dòng 185), và nếu có `BlockRole::Parent` ở cùng scope thì ORDER BY của con phải **có cùng tiền tố chính xác** (field + hướng) với ORDER BY của cha (dòng 188-196) trước khi được phép thêm khoá phân biệt riêng của con — đây chính là quy tắc "phủ khoá cha trước, rồi mới khoá sắp xếp con" mà `docs/decisions/0014-g98.md` mô tả.

`6787b9a` thêm `crates/posql-compiler/src/catalog/block_tests/dispatch.rs` — **đúng bài kiểm phân tuyến hợp nhất** mà tôi đề nghị ở review `plan/g9.8` (`a41478b`, rủi ro #1: "số nhánh rẽ dispatch tăng dần qua từng mốc, nên có một bài kiểm hợp nhất"). File này liệt kê 12 `Route` (Flat/Relation/Set/JoinPage/Distinct/Wrapper/Scoped/ExistsPage/Read/Lookup/Blocks/Reject) và xác nhận từng input chỉ khớp đúng một route bằng cách kiểm tra các trường loại trừ lẫn nhau của `CatalogPlan` (dòng 29-32: khi `spec.blocks.is_some()`, khẳng định `read`/`scoped`/`relation`/`page`/`join` đều `None`).

## Review citation

`docs/streams/b-compiler.md@d16d52f` và `docs/status.md@ab10186` xác nhận review tự động `plan/g9.8@a41478b` được đọc trước khi tách nhánh ("không có điểm chặn"), và phần "Rủi ro #1 — dispatch hợp nhất" được giải quyết trực tiếp bằng `block_tests/dispatch.rs` ở `6787b9a`.

## Rủi ro và giới hạn còn lại

1. **Rủi ro #2 từ review `plan/g9.8` (va chạm `Checked.scoped_counts` với cap COUNT toàn câu cũ) đã được xác nhận an toàn — không chỉ bằng quy ước, mà bằng cấu trúc kiểu dữ liệu.** `OutputOrigin` (`posql-core/src/lib.rs:60-74`) có `Block{ordinal}` và `Computed{op: Count,...}`/`CountStar` là hai biến thể **loại trừ lẫn nhau** của cùng một enum: một output ở tầng ngoài cùng của câu lệnh không thể vừa là `Block{..}` vừa là `Computed::Count`. Vì dispatch của `blocks::applies` tách biệt hoàn toàn với đường `relational`/`read` (nơi duy nhất sinh ra `Computed::Count`/`CountStar` ở tầng ngoài), một câu lệnh đã đi vào nhánh `blocks::compile` không bao giờ có `plan.catalog.outputs` chứa `CountStar`/`Computed::Count` — tức biến `counts`/`global_count`/`at_most_one` ở `posql-postgres/src/lib.rs:398-416` luôn rỗng/false khi `scoped_counts` (từ `BlockRole::Count`) khác rỗng. Chú thích tại `posql-postgres/src/catalog.rs:308` ("Scalar and CTE counts are not global aggregates of the outer SELECT") xác nhận đây là chủ đích thiết kế, không phải trùng hợp của dispatch hiện tại — nên rủi ro này được đóng, không chỉ hoãn.
2. **`6935dde`/`91734f1`/`3ffaf92` (các commit merge chéo A nhận B) cho thấy B phụ thuộc khá chặt vào thứ tự merge với A để kiểm trên dây thật** — không phải lỗi, nhưng nghĩa là B tự thân (không merge với A) không có bài kiểm wire-level nào cho `BlockRole::First`/`Count`; toàn bộ kiểm trên dây cho hai vai scalar này nằm ở A98 (`674d523`/`1056ca3`). Nếu tách nhánh tương lai mà A chưa merge kịp, một hồi quy ở `scalar.rs` có thể lọt qua `cargo test` của riêng B (chỉ test ở tầng compile-plan, không phát).

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g98verify/wt-b-compiler`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 371 passed; 0 failed
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

Độc lập biên dịch và chạy `docs/g9.8/preflight.rs` (trên `g98/integration`, cùng nguồn B đã ghép) bằng cách build `posql-compiler`/`posql-catalog`/`posql-postgres` offline/locked rồi liên kết qua `rustc --extern`, dùng trực tiếp `docs/g9.8/commands.jsonl` đã commit sẵn (hash khớp `inputs.sha256`) thay cho bước sinh lại qua `dotnet` (không có `dotnet` trong môi trường review). Kết quả khớp chính xác byte-for-byte với `compiler-v7.jsonl` đã publish: `32 EF commands, 8 shapes, 40 int parameters, peak 80 tokens, 4 compiled with v7`, và cả sáu `T98.0x` đều bị từ chối đúng như acceptance mô tả (`Unsupported SELECT feature` / `Ambiguous output label`).

## Kết luận

Nhánh B hiện thực đúng phần lõi khó nhất của G9.8: dispatch tách biệt `blocks` khỏi mọi đường cũ, một bảng slot toàn câu duy nhất (tránh lặp lại lỗi nullability-theo-giá-trị của G9.7), và quy tắc phủ khoá cha trước khoá con để chặn row-multiplication sai. Cả hai rủi ro nêu ở review kế hoạch đã được giải quyết bằng commit cụ thể, một trong hai (va chạm scoped_counts) được xác nhận an toàn ở mức cấu trúc kiểu dữ liệu chứ không chỉ ở mức test. Một điểm phụ thuộc merge-order với A đáng theo dõi nhưng không chặn.
