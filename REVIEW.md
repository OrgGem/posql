<!-- posql-review: source-branch=g94/b-compiler reviewed-commit=17df8741175a675eee3e3e06ab9c6460048750f9 updated=2026-12-26T20:00:00Z -->
# Review: `g94/b-compiler`

**Commit đã review:** `17df874` · **So với:** `plan/g9.4` (`d29c78c`, nhánh cha thực sự)

## Lưu ý về cách G9.4 tổ chức nhánh

Giống G9.3, bốn luồng G9.4 cross-merge liên tục trong suốt quá trình (thậm chí dày đặc hơn G9.3 — gần như mọi commit kỹ thuật đáng kể của một luồng được merge ngay vào các luồng còn lại). Review này tập trung vào các commit mà B thực sự viết (tiền tố `B94.x`, `LIMIT-94`, và các file `posql-catalog`/`posql-compiler`): `79aa685`, `44fac47`, `1e01b34`, `bb30845`, `67324f2`, `f99438c`, `b97d787`. Commit lõi dùng chung (`a948a46`, `5c8283f` — kiểu `RelationPlan`/`JoinKind`/`SetOp` trong `posql-core`) do D viết, được review ở `review/g94/d-integration`.

## Code flow phần B sở hữu — bộ phân giải quan hệ nhiều nguồn mới

```
TOML format=4 (lab-v4.toml, 6 bảng: Customers/Regions/Products/Orders/OrderLines/Payments)
    │  posql_catalog — self-FK cho phép khi khác cột (from[1] != to[1]), ID bảng/cột/
    │  database/role dùng chung một không gian tên (kiểm disjoint), digest riêng "format 4"
    ▼
compile_catalog_typed() → nếu có JOIN → resolve::relational::compile() (nhánh mới, tách
    hẳn khỏi resolve cũ của format 1-3, không đụng code đường cũ)
    ▼ Sources::parse() — chuỗi JOIN tuyến tính (mỗi cạnh giới thiệu đúng occurrence kế tiếp,
    │  kiểm bởi RelationPlan::valid_shape() ở posql-core), FULL JOIN chỉ nhận MỘT đẳng thức
    │  khóa (không AND), INNER/LEFT/RIGHT cho phép thêm điều kiện dạng AND nhưng chỉ đẳng
    │  thức ở TOP-LEVEL của AND mới được coi là "bằng chứng cạnh FK" — lồng trong NOT/OR
    │  không được tính (đúng ghi chú "the same equality nested below NOT or OR is never
    │  a proof of adjacency")
    ▼ GroupScope/group.rs — GROUP BY áp luật phụ thuộc hàm CHẶT (không tận dụng suy luận
    │  phụ thuộc theo PK mà PostgreSQL hỗ trợ nhưng SQL Server không có), HAVING chỉ nhận
    │  khóa nhóm hoặc hàm tổng hợp đã duyệt qua having.rs
    ▼ set.rs — UNION/UNION ALL/EXCEPT/INTERSECT: đúng 2 nhánh SELECT phẳng, nullable =
    │  hợp hai phía (UNION/ALL) hoặc chỉ phía trái (EXCEPT/INTERSECT), nhãn luôn lấy từ trái
    ▼ expr.rs/resolve/typed.rs — mở rộng Scalar/Condition để mang theo thông tin aggregate
      (COALESCE(SUM(x),0)/`0.0` chỉ nhận đúng dạng này, không mở literal thập phân tổng quát,
      không bao giờ đi qua f64 — đúng ghi chú "must never involve f64")
```

## Khớp chính xác với ADR 0010 ở những điểm tinh tế nhất

1. **NULL-mở rộng lan truyền qua nhiều cạnh JOIN xa nhau**: `RelationPlan::null_extended()` (D viết, B dùng qua `Visible::extended()`) và test `self_join_uses_occurrence_and_a_later_right_join_extends_the_prefix` xác nhận đúng kịch bản tôi gọi là "dễ bị bỏ sót" khi review `plan/g9.4`: một RIGHT JOIN ở cạnh thứ hai khiến **cả hai** occurrence phía trước (0 và 1) trở thành nullable, không chỉ occurrence liền kề cạnh đó.
2. **GROUP BY/HAVING cố tình chặt hơn PostgreSQL thực tế**: `GroupScope::field()` chỉ chấp nhận cột nằm trong danh sách khóa `keys` đã duyệt tường minh — không có đường nào để PG tự suy luận phụ thuộc hàm từ PK rồi B "quên" chặn, vì B không bao giờ sinh SQL tham chiếu cột ngoài khóa ở vị trí không phải aggregate.
3. **FULL JOIN giới hạn đúng một đẳng thức khóa, không AND**: `Visible::edge()` trả `Err(UNSUPPORTED)` ngay khi gặp `Condition::And` dưới `JoinKind::Full` — khớp đúng lý do ADR nêu ("FULL giữ đẳng thức khóa duy nhất để PG thực thi được").
4. **Literal âm ngoài miền i32** (điểm tôi từng nêu ở review `plan/g9.3`, được ADR 0009 sửa ở `plan/g9.4`): `b97d787` xác nhận bằng test thật — "HAVING chấp nhận −2147483648 và từ chối −2147483649" — đúng dự đoán và đúng tài liệu.

## Đã chạy kiểm để xác minh

`cargo test -p posql-catalog -p posql-compiler` trên bản ghép `g94/integration`: **13/13** (catalog) và **86/86, 1 ignored** (compiler) pass — khớp chính xác số B tự báo cáo ("13 test catalog và 86 test compiler"). `cargo clippy -p posql-catalog -p posql-compiler --all-features --all-targets -- -D warnings` sạch, `cargo fmt --check` sạch. Không build được đứng một mình (phụ thuộc `RelationPlan`/`JoinKind` của D và `physical_type`/`decode` của A/C qua cross-merge).

## Rủi ro / góp ý

Không phát hiện vấn đề cần chặn khi đọc code. Điểm đáng chú ý nhất không phải rủi ro mà là chất lượng: việc tách hẳn `resolve/relational.rs` thành module riêng (thay vì chắp vá vào `resolve.rs` cũ của format 1-3) giữ cho đường xử lý cũ (R01-R14) không bị ảnh hưởng về mặt cấu trúc — rủi ro hồi quy khi mở rộng một compiler đã có nhiều tầng là thấp hơn nhờ cách tách này.

## Kết luận

Phần việc B triển khai đúng và đầy đủ cả ba trụ cột mới của G9.4 (JOIN nhiều nguồn/tự-JOIN, GROUP BY/HAVING, phép tập hợp) theo sát ADR 0010 ở cả những chi tiết tinh vi nhất (NULL lan truyền qua nhiều cạnh, luật phụ thuộc hàm chặt hơn PG mặc định, giới hạn FULL JOIN). Phản hồi đúng góp ý review trước về literal âm. Không có vấn đề cần chặn.
