<!-- posql-review: source-branch=g96/c-postgres reviewed-commit=4d8d61a23eb2f60a4d8d63907ef827f08eeff1aa updated=2026-12-28T12:14:23Z -->
# Review: `g96/c-postgres`

**Commit đã review:** `f3aee9e` · **So với:** `plan/g9.6` (`1d0960a`, nền kế hoạch đã chốt)

**Lưu ý về cách G9.6 tổ chức nhánh.** Cross-merge liên tục như các mốc từ G9.3. `git log g96/c-postgres ^plan/g9.6 ^g96/a-tds ^g96/b-compiler ^g96/d-integration` còn lại 7 commit C thực sự sở hữu (`f3aee9e`, `ccf703e`, `a52e752`, `1289f29`, `c7611fa`, `f18e2bb`, `a9bfb05`), cộng hai nền dùng chung đã merge sớm (`e13095a`, `5917e13`). Review đọc toàn bộ `crates/posql-postgres/src/{catalog,catalog/paging,catalog_lab,prepared}.rs` theo tiền tố `C96.x`.

## Luồng xử lý: không tin `validated` của B, tự tính lại từ `CatalogPlan` và nguồn vật lý đã khóa

`catalog/paging.rs::valid_shape` (gọi sau khi topology JOIN/scope và ngân sách tham số đã qua) tái lập đúng cấu trúc ADR: ép `PageDomain::Join`/`Group`/`Distinct` phải tương ứng đúng `spec.relation` (loại trừ `set`, kiểm `grouped`/`distinct`/số bảng/loại cạnh), còn `PageDomain::Exists` chỉ chấp nhận khi `spec.scoped` có đúng `[root, child]` hai scope và slot TOP/OFFSET/FETCH nằm trong `root.slots`. `verify_keys` (chạy sau, với `sources: &[&Verified<'_>]` — PK/FK đã xác minh từ catalog **vật lý**, không phải catalog tĩnh) tự lặp lại thuật toán lan truyền PK qua cạnh INNER y hệt B (`relational/page.rs::prove_join`), nhưng tính độc lập trên dữ liệu đã khóa, không gọi lại hàm của B — đúng tinh thần "C xác minh lại từ kế hoạch và catalog đã khóa" của ADR 0012, không coi cờ đã qua B là bằng chứng.

## Bằng chứng phòng thủ theo đúng chiều sâu: giả lập "B hỏng" để tự kiểm C

Commit `a52e752` ("guard nested EXISTS at the PostgreSQL paging boundary **after plan review**") không chỉ thêm test khớp trường hợp thật, mà còn **giả lập một compiler lỗi**: dựng một `ScopedPlan` 3 tầng hợp lệ (EXISTS lồng trong EXISTS, review `plan/g9.6` của tôi từng nêu đúng câu hỏi này), lấy một `PageSpec` *hợp lệ thật* từ một truy vấn 2-tầng tương tự (cùng slot, cùng field, `page.valid_shape(...)` trả `true`), rồi **ép gán** `PageSpec` đó vào plan 3 tầng (`spec.page = Some(page)`) để kiểm `valid_plan` có tự phát hiện sai hay không — độc lập với việc B có bao giờ thực sự tạo ra tổ hợp này hay không. Kết quả: `assert!(!valid_plan(Some(&catalog), &nested))` — bị từ chối, vì lý do duy nhất còn lại là `graph.scopes.len() != 2`, không phải vì slot hay field sai (cả hai đều hợp lệ nếu xét riêng). Đây là thiết kế "không tin B" được kiểm bằng chính một ca B *không thể* tạo ra chứ không chỉ test input hợp lệ — mức phòng thủ cao hơn một test thông thường.

## `TypedKey`/cache: thêm đúng trường cấu trúc, phủ đủ sáu trục biến đổi độc lập

`prepared.rs::TypedKey` thêm `page: Option<PageSpec>` vào cả struct và `matches()` (dòng 54–84). Test mới `page_key_separates_structural_variants_even_when_sql_is_identical` khởi tạo một `PageSpec` hợp lệ rồi lần lượt đột biến **sáu trục độc lập** (đổi `wrapper` true/false, đổi `Top`↔`OffsetFetch`, đổi `skip`, đổi chiều sắp xếp, đổi occurrence, đổi column ID, và cuối cùng `page = None`) — mỗi lần đều xác nhận cache miss, đúng yêu cầu CACHE-96 "Tách hai dạng ở khóa cache". Đồng thời xác nhận đảo thứ tự `params` (giá trị bind) không ảnh hưởng tới việc khớp key — đúng nguyên tắc "không cache giá trị bind", chỉ cache hình dạng.

