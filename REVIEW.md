<!-- posql-review: source-branch=g95/b-compiler reviewed-commit=6b69389cc89391e6333a6c2eaa484c96099d47bf updated=2026-12-27T19:00:00Z -->
# Review: `g95/b-compiler`

**Commit đã review:** `6b69389` · **So với:** `plan/g9.5` (`7ad398f`, nhánh cha thực sự)

## Lưu ý về cách G9.5 tổ chức nhánh

Cross-merge liên tục giữa bốn luồng, tiếp nối đúng mô hình G9.3/G9.4. Review này tập trung vào commit B thực sự sở hữu: `81b3856` (format 5 opt-in), `60f2ebd` (S1 — EXISTS/IN), `48e54ec` (S2 — scalar), `2b2b0ae` (S3 — CTE), `ff95d5b` (S4 — remap), `8f65a17` (S5 — ngân sách toàn cục), `43c0ed3`/`6b69389` (docs). Commit lõi `e4ff764` (`ScopedPlan` trong `posql-core`) do D viết, review ở `review/g95/d-integration`.

## Code flow phần B sở hữu — bộ phân giải truy vấn lồng/CTE mới

```
TOML format=5 (lab-v5.toml) ──> posql_catalog format 5, digest riêng, kế thừa đúng đồ thị FK v4
    ▼
resolve/scoped.rs (mới, tách hẳn khỏi resolve/relational.rs của G9.4) — đệ quy có ngữ cảnh "Block"
    │  mang theo (nguồn cục bộ, cha tùy chọn, cạnh FK đã xác nhận)
    ▼ condition.rs — EXISTS/NOT EXISTS/IN chỉ chấp nhận bằng chứng FK ở ĐẲNG THỨC TOP-LEVEL của AND
    │  (không AND lồng dưới OR/NOT); EXISTS lồng thêm 1 tầng CHỈ khi cha cũng là EXISTS/NOT EXISTS;
    │  IN subquery chỉ ở tầng gốc; phạm vi tên: alias trong che alias ngoài, tham chiếu ra ngoài
    │  cần đúng alias của cha trực tiếp (không nhảy tầng, không nhìn ngang hàng)
    ▼ emit/scoped.rs — scalar subquery phát SQL trực tiếp dạng (SELECT ...), để PG tự báo
    │  lỗi cardinality 21000 khi >1 hàng — không gateway tự chọn một hàng hay LIMIT 1
    ▼ cte.rs — chuỗi CTE tuyến tính, mỗi định nghĩa dùng đúng một lần ở định nghĩa kế hoặc SELECT gốc
    ▼ ScopedPlan::valid_shape() (posql-core, D viết) — kiểm cây hợp lệ bằng thuật toán preorder-stack
      trước khi B emit bất kỳ SQL nào
```

## Phản hồi trực tiếp rủi ro tôi nêu ở review `plan/g9.5`

Tôi từng cảnh báo: thêm biến thể kế hoạch thứ ba (`scoped`, sau `join`/`relation`) có rủi ro kỹ thuật cao nhất là một nhánh `match` bị bỏ sót khiến một kế hoạch bị xác minh sai mà không lỗi biên dịch. Commit `0548f77` của C (xem `review/g95/c-postgres`) trực tiếp ghi nhận đã đọc `review/plan/g9.5@d7d9263` và bổ sung test hệ thống xác nhận `scoped`/`relation`/`join` loại trừ lẫn nhau, và một "ordinal `Scoped` mồ côi" (output tham chiếu cây đã bị xóa) bị từ chối dù phần phẳng còn lại hợp lệ. Đây là phản hồi cụ thể, đúng trọng tâm, không chỉ nói chung chung.

## Điểm thiết kế đáng khen

1. **Scalar subquery giữ nguyên SQL gốc thay vì tự diễn giải cardinality** — `emit::scalar()` bọc trực tiếp `(SELECT ...)`, dựa vào PostgreSQL phát đúng lỗi chuẩn `21000` khi subquery trả nhiều hơn một hàng. Lựa chọn tối giản và đúng nhất: không có đường nào để gateway tự ý "chọn hàng đầu" hay cắt bớt, tránh một lớp lỗi dữ liệu-sai-im-lặng kinh điển.
2. **Phạm vi tên dùng cơ chế "shadowing quyết định ngay, không thử lại"**: khi một `CompoundIdentifier` có qualifier không khớp nguồn cục bộ, trình phân giải chuyển thẳng sang cha trực tiếp (nếu `parent.key.is_none()` — tức không phải IN/EXISTS có khóa ngoài) và **không bao giờ** thử lại các phạm vi khác — đúng luật ADR 0011 "Nếu alias gần nhất tồn tại nhưng thiếu cột, trả 50001. Không tìm tiếp."
3. **`ScopedPlan::valid_shape()` dùng một mảng `path` như ngăn xếp preorder** để đảm bảo mỗi node con chỉ gắn vào đúng tổ tiên đang "mở" theo thứ tự duyệt — test `child_can_only_link_to_an_open_ancestor_in_preorder` xác nhận một node cố gắn vào một nhánh anh em đã đóng sẽ bị từ chối, một dạng kiểm tra cấu trúc cây khó viết đúng nếu chỉ dùng điều kiện rời rạc.

## Đã chạy kiểm để xác minh

`cargo test -p posql-catalog -p posql-compiler` trên bản ghép `g95/integration`: **14/14** (catalog) và **105/105, 1 ignored** (compiler) pass. Không build độc lập được (phụ thuộc `ScopedPlan` của D và `physical_type`/`decode` của A/C qua cross-merge). `cargo clippy --all-targets -- -D warnings` sạch, `cargo fmt --check` sạch trên bản ghép.

## Kết luận

Phần việc B triển khai đúng và đầy đủ ba cấu trúc mới của G9.5 (EXISTS/NOT EXISTS/IN tương quan, scalar subquery, CTE tuyến tính) theo sát ADR 0011, với kỷ luật tốt về việc không để lộ nguồn gốc hay SQL thô ra ngoài cây đã kiểm. Đã phản hồi đúng rủi ro tôi nêu ở review kế hoạch. Không có vấn đề cần chặn.
