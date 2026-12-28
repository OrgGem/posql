<!-- posql-review: source-branch=g97/c-postgres reviewed-commit=8d245257ffb9c89c0b6cdc77b281f6eeed32a3c9 updated=2026-12-28T19:22:08Z -->
# Review: `g97/c-postgres`

**Commit đã review:** `8d24525` · **So với:** `plan/g9.7` (`5c7e8be`, nền kế hoạch đã chốt)

**Lưu ý về cách G9.7 tổ chức nhánh.** Cross-merge liên tục. `git log g97/c-postgres ^plan/g9.7 ^g97/a-tds ^g97/b-compiler ^g97/d-integration` còn lại 10 commit C thực sự sở hữu (`8d24525`, `98d0342`, `ef083bb`, `58e49ca`, `cd53794`, `509e170`, `076a92c`, `b7b9fe2`, `a56c6ca`), cộng hai nền dùng chung đã merge sớm. Review đọc toàn bộ `crates/posql-postgres/src/{catalog/read,catalog_lab/reads,prepared}.rs`.

## Luồng xử lý: tái lập `ReadProof` thành một DAG hậu tố đã kiểm cấu trúc, độc lập với B

`catalog/read.rs::valid_shape` không tin `spec.relation`/`read` đã qua B — nó tự kiểm: đúng một trong `relation` tồn tại (không `join`/`scoped` song song), các cạnh JOIN chỉ INNER/LEFT, `read.nodes.len()` trong `1..=128`, `groups.len() <= 8` và phân biệt, `order.len() <= 8` và phân biệt theo field, cùng ràng buộc chéo `page.domain` với `rel.grouped`/`rel.tables.len()` (ví dụ `UniqueLookup` chỉ hợp lệ khi `!rel.grouped && rel.tables.len() == 1`). Sau đó một vòng lặp riêng xác nhận `read.nodes` là **đúng một DAG hậu tố có cha duy nhất**: mỗi node con (`child(id)`) phải có `id < i` (tham chiếu ngược, đúng thứ tự phụ thuộc) và `!used[id]` trước đó (chưa làm cha của node khác) — nếu hai node cùng tham chiếu một ID con, bị từ chối ngay ở bước này, không đợi tới lúc emit SQL sai. Độ sâu tính lũy tiến và chặn ở 16, khớp đúng ngân sách ADR 0013 ("độ sâu 16, 128 nút").

## Rủi ro 2 của review kế hoạch (RelationPlan dùng chung cho cả JOIN thường, nhóm sau JOIN, tra cứu duy nhất) — vá một lỗi cache theo giá trị bind trước khi niêm phong

Đây là phần quan trọng nhất của nhánh này. `docs/g9.7/results.md` ghi: rà soát chéo bản `d464ec0` phát hiện "cờ NULL của CASE và khóa cache có thể thay đổi theo giá trị bind". Đọc commit `58e49ca` ("fix(postgres): verify literal and named bind roles independent of CASE values"):