## Rủi ro / góp ý

1. `verify_keys` lặp lại gần như nguyên văn thuật toán lan truyền PK của B (`relational/page.rs::prove_join`) thay vì gọi chung một hàm — đây là chủ đích ("C không gọi lại hàm của B" để tránh một lỗi chung làm cả hai cùng sai), nhưng có nghĩa là nếu ADR 0012 sau này đổi luật lan truyền (ví dụ cho phép suy qua LEFT trong một số điều kiện), cả hai nơi phải sửa đồng thời và không có cơ chế test nào tự động phát hiện nếu một bên quên cập nhật. Đáng ghi một chú thích chéo giữa hai file (hiện `page.rs` của B có chú thích riêng, `catalog/paging.rs` của C cũng có chú thích riêng, nhưng không trỏ ngược lại nhau).
2. Không thấy test nào ở `g96/c-postgres` phủ trường hợp `OID`/kiểu cột đổi giữa lúc prepare và lúc cache hit riêng cho đường `page` (PG-96/CACHE-96 nói "kiểm lại ở lần prepare và cache hit, không lộ SQL" nói chung, không rõ có ca riêng cho paging) — có thể đã nằm trong phần dùng chung từ G9.3–G9.5 (không đổi ở nhánh này) nên không phải thiếu, chỉ chưa xác nhận được trong lượt đọc này.

## Đã chạy kiểm để xác minh

Từ worktree sạch tại `f3aee9e`: `cargo test --locked --workspace` → tất cả pass, `cargo test -p posql-postgres --features catalog-lab --lib --no-run` biên dịch sạch, `cargo clippy --workspace --all-targets -- -D warnings` sạch, `cargo fmt --all --check` sạch.

## Kết luận

Không có vấn đề chặn. Phần C giữ đúng kỷ luật "xác minh độc lập, không tin B" đã nhất quán từ G9.3, và lần này còn đi xa hơn bằng cách tự tạo ca lỗi giả định để kiểm biên phòng thủ — mức cẩn trọng phù hợp với vai trò lớp kiểm cuối trước khi chạm PostgreSQL thật.

## Cập nhật 28-12-2026 · tới commit `4d8d61a`

Một commit code (`e515155`) và bàn giao tiếp theo. `docs/streams/c-postgres.md` dẫn đúng `https://github.com/OrgGem/posql/blob/44a2f888.../REVIEW.md`, khớp SHA `44a2f888` — chính là commit review tôi đã push — và xử lý cả hai góp ý:

1. **Góp ý 1 (thiếu chú thích chéo giữa `verify_keys` và `prove_join`)**: cả hai hàm nay có chú thích trỏ sang nhau ở hai phía. Tài liệu bàn giao ghi rõ: nếu sửa luật suy khóa của ADR 0012, B và C phải cập nhật đồng thời, còn C vẫn tính lại độc lập dưới khóa PostgreSQL — giữ đúng kỷ luật không gọi chung hàm mà tôi từng ghi nhận là chủ đích.
2. **Góp ý 2 (chưa có ca OID/kiểu đổi riêng cho một trang đã cache, như O42)**: `catalog_lab/paging.rs` thêm ca cụ thể — đọc trang O42 hai lần bằng cùng statement, đổi `quantity` từ `int4` sang `int8` bằng DDL thật, xác nhận cả lúc cache nóng lẫn sau khi dọn cache đều báo lỗi catalog (không rò dữ liệu cũ), khôi phục `int4` thì statement mới được cấp lại và hai lần đọc tiếp dùng chung statement đó — phân biệt đúng "đổi kiểu buộc prepare lại" với "đổi giá trị không ảnh hưởng cache".

Từ worktree sạch tại `4d8d61a`: `cargo test --locked --workspace --all-features` và `cargo test -p posql-postgres --features catalog-lab --lib --no-run` đều sạch; clippy/fmt sạch.

Không có vấn đề chặn. Cả hai góp ý trước đã đóng bằng chú thích chéo và một test DDL-thật cụ thể.
