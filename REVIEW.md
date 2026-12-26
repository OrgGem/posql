<!-- posql-review: source-branch=g93/b-compiler reviewed-commit=9079542600d01c42c313c6644c80ddf61cb2886c updated=2026-12-26T14:30:00Z -->
# Review: `g93/b-compiler`

**Commit đã review:** `9079542` · **So với:** `plan/g9.3` (`ef93624`, nhánh cha thực sự)

## Lưu ý về cách G9.3 tổ chức nhánh — khác G9.2

G9.2 từng có một commit "lõi" dùng chung rồi bốn luồng hoàn toàn tách biệt. G9.3 phát triển **liên tục cross-merge lẫn nhau** trong suốt quá trình (A/B/C/D merge qua lại nhiều lần), nên diff đầy đủ `plan/g9.3...g93/b-compiler` chứa cả các commit "nền" không phải do B viết (`2d7ba6d` của D — kiểu `TypeSpec`/`BindValue`/`OutputOrigin` trong `posql-core`; `3d98282` của D — fixture PG). Review này chỉ đi sâu vào các commit B thực sự sở hữu (theo đường dẫn file và tiền tố commit message): `c184d44`, `bbc7d83`, `99e98eb`, `99df4fe`, `0f41b35`, `a9a7993`, `1ddf528`. Phần của D được review ở `review/g93/d-integration`.

## Code flow phần B sở hữu

```
TOML format=3 (lab-v3.toml, bảng Products) ──> posql_catalog::types::parse()
    │  ánh xạ cặp (pg, tds) → Kind: tinyint/smallint/bigint/decimal(p,s)/date/
    │  datetime2(s)/uuid/varbinary(n)/nvarchar(n)/real/float — từ chối mọi
    │  cặp không khớp đúng bảng tra cứu, không suy luận ngầm
    ▼ tag(kind) — canonical 3-byte digest tag, TÁCH family NVarCharN khỏi NVarChar(50)
    ▼ CatalogSnapshot::parse() — reuse "legacy_nvarchar" marker để giữ tương thích n=50
compile_catalog_typed(catalog, sql, &[(name, BindValue)]) — format ≥ 2, Typed chỉ format 3
    ▼ resolve::resolve() → Scope::scalar()/condition() (catalog/resolve/typed.rs, 431 dòng)
    │  - ép kiểu số nguyên: tinyint<smallint<int<bigint, widen trước khi so/+/-
    │  - CAST: decimal→decimal giữ nguyên PG round-half-away-from-zero; int narrowing
    │    luôn từ chối trừ khi đích rộng hơn; literal NULL/0/1 → CAST(bit) qua bind
    │  - CASE/COALESCE/ISNULL: kiểu = same_or_wider hai nhánh, nullable tính theo
    │    luật đã khai báo trong ADR 0009 (OR cho CASE, AND cho COALESCE)
    │  - IN/BETWEEN/NOT IN giao thẳng cho PG xử lý logic ba trị (không tự rewrite
    │    thành AND/OR), nên NULL trong danh sách tự động cho đúng ngữ nghĩa UNKNOWN
    ▼ expr::Scalar/Condition::emit() (catalog/expr.rs, 257 dòng) — sinh SQL tham số hóa,
      budget giới hạn 128 nút + độ sâu 16, không bao giờ nhận văn bản AST thô
    ▼ OutputOrigin::Computed{op, kind, nullable, columns, slots} — C xác minh lại kiểu
      và nguồn cột từng biểu thức trước khi tin
```

## Hai lỗi thật tự phát hiện và tự sửa trong luồng này

