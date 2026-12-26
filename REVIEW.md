<!-- posql-review: source-branch=g93/c-postgres reviewed-commit=bb9747b59a96ce0db83cd501c1012f19d69d473d updated=2026-12-26T14:30:00Z -->
# Review: `g93/c-postgres`

**Commit đã review:** `bb9747b` · **So với:** `plan/g9.3` (`ef93624`, nhánh cha thực sự)

## Lưu ý về cách G9.3 tổ chức nhánh — khác G9.2

Bốn luồng G9.3 cross-merge lẫn nhau liên tục trong suốt quá trình phát triển (khác G9.2, nơi chỉ có một commit nền rồi tách biệt hoàn toàn). Diff đầy đủ với `plan/g9.3` chứa cả các commit nền của D (`2d7ba6d` kiểu `TypeSpec`, `3d98282` fixture PG) và của B (`bbc7d83`, `99e98eb`, `99df4fe` — catalog/compiler mà C cần để biên dịch). Review này tập trung vào các commit C thực sự sở hữu: `ee93b21`, `553ce04`, `605abac`, `b71de08`, `bb9747b`.

## Code flow phần C sở hữu

```
begin_locked(client, snapshot, plan, ...)
    │  LOCK TABLE ONLY ... (đã có từ G9.2) rồi, với format 3 và đúng 1 bảng
    │  có tham số: "SET LOCAL plan_cache_mode = force_generic_plan" (bb9747b, xem dưới)
    ▼
verify() mỗi bảng ── mở rộng CHECK (crates/posql-postgres/src/catalog.rs):
    │  với cột cần miền vật lý hẹp hơn PG cho phép (tinyint→int2+CHECK 0..255,
    │  decimal/real/float cần loại ±Infinity, date/datetime2 cần giới hạn năm
    │  1..9999, varbinary/nvarchar(n) cần CHECK độ dài), đối chiếu
    │  pg_get_expr(conbin,...) CHUẨN HÓA với mẫu domains.rs, ghim đúng
    │  current_setting('server_version_num') = 170012, và loại trừ mọi
    │  pg_depend khác ngoài đúng attnum của cột — không chỉ nhìn tên constraint
    ▼
outputs()/check_types() ── với OutputOrigin::Computed, đối chiếu OID/typmod PG
    │  thực trả về với kind/nullable mà B tính toán; chấp nhận typmod -1 CHỈ
    │  khi phép tính là CASE/COALESCE/ISNULL (PG có thể làm mất typmod ở các
    │  phép này một cách hợp lệ, không phải lỗi)
    ▼
codec/numeric.rs ── encode/decode PG NUMERIC nhị phân (nhóm cơ số 10.000),
    │  round-trip kiểm toàn bộ p∈[1,38], s∈[0,p]; domains.rs cấp CHECK mẫu
    ▼
553ce04 ── kiểm server_encoding = UTF8 một lần lúc MỞ KẾT NỐI qua ParameterStatus,
             không còn lặp lại mỗi bảng trong vòng verify() (xem bên dưới)
```

## Một phát hiện PostgreSQL thật, không phải lỗi logic của gateway

`bb9747b` ("defer folding of unselected format 3 conditional arms until execution") sửa một hành vi của **PostgreSQL chính nó**, không phải lỗi trong compiler hay adapter: khi PG lập "custom plan" cho một câu lệnh đã PREPARE với tham số cụ thể, nó có thể **tính trước (constant-fold) nhánh ELSE của CASE ngay ở bước lập kế hoạch**, dù nhánh đó không được chọn lúc thực thi — ví dụ `CASE WHEN Id>0 THEN 1 ELSE 2147483647+1 END` báo tràn `integer` dù hàng thực tế luôn rơi vào nhánh `THEN`. Bản sửa thêm `SET LOCAL plan_cache_mode = force_generic_plan` vào đúng batch khóa bảng, chỉ khi format 3 + đọc một bảng (không JOIN) + còn tham số/hằng đã bind — ép PG dùng generic plan, không fold hằng theo giá trị tham số cụ thể. Test đi kèm (`catalog_lab/typed.rs::expressions`) xác nhận cả ba hướng: nhánh bị bỏ qua không còn lỗi (CASE, COALESCE, ISNULL), nhánh *được chọn* vẫn báo tràn đúng như kỳ vọng, và `plan_cache_mode` khôi phục về `auto` sau giao dịch dù thành công hay rollback. Đây là một lớp kiến thức PostgreSQL khá tinh vi (constant folding ở custom plan) mà nhiều hệ thống viết SQL động dễ bỏ sót; ghi chú để lại trong code và docs khá rõ ràng để người sau không gỡ bỏ nhầm.