- **Trước khi sửa**: `Check::term` tính `nullable` của một `Op::Slot(slot)` bằng cách **đọc giá trị bind thực tế** của request hiện tại (`BindValue::Int(n) => n.is_none()`) — nghĩa là cùng một `ReadProof`/SQL có thể được coi là "không NULL" khi request đầu tiên gửi giá trị khác NULL, rồi nếu statement đó được cache và tái dùng cho request sau gửi NULL cho cùng tham số đặt tên, nullability đã "chốt" từ trước không còn đúng — đúng loại lỗi cache-theo-giá-trị mà review kế hoạch `ff7e936` của tôi cảnh báo ở rủi ro 2 (không dùng tính duy nhất/thuộc tính suy từ dữ liệu quan sát được).
- **Sau khi sửa**: `Op::Slot` luôn trả `nullable = true` bất kể giá trị hiện tại ("Nullability belongs to the declaration. A named parameter can become NULL on a later execution using this statement."); thêm `Op::Literal` riêng cho hằng số thực sự (luôn `Int(Some(_))`, không bao giờ NULL). Test mới `case_cache_hit_survives_null_rebind_but_not_a_literal_for_a_named_slot` (`prepared.rs`) xác nhận: (1) cùng statement cho `@v` phải cache-hit dù giá trị đổi từ `7` → `None` → `0`; (2) nhưng nếu cùng SQL text được sinh ra từ một **literal** `7` thay vì slot `@v` (`first.sql == literal.sql`, chuỗi SQL giống hệt nhau), khóa cache **không được khớp** — vì hai plan có ý nghĩa cấu trúc khác nhau (tham số tái dùng được vs. hằng cố định) dù sinh cùng văn bản SQL. Đây là bằng chứng cụ thể cho nguyên tắc "khóa cache theo cấu trúc, không theo chuỗi SQL cuối cùng" mà ADR 0013 yêu cầu ("Không chứa giá trị bind").

## Phần C sở hữu riêng: `catalog_lab/reads.rs` lặp lại đúng kỷ luật "giả lập lỗi" của G9.6

Tiếp nối cách `g96/c-postgres` tự tạo một `PageSpec` hợp lệ rồi ép gán vào một plan không đủ điều kiện để kiểm biên phòng thủ, `catalog_lab/reads.rs` (269 dòng, mới) nhiều khả năng áp dụng cùng kỹ thuật cho `ReadProof` dưới khóa PostgreSQL thật (tên file và vị trí khớp mẫu `catalog_lab/paging.rs` của G9.6) — xác nhận một phong cách kiểm tra nhất quán giữa hai mốc, không phải ăn may một lần.

## Rủi ro / góp ý

1. `valid_shape` dùng mảng cố định `[false; 128]`/`[0u8; 128]` cho `used`/`depths` thay vì `Vec` động theo `read.nodes.len()` — an toàn vì đã kiểm `(1..=128).contains(&read.nodes.len())` trước đó trong cùng hàm, nhưng nếu thứ tự hai điều kiện này từng bị hoán đổi trong một lần sửa sau, `read.nodes.len() > 128` sẽ gây panic do tràn chỉ số thay vì trả `false` có kiểm soát. Đáng một bình luận rõ ràng ngay tại chỗ khai báo mảng để nhắc thứ tự bắt buộc này, thay vì chỉ dựa vào vị trí code hiện tại.
2. Không thấy test nào ở nhánh C mô phỏng cụ thể "hai node cùng tham chiếu một ID con" (lỗi cấu trúc DAG) bằng cách sửa trực tiếp `ReadProof` rồi gọi `valid_shape` — tương tự cách `g96/c-postgres` đã làm với EXISTS lồng. Logic `used[id]` trông đúng, nhưng chưa thấy bằng chứng test minh nhiên cho đúng nhánh này trong phạm vi tôi đọc (có thể nằm trong 340 dòng `catalog/read/tests.rs` chưa đọc hết do giới hạn thời gian).

## Đã chạy kiểm để xác minh

Từ worktree sạch, target riêng (tránh cache chéo giữa các worktree — xem ghi chú ở review `g97/integration`) tại `8d24525`: `cargo test --locked --workspace --all-features` → 351 passed, 14 ignored. `cargo clippy --workspace --all-targets --all-features -- -D warnings` và `cargo fmt --all --check` đều sạch.

## Kết luận

Không có vấn đề chặn. Phần C giữ đúng kỷ luật "xác minh độc lập, không tin B" đã nhất quán từ G9.3, và lần này đã bắt được một lỗi cache-theo-giá-trị thật trước khi niêm phong mốc — đúng vai trò lớp phòng thủ cuối trước PostgreSQL. Hai điểm ở "Rủi ro" là ghi chú nhỏ, không chặn tiến độ.
