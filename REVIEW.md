<!-- posql-review: source-branch=g91/integration reviewed-commit=4b541eddcd6862fdd52710268e179ccd7b2c76e9 updated=2026-12-26T03:59:38Z -->
# Review: `g91/integration`

**Commit đã review:** `4b541ed` (đầu `g91/integration`) · **So với:** `plan/g9` (`2898cf4`, nhánh cha thực sự — diff với `main` lẫn nhiều lịch sử không liên quan nên không dùng)

## Tóm tắt tính năng

Đây là nhánh triển khai thật của G9.1: **thay ánh xạ bảng tĩnh (2 bảng hard-code trong enum `Field`) bằng một catalog động, có kiểm chứng mật mã học, nạp từ file cấu hình `POSQL_CATALOG_FILE`**. Đúng hướng mà review kiến trúc trước đã đề xuất là bước nền tảng bắt buộc (G9 trong lộ trình đã thảo luận). Thêm hồ sơ SQL mới `catalog-v1`, song song tồn tại với `customers-v1`/`sales-v2` cũ (không thay thế, không phá vỡ).

## Code flow

```
TOML catalog file ──(khởi động)──> posql-catalog::CatalogSnapshot::parse()
                                         │  validate tên, kiểu, PK, quyền "select" only
                                         │  tính fingerprint SHA-256 (digest)
                                         ▼
Request TDS (sp_executesql hoặc tedious @statement)
        │
        ▼ posql-tds::rpc::decode_catalog()        [RPC envelope, hỗ trợ cả SqlClient và tedious]
        ▼ posql-compiler::catalog::compile_catalog()
                │  normalize_fetch()  — chuẩn hoá OFFSET..FETCH NEXT..ROWS ONLY
                │  resolve::resolve() — Scope (bảng+alias) → project/filter/order/page
                ▼  ResolvedPlan::emit() — sinh SQL PG tham số hoá, không literal, không AST thô
        ▼ QueryPlan { source: Source::Catalog { table_id, digest }, ... }
        ▼ posql-postgres::catalog::begin_locked()
                │  so digest với statement cache (catalog_hit)
                │  LOCK TABLE ONLY ... ACCESS SHARE
                │  verify() — truy vấn pg_catalog để xác nhận: đúng oid/kiểu/typmod/nullable/
                │             collation/vị trí PK, và role hiện tại CHỈ có quyền SELECT
                │             (không INSERT/UPDATE/DELETE/TRUNCATE/TRIGGER/MAINTAIN, không
                │             superuser, không bypass RLS, không sở hữu bảng)
                ▼ thực thi SELECT đã chuẩn bị, trả hàng qua đường TDS hiện có
```

Đây là một thiết kế **defense-in-depth thực sự**, không chỉ tin vào catalog tĩnh: mọi lần bắt đầu giao dịch đều xác minh lại trực tiếp với PostgreSQL rằng schema và quyền khớp đúng với những gì catalog khai báo, không chỉ lúc khởi động (`probe()`) mà cả mỗi lần dùng bảng (`begin_locked()` → `verify()`, có cache theo digest để tránh query lặp mỗi lần). Nếu ai đó sửa catalog trỏ sang bảng khác hoặc PG có schema/quyền lệch, gateway từ chối chứ không âm thầm chạy sai.

## Tính năng mới cụ thể

| Tính năng | Trước (customers-v1/sales-v2) | Sau (catalog-v1) |
|---|---|---|
| Số bảng | Cố định 2 (`Customers`, `Orders`), hard-code trong enum | N bảng tuỳ ý (≤64), nạp từ TOML, không cần build lại binary |
| Cột | 3 cột cố định (`Id/Name/SortKey`) | Tuỳ ý theo khai báo catalog, đã hỗ trợ `Int`, `Bit`, `NVarChar` |
| Alias bảng | Không có (match tên cố định) | Có, hỗ trợ `FROM dbo.X AS alias` |
| Phân trang | Chỉ `TOP` | `TOP` **và** cú pháp chuẩn T-SQL `OFFSET ... ROWS FETCH NEXT ... ROWS ONLY` (mới) |
| ORDER BY | Chỉ 2 cột cố định | Cột bất kỳ kiểu `Int`, có phát hiện nhập nhằng giữa alias output và tên cột gốc |
| Driver | Chỉ `Microsoft.Data.SqlClient` | Thêm hỗ trợ RPC envelope của `tedious` (Node.js): tham số `@statement` thay vì `@stmt`, cho phép bỏ qua `@params` khi không có bind |

## Những gì **vẫn chưa** làm được trong tăng dần này (quan trọng, cần nêu rõ cho người đọc review)

Nhóm phát triển đã tự ghi lại khá trung thực trong `docs/g9/results.md`, mình xác nhận lại bằng cách đọc code:

