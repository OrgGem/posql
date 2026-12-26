<!-- posql-review: source-branch=g92/a-tds reviewed-commit=7e3a8826672a0bc9980db12b4e285ffcaa955faf updated=2026-12-26T11:30:00Z -->
# Review: `g92/a-tds`

**Commit đã review:** `7e3a882` · **So với:** `plan/g9.2` (`6c91e36`, nhánh cha thực sự — bốn luồng G9.2 đều tách từ SHA kế hoạch đã chốt, không phải `main`)

## Phạm vi thay đổi

Hai commit: `4997017` (dùng chung cả bốn luồng — định nghĩa `BindValue`, `CatalogPlan`, `OutputOrigin`, `CatalogJoin` trong `posql-core` và catalog lab `format = 2` mới) và `7e3a882` (phần riêng của luồng A). Luồng A chỉ sửa `posql-tds` và `posql-server`, đúng như sổ phân công nêu. Vì `posql-server` còn gọi `posql_compiler::compile_catalog_typed` và các phương thức `CatalogSnapshot::format()/epoch()/reload()` — thuộc luồng B — nên **bản thân nhánh này không tự build độc lập** (`cargo check -p posql-server` báo thiếu hàm). Đây là hệ quả tất yếu của mô hình 4 luồng song song tách từ cùng một SHA kế hoạch, không phải lỗi của A: `posql-tds` (crate A thực sự sở hữu) build và test sạch một mình.

## Code flow

```
TDS RPC (sp_executesql, nvarchar(n) declare) ──> posql-tds::rpc::decode_catalog_typed()
        │  kiểm TYPE_INFO (2..8000 byte chẵn) khớp khai báo (1..4000 đơn vị UTF-16),
        │  phân biệt NULL (0xffff) / rỗng (0) / UTF-16 không hợp lệ / surrogate lệch cặp
        ▼
posql_core::BindValue::{Int, NVarChar} ──> posql-server::main.rs (chọn nhánh theo format())
        │
        ▼ (SessionCommand hoặc Command::Query, định tuyến qua Generation đã pin)
posql-server::reload::Generation  ← công bố bởi SIGHUP sau khi PG COMMIT xác minh (luồng B/C)
        │  epoch tăng 1 mỗi lần đổi digest; phiên đang mở giữ Generation cũ tới khi
        │  hoàn tất lệnh trong POSQL_DRAIN_SECONDS hoặc bị hủy khi quá hạn
        ▼
posql-tds::response — BIT bắt buộc giờ phát 0x32 (1 byte), BITN 0x68 giữ cho cột nullable
```

**Tính năng mới cụ thể của luồng A:**

1. **RPC có kiểu cho `nvarchar(n)`** (`rpc.rs`): `declarations()` giờ phân biệt `Declared::Int`/`Declared::NVarChar(units)`, giới hạn 32 bind cho catalog-typed thay vì `MAX_PARAMETERS` cũ. Hàm `data()` đọc đúng cấu trúc TYPE_INFO của NVARCHAR có giới hạn (COLLATION 5 byte bị bỏ qua có chủ đích — "never reused for comparison policy", đúng với thiết kế R04 ở luồng B dùng `COLLATE "C"` cố định phía PG chứ không tin collation client gửi lên).
2. **Vòng đời phiên theo epoch** (`reload.rs`, mới hoàn toàn, 287 dòng): `Generation` bọc `(surface, backend)` bất biến cùng một kênh `watch` ghi "thời điểm hết hạn" đúng một lần (`retire()` dùng `send_if_modified` nên lần retire đầu tiên luôn thắng — quan trọng để không dời hạn khi có nhiều lần SIGHUP dồn dập). `Active::finish()` chỉ publish generation mới sau khi tham số `candidate` (được xác minh ở luồng B+C) đã COMMIT; nếu digest không đổi thì giữ epoch, tăng counter "unchanged" thay vì "published" — tránh rút phiên không cần thiết khi file catalog bị ghi lại y hệt.
3. **Nối epoch vào toàn bộ vòng đời yêu cầu**: `requests()` giờ `tokio::select!` song song giữa đọc khung TDS tiếp theo và `pinned.retired()`; `login.rs::open_session` cũng chèn `select!` giữa gửi LOGINACK và retirement để không bao giờ "ACK một nửa gói rồi mới đóng" hay để lại phiên đã nhận LOGINACK trên generation đã retired. `stream.rs::run()` thêm biến `retired` để phân biệt "hủy do hết hạn generation" (không gắn ATTENTION token) với "hủy do client ngắt/do protocol lỗi" (vẫn gắn ATTENTION khi còn kịp).
4. **BIT bắt buộc đổi mã dây**: trước đây mọi `Kind::Bit` đều phát `BITN` (0x68, có byte độ dài) kể cả khi `nullable = false`; giờ cột bit non-nullable phát đúng `BIT` (0x32, không byte độ dài). Đây chính là bản sửa cho lỗi R06.01 mà `docs/g9.2/results.md` của nhánh ghép mô tả (SqlClient/Dapper đọc lệch offset ở cột `Active` không-null khi JOIN).

## Đã chạy kiểm để xác minh tài liệu, không chỉ đọc diff

`docs/streams/a-tds.md` ghi "42 test TDS" và "48 test server" — đã chạy `cargo test -p posql-tds` trên đúng `7e3a882`: **42/42 pass**, khớp số liệu. `cargo clippy -p posql-tds --all-targets -- -D warnings` sạch. Không chạy được `-p posql-server` đứng một mình vì thiếu API từ B (giải thích ở trên); con số "48 test server" đã được xác minh riêng ở review `g92/integration` trên bản ghép `addb279`, nơi toàn bộ workspace build được.

## Điểm đáng chú ý (không chặn)

- `Generation::local_reply()` dùng `tokio::select! { biased; _ = self.expired() => ... }` — nhánh "đã hết hạn" luôn được ưu tiên xét trước khi so khớp cả hai nhánh đều sẵn sàng (do `biased`). Thiết kế đúng: khi generation đã retired, không nên cố gửi thêm token cục bộ dù I/O ghi đã sẵn sàng — nhưng cũng đồng nghĩa nếu client đọc chậm và generation retire đúng lúc ghi xong, phần phản hồi cuối có thể bị bỏ dở (test `retiring_partial_packet_cancels_on_deadline_without_appending_done` xác nhận đây là hành vi cố ý, không phải race).
- `reload_enabled()` trong `config.rs` chỉ cho phép `POSQL_CATALOG_RELOAD=1` khi `cfg!(unix)` **và** catalog format 2 — đúng với ADR 0008 (không mở SIGHUP ý ngoài trên Unix, không có endpoint quản trị qua TDS). Test `reload_is_opt_in_and_only_valid_for_format_two_on_unix` kiểm cả trường hợp giá trị lạ (`"yes"`) bị từ chối tường minh thay vì coi là falsy.

## Kết luận

Phần việc của luồng A triển khai đúng theo cam kết ở kế hoạch đã review (`plan/g9.2`): RPC có kiểu, BIT metadata đúng dây, và cơ chế nạp lại/rút phiên theo epoch được thiết kế cẩn thận (một lần publish, một lần retire, không phát lại lệnh). Không phát hiện vấn đề cần chặn. Vì nhánh phụ thuộc chéo vào B/C để build hoàn chỉnh, đánh giá tích hợp đầy đủ (bao gồm 48 test server) nằm ở review `g92/integration`.
