<!-- posql-review: source-branch=g96/b-compiler reviewed-commit=9cf5df1536b149e779e3160bebd859d71de65bcc updated=2026-12-28T12:14:23Z -->
# Review: `g96/b-compiler`

**Commit đã review:** `82e2762` · **So với:** `plan/g9.6` (`1d0960a`, nền kế hoạch đã chốt)

**Lưu ý về cách G9.6 tổ chức nhánh.** Giống G9.3–G9.5, bốn luồng cross-merge liên tục chứ không tách biệt tới cuối. `git log g96/b-compiler ^plan/g9.6 ^g96/a-tds ^g96/c-postgres ^g96/d-integration` chỉ còn lại 3 commit (`82e2762`, `89aacd8`, `e6ad470`); các commit nền `B96.1–4` (`775532c`, `fb1119a`, `380cb75`, `cc33c19`, `3710ec4`) đã được merge sang cả A/C trước khi nhánh này tới B96.5, nên review dưới đây đọc **toàn bộ nội dung B sở hữu** theo tiền tố `B96.x`/file path (`crates/posql-compiler/src/catalog/**`, `crates/posql-catalog/src/lib.rs`), không chỉ phần "exclusive" theo nhánh.

## Luồng xử lý: từ token tới `PageSpec` gắn vào `CatalogPlan`

`catalog.rs::compile` (dòng ~61–90) thêm đúng một điểm rẽ nhánh mới, đặt **trước** các nhánh cũ: `catalog.format() == 6 && resolve::relational::derived::applies(query)` → `derived::compile`, rồi mới tới `nested || query.with.is_some()` (scoped, G9.5) và `relational::applies` (JOIN/GROUP/SET, G9.4). Không có fallback — khớp đúng ADR 0012 ("Không thử lần lượt nhiều bộ phân giải"). `resolve::relational::page.rs::BoundSelect::page` là điểm hội tụ: nhận `PageBounds` đã bind cùng tham số int, chứng minh thứ tự trên `self.order` theo ba nhánh (`prove_join`/`Distinct`/`Group`), rồi `page.valid_shape(params)` (từ `posql-core/src/paging.rs`) kiểm cục bộ (1–8 khóa phân biệt, bounds hợp lệ theo miền) trước khi trả `PageSpec`. `resolve/scoped/page.rs::Resolver::page` làm việc tương tự cho nhánh EXISTS, với điều kiện chặt hơn: `self.plan.graph.scopes` phải đúng `[root, child]` (không cho hai tầng).

## Phần việc đáng chú ý nhất: tách đúng hai tín hiệu cú pháp trùng nhau

`docs/g9.6/decisions/0012-g96.md` (đọc ở review `plan/g9.6`) nêu một rủi ro dispatch: cả lớp bọc DISTINCT (R40, `(SELECT DISTINCT ...) AS d`) và truy vấn lồng G9.5 (CTE/EXISTS/IN/scalar) đều có thể bắt đầu bằng dấu `(SELECT`. Review `plan/g9.6` của tôi đã nêu đúng câu hỏi này ("nhánh rẽ dispatch mới chèn trước một nhánh rẽ cũ... cần test rõ ràng"). Commit `89aacd8` trả lời trực tiếp — file `catalog/paging_tests/dispatch.rs` có dòng mở đầu: *"WRAP-96 and SCOPE-96 share a lexical signal but have disjoint AST roots"*, và test `derived_dispatch_distinguishes_cte_exists_and_an_invalid_wrapper` dựng đúng bốn trường hợp cạnh nhau — CTE, EXISTS, lớp bọc hợp lệ, lớp bọc gần giống nhưng chiếu thêm một cột — xác nhận `resolve::scoped::nested(&tokens)` (tín hiệu từ vựng, đều `true` cho cả bốn) và `derived::applies(query)` (tín hiệu AST, chỉ `true` cho hai cái cuối) **không trùng nhau theo thiết kế**: EXISTS/IN nằm trong `WHERE`, không phải `TableFactor::Derived` trong `FROM`, nên `applies()` (chỉ quét `select.from`) không bao giờ bắt nhầm chúng. Test `two_correlated_exists_remain_legal_only_without_root_paging` tiếp tục đóng đúng câu hỏi thứ hai tôi nêu (EXISTS lồng hai tầng + phân trang): lấy `R30` của G9.5 (ba scope), xác nhận vẫn chạy được không trang (`cat.page.is_none()`), rồi xác nhận thêm TOP hoặc OFFSET/FETCH vào đúng câu đó đều bị từ chối ở cả catalog cũ (`OLD`, không có path mới) lẫn catalog mới (`LAB`). Đây là bằng chứng cụ thể, không phải suy luận, rằng hai rủi ro nêu trong review kế hoạch đã được đóng bằng test trước khi tôi đọc code.

## Chứng minh thứ tự JOIN đúng như ADR mô tả, kể cả phần "có thể từ chối thừa"

`relational/page.rs::prove_join` cài đúng thuật toán ADR: lan truyền lớp tương đương PK chỉ qua cạnh `JoinKind::Inner` (bỏ qua LEFT — `if edge.kind != JoinKind::Inner { continue; }`), tối đa `self.joins.len()` vòng lặp (bounded fixed-point, không dùng disjoint-set vì tối đa 5 cạnh), rồi đòi mọi occurrence trong `self.tables` có đủ PK trong tập `covered`. Vì LEFT không lan truyền, R37 (self-join LEFT trên `Orders`) buộc cả hai alias (`o.Id`, `o0.Id`) phải có mặt trực tiếp trong `ORDER BY` — đúng dữ liệu SQL ở `docs/g9.6/linq.md` tôi đã đối chiếu khi review kế hoạch. `fn count_comparison` giới hạn đúng `HAVING COUNT(*) >= @n` (không nhận biểu thức khác), và nhánh `Distinct` đòi `self.items.len() == order.len()` cùng mọi item là `Value::Field` nằm trong `order` — tức là "phủ toàn bộ tuple chiếu" theo đúng câu chữ ADR, không chỉ một phần.