## Phản hồi trực tiếp phát hiện từ review G9.2 trước

Review `g92/c-postgres` (`353a2b4`) từng nêu: kiểm `current_setting('server_encoding') = 'UTF8'` chạy lặp lại trong vòng lặp `verify()` theo từng bảng dù đây là thuộc tính toàn server, hơi dư thừa về câu lệnh (không sai, nhưng không cần). `553ce04` đã chuyển kiểm này sang **lúc mở kết nối, qua `ParameterStatus` của giao thức PG wire** (`backend.rs`) — đúng một lần mỗi kết nối, áp dụng cho cả format 2 và 3, có ca kiểm riêng xác nhận LATIN1 bị từ chối cả ở probe lẫn lúc mở phiên mới, và không đổi hành vi format 1. Đây là phản hồi trực tiếp, đúng trọng tâm góp ý trước.

## Đã chạy kiểm để xác minh

Không thể `cargo check -p posql-postgres` đứng một mình (phụ thuộc `TypeSpec`/`BindValue::Typed` từ D và `compile_catalog_typed` mở rộng từ B). Trên bản ghép `g93/integration`: `cargo test -p posql-postgres` đạt **28/28** (4 ignored, cần fixture PG riêng) — khớp đúng số C tự báo cáo ("28 test Rust thường của crate"). `cargo clippy -p posql-postgres --features catalog-lab --all-targets -- -D warnings` sạch, và `cargo test -p posql-postgres --features catalog-lab --lib --no-run` biên dịch thành công (test thật cần Docker/PostgreSQL 17.12 thật — không chạy được trong môi trường review này, bao gồm cả `pg93.py` và kịch bản 9 ca adversarial PG-93).

## Rủi ro / góp ý

1. Mẫu CHECK trong `domains.rs` ghim cứng `server_version_num = 170012` — đây là lựa chọn có chủ đích (`pg_get_expr` có thể đổi cách in biểu thức giữa các phiên bản PG), được ghi chú rõ trong code, nhưng có nghĩa là nâng cấp PostgreSQL production sau này **bắt buộc** phải cập nhật các mẫu này trước, nếu không mọi cột mới (tinyint, decimal, date...) sẽ bị từ chối hoàn toàn (fail-closed, đúng thiết kế, nhưng cần nhớ khi vận hành thật).
2. Phần kiểm với PostgreSQL thật (CHECK constraint đối chiếu văn bản, codec NUMERIC qua wire thật, 9 kịch bản PG-93 adversarial) chỉ được xác minh là **biên dịch được** trong phiên review này, không chạy được do thiếu Docker/PG — như đã ghi nhận ở review G9.2 trước.

## Kết luận

Phần việc C tiếp tục đúng tinh thần "không tin những gì B/D khai báo, luôn xác minh lại trực tiếp trên PG" — mở rộng từ xác minh schema/FK (G9.2) sang xác minh miền giá trị bằng CHECK constraint đối chiếu văn bản chuẩn hóa, và một phát hiện PostgreSQL thật (constant-fold nhánh CASE không được chọn) được xử lý đúng mức, có test hồi quy. Đã phản hồi đúng góp ý review trước. Không có vấn đề cần chặn từ việc đọc code; phần phụ thuộc PostgreSQL thật chưa thể tái xác minh trong môi trường này.