1. **Chỉ 1 bảng mỗi truy vấn — chưa có JOIN.** `Scope::new()` trong `resolve.rs` bắt cứng `[TableWithJoins { relation, joins }]` với `joins.is_empty()`, bất kỳ JOIN nào đều `UNSUPPORTED`.
2. **Tham số bind vẫn chỉ nhận kiểu `i32`.** `posql_tds::rpc::Rpc = (String, Vec<(String, Option<i32>)>)` không đổi. Cột `NVarChar` đọc được (project/SELECT) nhưng **không thể lọc hay so sánh bằng tham số chuỗi** (`WHERE Name = @name` không chạy được) — khớp đúng với "Lọc theo tham số chuỗi... còn bị từ chối" trong `docs/g9/results.md`.
3. **ORDER BY chỉ chấp nhận cột kiểu `Int`.** `Scope::order()` từ chối thẳng nếu `column.kind != Kind::Int` — nghĩa là không thể `ORDER BY Name` hay `ORDER BY Active` dù đọc được các cột đó.
4. **Không có COUNT/aggregate, không GROUP BY, không JOIN, không OR/IN/LIKE trong WHERE** — `filter()` chỉ nhận `AND`, 6 toán tử so sánh và `IS [NOT] NULL`, y hệt giới hạn của compiler cũ, chưa mở rộng.
5. **Hồi quy nhỏ đáng chú ý**: `SELECT 1 AS [Value]` (mẫu không có `FROM`, dùng để test kết nối) **không còn chạy được** trên `catalog-v1` vì `resolve()` luôn đòi `select.from` là đúng 1 bảng — trong khi `customers-v1`/`sales-v2` cũ cho phép câu này. Team đã ghi chú đúng điều này ("Cần lưu ý nếu ứng dụng dùng câu này để thử kết nối") nhưng đây là điểm cần nhớ khi so sánh tính tương thích giữa 3 hồ sơ.

Không có gì trong số này là lỗi — đều là giới hạn phạm vi được công bố rõ trong `docs/g9/results.md`, nhưng đáng được liệt kê tường minh trong review vì chúng là ranh giới tính năng thật, không phải chi tiết triển khai.

## Điểm code đáng chú ý khi đọc kỹ (không phải lỗi, nhưng đáng ghi nhận)

- `Bindings::finish()` dùng `self.slots[..self.inputs.len()].iter().any(Option::is_none)` để đảm bảo **mọi tham số `@x` client khai báo đều thực sự được dùng** trong SQL — nếu không, lỗi. Giữ đúng bất biến "không tham số dư thừa" từ compiler cũ.
- `fingerprint()` trong `posql-catalog` băm SHA-256 theo thứ tự trường cố định (không phụ thuộc thứ tự khai báo trong TOML) — dùng để cache statement theo digest ở tầng PG (`catalog_hit`). Vì `kind` trong catalog là `enum` Rust, thêm biến thể kiểu mới mà quên cập nhật match trong `fingerprint()` sẽ gây lỗi biên dịch (không khớp nhánh) chứ không âm thầm vỡ — an toàn kiểu dữ liệu tốt.
- `verify()` ở `posql-postgres/catalog.rs` là một câu SQL kiểm tra quyền **rất chặt**: loại trừ cả superuser, bypass RLS, sở hữu bảng, quyền ghi trên bất kỳ cột nào (kể cả cột không map), và còn tính tới `MAINTAIN` privilege (PG 17+). Đây là mức cẩn trọng cao hơn hẳn version trước, hợp lý khi catalog giờ do cấu hình ngoài quyết định thay vì compile-time.

## Test coverage

- `posql-catalog`: validate TOML sai định dạng, PK sai, trùng id, quyền khác "select"... (test đếm được ở `tests.rs`).
- `posql-compiler/catalog/tests.rs`: ~12 test case cho resolve (alias, ambiguous order, phân trang thiếu PK trong ORDER BY, OFFSET/FETCH...).
- Test đối chiếu thật qua 3 driver (EF Core LINQ, Dapper, Tedious) trên 2 bảng độc lập (`Customers`, `Regions`) — bao gồm cả kịch bản đổi catalog trỏ sang tên bảng/cột khác rồi khởi động lại để xác nhận không cần build lại binary.

## Kết luận

Chất lượng triển khai tốt, đúng hướng kiến trúc "catalog động thay enum tĩnh" mà review trước đề xuất là bước nền tảng. Phạm vi tính năng được giới hạn có chủ đích và ghi chép trung thực (đọc N bảng, không JOIN, bind chỉ `i32`, sort chỉ cột int). Không phát hiện lỗi logic hay lỗ hổng bảo mật trong phần đã đọc. Gợi ý cho bước kế tiếp (nằm ngoài phạm vi branch này): thêm bind tham số kiểu chuỗi, cho phép ORDER BY trên cột không phải Int, và xử lý lại trường hợp `SELECT` không có `FROM` để tránh hồi quy với các query kiểm tra kết nối.