1. **`99e98eb` sửa chính `bbc7d83` cùng ngày**: bản đầu để một cột `nvarchar(50)` khai báo kiểu format-3 (`types::parse`) tự rơi xuống `Kind::NVarChar` cũ (không ràng buộc độ rộng PG) mà không cần đánh dấu gì — nghĩa là một cột mới khai 50 đơn vị sẽ *âm thầm* mang ngữ nghĩa cũ. Bản sửa bắt buộc cờ `legacy_nvarchar = true` tường minh mới được quy về `Kind::NVarChar`, đồng thời tách tag digest của `NVarCharN` (gia đình 14) khỏi `NVarChar` (gia đình 3) — nếu không tách, hai cột khác ngữ nghĩa nhưng cùng n=50 có thể trùng digest, một dạng xung đột khó phát hiện.
2. **`1ddf528` sửa một lỗi thật do thư viện `sqlparser` gây ra**: chuỗi T-SQL nén `Updated<@before` (Dapper không chèn khoảng trắng quanh `<`) bị `sqlparser 0.64` hiểu nhầm thành toán tử `<@` của PostgreSQL (containment) + từ `before`, ngay cả trong `MsSqlDialect`. `normalize_less_than_param()` phát hiện đúng token `ArrowAt` kề một `Word` không có quote/không bắt đầu bằng `@`, rồi viết lại thành `<` + `@before` — chỉ áp dụng khi hai token liền kề đúng mẫu, không đụng vào chuỗi/comment/định danh có quote. Phát hiện này đến từ việc đối chiếu SQL thật Dapper sinh ra với SQL EF Core sinh ra cho cùng truy vấn R09 — một ví dụ tốt cho giá trị của việc kiểm nhiều driver thay vì chỉ một.

## Điểm thiết kế đáng chú ý

- **`IN`/`NOT IN`/`BETWEEN` giao cho PG xử lý logic ba trị trực tiếp** thay vì tự rewrite thành cây AND/OR — lựa chọn đúng, vì PG và T-SQL có ngữ nghĩa `NOT IN` với NULL giống hệt nhau (luôn UNKNOWN nếu danh sách chứa NULL), nên không cần logic đặc biệt mà vẫn khớp đúng tiêu chí "`Id NOT IN (1, NULL)` không trả hàng" của acceptance.
- **Ép kiểu `tinyint → smallint` vẫn phát CAST trung gian qua `Int`** dù cả hai cùng ánh xạ PG `int2` — giữ dấu vết "đã widen về mặt logic" dù PG sẽ coi đây là no-op, tránh tình huống kiểu danh nghĩa và kiểu PG lệch nhau một cách âm thầm.
- `literal_int()` xử lý đúng số âm (qua `UnaryOperator::Minus` + parse trực tiếp thành `i32`) — giải đáp đúng điểm tôi còn để ngỏ ở review `plan/g9.3` ("literal âm vượt phạm vi i32 xử lý ra sao"): parse thất bại → `UNSUPPORTED`, bị từ chối chứ không tự nâng kiểu, đúng hướng an toàn tôi đã dự đoán.

## Đã chạy kiểm để xác minh

`cargo test -p posql-catalog -p posql-compiler` trên `9079542` (qua bản ghép `g93/integration`, vì bản thân nhánh này không build độc lập — thiếu API `physical_type`/`decode`/`verify` của A/C/D): **12/12** (catalog) và **64/64, 1 ignored** (compiler) pass — khớp đúng con số B tự báo cáo trong `docs/streams/b-compiler.md` ("catalog đạt 12/12, compiler đạt 64 test thường"). `cargo clippy -p posql-catalog -p posql-compiler --all-targets -- -D warnings` sạch, `cargo fmt --check` sạch.

## Kết luận

Phần việc B mở đúng cây biểu thức CASE/COALESCE/CAST/IN/BETWEEN và hệ kiểu mở rộng (tinyint→bigint, decimal(p,s), date/datetime2, GUID/varbinary, nvarchar(n)) theo đúng ADR 0009, với kỷ luật tốt về việc không để SQL/kiểu thô từ client lọt vào emitter. Hai lỗi thật phát hiện trong quá trình (digest/legacy-width collision, trình phân tích cú pháp hiểu nhầm `<@`) đều được tự sửa và có test hồi quy riêng. Không có vấn đề cần chặn.
