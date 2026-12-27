<!-- posql-review: source-branch=g95/c-postgres reviewed-commit=0548f774c7d47be134c2bdbbba66e6935df36a86 updated=2026-12-27T19:00:00Z -->
# Review: `g95/c-postgres`

**Commit đã review:** `0548f77` · **So với:** `plan/g9.5` (`7ad398f`, nhánh cha thực sự)

## Lưu ý về cách G9.5 tổ chức nhánh

Cross-merge liên tục giữa bốn luồng. Review này tập trung vào commit C thực sự sở hữu: `c9d56e8` (admit format 5), `3f24b87` (S2-3 — xác minh phụ thuộc, lineage COUNT, khóa cache), `b313c4d` (S1 — đo nguồn qua TLS), `de1b272` (S3-5 — cache, drift, rollback), `0548f77` (xử lý review kế hoạch), `fb22478` (hand-off).

## Code flow phần C sở hữu — xác minh độc lập cho cây truy vấn lồng

```
verify_sources(client, graph: &ScopedPlan, ...) ── posql-postgres/catalog/scoped.rs (mới)
    │  với mỗi scope: field() tra cứu input qua Verified đã khóa, CHỈ chấp nhận Kind::Int
    │  (đúng giới hạn "chỉ so sánh int" của ADR), đối chiếu scope.inputs với spec.dependencies
    │  THEO ĐÚNG THỨ TỰ (dependencies.next() != Some(&(occurrence, id)) → MISMATCH)
    ▼ với mỗi cạnh ScopeUse::Child: tra lại catalog.joins() + verify_fk() trên pg_constraint —
      không tin B rằng đây là FK hợp lệ, xác minh lại trực tiếp như mọi FK khác từ G9.2
    ▼ metadata(): TÁI TẠO ĐỘC LẬP kiểu/nullable mong đợi cho từng ScopeValue (Field/CountStar/
      Max/Scalar/One) từ cột vật lý đã verify, rồi so khớp với plan.columns — "Even a NOT NULL
      direct input can return NULL on zero rows" cho scalar subquery, đúng ngữ nghĩa SQL chuẩn
    ▼ prepared.rs::Key — mở rộng khóa cache: toàn bộ cấu trúc ScopedPlan (thứ tự occurrence,
      nguồn, inputs, slots, output value, parent/op của mỗi cạnh) cộng các chiều đã có từ G9.2-4
```

## Phản hồi trực tiếp góp ý review kế hoạch của tôi

`0548f77` ghi rõ: "Đã đối chiếu `review/plan/g9.5@d7d9263` với `7ad398f`" — phản hồi trực tiếp rủi ro tôi nêu về việc thêm biến thể kế hoạch thứ ba (`scoped`) có thể để lọt một nhánh `match`. Test mới (`scoped_and_flat_plans_cannot_share_a_route`) xác nhận có hệ thống: `scoped`/`relation`/`join` loại trừ lẫn nhau trong `valid_plan()`, và một kế hoạch có `OutputOrigin::Scoped{ordinal}` nhưng cây `scoped` đã bị xóa (`None`) — "mồ côi" — bị từ chối dù phần còn lại trông hợp lệ. Đây là bằng chứng cụ thể, không phải chỉ lời hứa, rằng rủi ro tôi nêu đã được đóng.

## Khóa cache được kiểm bằng cách đột biến từng trường, trên một truy vấn lồng hai tầng

`de1b272`/`prepared/scoped_tests.rs` dùng một câu EXISTS lồng 2 tầng thật (Customers → Orders → OrderLines) rồi lần lượt đột biến ~15 khía cạnh khác nhau của kế hoạch — thứ tự OID, digest, table_id, SQL, nullable, epoch, kiểu bind, phụ thuộc, ordinal đầu ra, sự tồn tại của cây scoped, thứ tự occurrence, nguồn scope, thứ tự inputs, slot, tên/giá trị output, parent/op của cạnh — xác nhận **mỗi** đột biến gây cache-miss. Đây là tiếp nối đúng mẫu phòng thủ đã thấy ở G9.4 (`computed_key_includes_inputs_slots_and_result_shape`), áp dụng cho một cấu trúc phức tạp hơn nhiều (cây thay vì chuỗi phẳng).

## Đã chạy kiểm để xác minh

Không build độc lập được (phụ thuộc `ScopedPlan` của D và `compile_catalog_typed` mở rộng của B qua cross-merge). Trên bản ghép `g95/integration`: `cargo test -p posql-postgres` đạt **41/41** (4 ignored, cần fixture PG riêng). `cargo clippy --all-features --all-targets -- -D warnings` sạch. Phần kiểm với PostgreSQL thật (`catalog_lab/scoped.rs`, `pg95.py` — bao gồm kiểm EXPLAIN thực ở 10.000 đơn cho R32/R34) chỉ biên dịch được, không chạy được trong môi trường review này (không có Docker/PG).

## Rủi ro / góp ý

Không phát hiện vấn đề kỹ thuật mới cần chặn. Giống các mốc trước, phần phụ thuộc PostgreSQL thật không thể tái chạy trong môi trường review này.

## Kết luận

C tiếp tục đúng vai trò "xác minh độc lập, không tin B" — mở rộng từ JOIN phẳng (G9.4) sang cây truy vấn lồng/CTE (G9.5), tái tạo độc lập kiểu/NULL cho từng dạng `ScopeValue` và mở rộng khóa cache tương ứng, có test đột biến hệ thống. Đã phản hồi cụ thể, có bằng chứng, cho rủi ro tôi nêu ở review kế hoạch. Không có vấn đề cần chặn.
