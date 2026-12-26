<!-- posql-review: source-branch=g94/c-postgres reviewed-commit=2186f6c88f9d8374b251208d6e3a2f3c2e484bdb updated=2026-12-26T20:00:00Z -->
# Review: `g94/c-postgres`

**Commit đã review:** `2186f6c` · **So với:** `plan/g9.4` (`d29c78c`, nhánh cha thực sự)

## Lưu ý về cách G9.4 tổ chức nhánh

Cross-merge liên tục giữa bốn luồng (xem review `g94/b-compiler`). Review này tập trung vào commit C sở hữu (`postgres:` không đánh số thứ tự, file `posql-postgres`): `1d09470`, `661d02d`, `521d408`, `5c45992`, `f5c8b47`, `8eea783`.

## Code flow phần C sở hữu — xác minh độc lập cho bộ phân giải quan hệ mới

```
verify_sources(client, snapshot, rel: &RelationPlan, plan) ── posql-postgres/catalog/relational.rs (mới)
    │  khóa + verify() từng bảng VẬT LÝ duy nhất (dùng HashMap theo table ID, không theo
    │  occurrence — hai occurrence cùng bảng vật lý chỉ verify/khóa một lần)
    │  verify_fk() cho từng cạnh JOIN, đối chiếu lại catalog.joins() + Scope::dependencies
    ▼ Scope::origin() ── với mỗi cột đầu ra:
    │  - Mapped: so khớp occurrence+column_id với MappedColumn thật, nullable =
    │    input.nullable || rel.null_extended(occurrence) — TÁI TẠO ĐỘC LẬP, không tin
    │    những gì compiler (B) tự khai, dùng chính RelationPlan đã xác minh để tính lại
    │  - Computed (aggregate/set): PG không tự gắn nguồn vật lý cho SUM/AVG/MIN/MAX hay
    │    kết quả UNION/EXCEPT — C tính lại (kind, nullable) kỳ vọng từ aggregate_type()/
    │    set_type() dựa trên cột gốc đã xác minh, rồi SO KHỚP với những gì B khai báo
    │    (if (*kind, *nullable) != expected { Err(MISMATCH) })
    ▼ prepared.rs::Key ── mở rộng khóa cache: SQL chuẩn hóa + epoch + OID theo occurrence
      (có lặp) + cạnh JOIN + phía bù NULL + dạng nhóm/set + nguồn từng đầu ra + chữ ký kiểu
```

## Một lớp phòng thủ vượt yêu cầu ADR: tái tạo độc lập thay vì chỉ "đồng thuận"

ADR 0010 chỉ yêu cầu "B và C phải cùng duyệt dạng SQL đích và mô tả thật của PG". Đọc code cho thấy C làm nhiều hơn thế: hàm `aggregate_type()`/`set_type()` trong `catalog/relational.rs` **tính lại từ đầu** kiểu và khả năng NULL kỳ vọng của mỗi phép tổng hợp/tập hợp từ các cột gốc đã verify, hoàn toàn độc lập với những gì B gửi trong `OutputOrigin::Computed`, rồi so khớp hai bên. Nếu B có lỗi tính sai kiểu kết quả của `SUM(decimal(p,s))` (ví dụ quên nâng precision lên 38), C sẽ phát hiện ngay ở bước xác minh trước khi gửi hàng, không chỉ "tin cậy vì cùng một codebase".

## Hai phát hiện/sửa lỗi thật đáng chú ý

1. **`f5c8b47` sửa đúng rủi ro tôi nêu ở review `plan/g9.4`** ("khóa cache mở rộng nhiều chiều, một khóa thiếu một chiều so sánh sẽ là lỗi dùng-lại-sai-statement rất khó phát hiện"): commit thêm test `computed_key_includes_inputs_slots_and_result_shape` lần lượt đột biến từng trường của `OutputOrigin::Computed` (op, kind, nullable, columns, slots) và xác nhận khóa cache phát hiện đúng từng thay đổi — đây chính xác là bài kiểm "không bỏ sót chiều nào" mà tôi đã lo ngại cần có.
2. **`f5c8b47` còn sửa một nhầm lẫn thật**: một truy vấn R06 (JOIN kế thừa từ G9.2/G9.3) biên dịch trên catalog format 4 có thể vô tình để cả `spec.join` (đường cũ) và `spec.relation` (đường mới) cùng khác `None`, hoặc để đường cũ "xuống cấp" một JOIN v4. Test `r06_keeps_legacy_shape_only_before_format_four` xác nhận rõ: trên v3 dùng `join`, trên v4 dùng `relation` với `tables=[10,20]`, và nếu cố gán `join` vào plan v4, `valid_plan()` từ chối ngay — đúng comment "Never downgrade a v4 join to the older two-source path."
3. **Test AVG/SUM với PG thật bao phủ đúng điểm biên tinh vi nhất**: `5c45992`/`pg94.py` kiểm nhóm có đúng 20.000 hàng trung bình ra điểm giữa chính xác ở scale 6 (cả hai dấu, để kiểm quy tắc làm tròn nửa-ra-xa-0), và một ca SUM/AVG trên `NUMERIC(38,2)` phải tràn dù thương số AVG lẽ ra biểu diễn được — đúng bẫy kinh điển "tính AVG bằng chia trước khi kiểm tràn SUM" mà ADR 0010 đã cảnh báo tránh.

## Đã chạy kiểm để xác minh

Không build được `-p posql-postgres` đứng một mình (phụ thuộc `RelationPlan` của D và `compile_catalog_typed` mở rộng của B qua cross-merge). Trên bản ghép `g94/integration`: `cargo test -p posql-postgres --all-features` đạt **34/34** (4 ignored mặc định, cần fixture riêng) — khớp đúng C tự báo cáo ("34 test, 7 ca cần môi trường riêng" khi tính thêm các ca chỉ bật với feature). `cargo clippy -p posql-postgres --all-features --all-targets -- -D warnings` sạch. Phần kiểm với PostgreSQL thật (`catalog_lab/relational.rs`, `pg94.py`) chỉ biên dịch được, không chạy được trong môi trường review này (không có Docker/PG).

## Rủi ro / góp ý

Giống các lượt trước, phần phụ thuộc PostgreSQL thật (CHECK constraint, FK, cache theo PG thật, 9+ kịch bản adversarial) không thể tái chạy trong phiên review này. Không phát hiện vấn đề kỹ thuật mới cần chặn từ việc đọc code.

## Kết luận

Phần việc C tiếp tục đúng vai trò "không tin những gì B khai báo, luôn xác minh lại" — mở rộng từ G9.2/G9.3 sang việc tái tạo độc lập kiểu/NULL của phép tổng hợp và tập hợp, vượt yêu cầu tối thiểu của ADR. Đã sửa đúng rủi ro tôi từng nêu về khóa cache thiếu chiều so sánh, kèm test có hệ thống. Không có vấn đề cần chặn.