## Rủi ro / góp ý

1. **`page.rs` dùng chung một hàm `int_predicate`/`int_scalar` đệ quy để duyệt cây biểu thức WHERE/ON** (dòng cuối file) nhưng không giới hạn độ sâu riêng — độ sâu đã bị `Budget` ở tầng resolve chặn trước đó (ngân sách parser 16 theo ADR), nên không phải lỗi, nhưng đáng ghi chú nếu sau này có người gọi `int_predicate` từ một chỗ chưa qua `Budget`.
2. **`PageDomain::Distinct { wrapper }` giữ cờ `wrapper` chỉ để chẩn đoán/cache** (đúng như ADR nói "không chứng minh AST gốc") — nghĩa là nếu `derived::compile` có lỗi để một lớp bọc không hợp lệ lọt qua (ví dụ do sai sót tương lai trong `source()`), `page.rs` phía dưới sẽ không tự phát hiện lại, vì nó tin tưởng `plan.items`/`plan.order` đã được `BoundSelect::resolve` xác minh đầy đủ ở lớp trong. Việc này đã có `C96` xác minh độc lập ở tầng Postgres (xem review `g96/c-postgres`), nên không phải lỗ hổng, nhưng nếu `g96/b-compiler` thêm một biến thể lớp bọc khác trong tương lai, cần giữ đúng kỷ luật "C luôn kiểm lại, không tin cờ `validated`".
3. Không thấy test nào phủ trường hợp `ORDER BY` có đúng 9 khóa (vượt biên trên của `valid_shape` là 8) cho riêng domain `Group`/`Distinct` tách biệt với domain `Join` — `limits.rs` (198 dòng) nhiều khả năng đã phủ việc này; chưa đọc hết file đó trong lượt review này do giới hạn thời gian, nên không khẳng định thiếu, chỉ ghi lại để lượt sau xem kỹ `paging_tests/limits.rs` nếu còn thay đổi.

## Đã chạy kiểm để xác minh

Từ worktree sạch tại `82e2762`: `cargo test --locked --workspace` → tất cả pass (300 test trong các crate không-TDS/server, xem chi tiết ở review `g96/integration`), `cargo clippy --workspace --all-targets -- -D warnings` sạch, `cargo fmt --all --check` sạch.

## Kết luận

Không có vấn đề chặn. Thiết kế dispatch và chứng minh thứ tự khớp đúng ADR 0012, và hai điểm rủi ro tôi nêu ở review kế hoạch đã có test trực tiếp trả lời. Góp ý ở trên là để lưu ý cho lượt sau, không chặn tiến độ.

## Cập nhật 28-12-2026 · tới commit `9cf5df1`

Hai commit mới: `bfc4999` (code) và `88b0e7e`/`9cf5df1` (bàn giao). `docs/streams/b-compiler.md` dẫn đúng `https://github.com/OrgGem/posql/blob/4d653a82.../REVIEW.md` — khớp SHA `4d653a82`, chính là commit review tôi đã push cho `g96/b-compiler` — và xử lý cả ba góp ý tôi nêu:

1. **Góp ý 1 (ngân sách độ sâu của `int_predicate`/`int_scalar`)**: chú thích mới xác nhận hai hàm đệ quy này chỉ chạy trên cây WHERE/ON *sau khi* `resolve/typed.rs` đã tính ngân sách biểu thức — tức độ sâu đã bị chặn từ trước, không phải một lỗ hổng bỏ sót.
2. **Góp ý 2 (cờ `wrapper` không tự chứng minh AST gốc)**: chú thích mới nói rõ cả B và C đều phải kiểm khóa trên tuple đã phân giải "kể cả khi có cờ `wrapper`" — và đặc biệt, khi đổi luật lan truyền đẳng thức INNER sau này, **phải đối chiếu đồng thời** `prove_join` (B, `relational/page.rs`) với `verify_keys` (C, `posql-postgres/src/catalog/paging.rs`) — đúng yêu cầu tôi nêu về chú thích chéo hai phía, giờ cả hai file đều có dòng trỏ sang nhau (xem thêm ở review `g96/c-postgres`).
3. **Góp ý 3 (biên 9 khóa chưa xác nhận riêng cho Group/Distinct)**: `bfc4999` thêm `check_order_ceiling` — với catalog chín cột int, xác nhận 8 khóa hợp lệ, thêm khóa thứ 9 vào `PageSpec.order` (giữ nguyên nhóm/chiếu) thì `valid_shape` phải trả `false`; áp dụng cho cả `Group` (test cũ, giờ gọi thêm hàm này) và `Distinct` ở cả hai dạng trực tiếp/bọc (test mới `distinct_order_ceiling_is_the_same_before_and_after_wrapper_lowering`). Đúng ba trường hợp tôi nêu nghi vấn, nay đều có test minh nhiên.

Test catalog/compiler từ 114+15 lên 129+15 (thêm 2 test cho biên thứ 9), đúng số `docs/streams/b-compiler.md` công bố ("129 test compiler, trong đó có 23 test phân trang"). Không đổi hành vi runtime, chỉ thêm test và chú thích.

Từ worktree sạch tại `9cf5df1`: `cargo test --locked --workspace --all-features` khớp tổng toàn milestone (xem review `g96/integration`); clippy/fmt sạch.

Không có vấn đề chặn. Cả ba góp ý trước đã đóng bằng test hoặc chú thích cụ thể, không còn mục mở nào từ phía tôi cho nhánh này.
