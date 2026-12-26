<!-- posql-review: source-branch=g93/a-tds reviewed-commit=487577179ea991a67cd5ca9d664e7f501625cad6 updated=2026-12-26T14:30:00Z -->
# Review: `g93/a-tds`

**Commit đã review:** `4875771` · **So với:** `plan/g9.3` (`ef93624`, nhánh cha thực sự)

## Lưu ý về cách G9.3 tổ chức nhánh — khác G9.2

G9.3 cross-merge liên tục giữa bốn luồng trong suốt quá trình (khác G9.2 vốn chỉ có một commit nền rồi tách biệt hoàn toàn). Diff đầy đủ với `plan/g9.3` gồm cả commit nền của D (`2d7ba6d` kiểu `TypeSpec`, `3d98282` fixture) và của B (`99e98eb`, `0f41b35`) mà A cần để build. Review này tập trung vào các commit A thực sự sở hữu: `7d200ba` (chính), `8b696b2`, `c124994`, `6752f59`, `4d09496`.

## Code flow phần A sở hữu

```
sp_executesql declare (vd. "@p decimal(12,2)") ──> rpc/declaration.rs::parse_type()
    │  phân biệt dấu phẩy nội bộ của decimal(p,s)/numeric(p,s) với dấu ngăn tham số,
    │  giới hạn 8.192 byte văn bản khai báo và 32 tham số cho format 3, bảng tra cứu
    │  tường minh từng kiểu (không suy luận, không regex lỏng)
    ▼
rpc/scalar.rs::decode() ── đọc TYPE_INFO + payload theo đúng layout TDS 7.4:
    │  DECIMALN/NUMERICN (5/9/13/17 byte theo ngưỡng 9/19/28/38 chữ số, có dấu),
    │  DATETIME2 (3/4/5 byte phần giờ theo scale 0-2/3-4/5-6 cộng 3 byte ngày),
    │  GUID (hoán vị byte tự nghịch đảo, áp đúng 1 lần mỗi lượt qua dây),
    │  VARBINARY (phân biệt 0 byte với NULL 0xFFFF)
    ▼
posql_core::BindValue::Typed(TypedValue) ── chuyển cho B (compiler) định danh và suy kiểu
    ▼ (đường về) OutputOrigin → scalar.rs::encode() + type_info() ── COLMETADATA và ROW
      đúng token cố định/biến đổi theo nullable (vd. Kind::Bit non-null dùng 0x32 1 byte,
      nullable dùng 0x68 có byte độ dài — kế thừa đúng từ sửa lỗi BITN/BIT của G9.2)
    ▼
posql-server: c124994 ── SET NOCOUNT ON/OFF dạng SQLBatch đơn, chỉ nhận trên format 3,
      trạng thái theo từng kết nối, không ảnh hưởng RPC/catalog khác
```

## Tính năng mới cụ thể

1. **Codec kiểu vô hướng đầy đủ cho 10 kiểu mới** (`scalar.rs`, `rpc/scalar.rs`): TinyInt/SmallInt/BigInt dùng đúng token cố định TDS 7.4 (`0x30/0x34/0x38/0x7f`) hoặc biến đổi (`0x26`) khi nullable; Decimal/DateTime2 tính đúng số byte theo precision/scale; GUID áp hoán vị mixed-endian đúng một lần; VarBinary phân biệt rỗng và NULL bằng độ dài `0` so với `0xFFFF`.
2. **Grammar khai báo RPC định hình lại rõ ràng theo `Profile` (Legacy/Catalog1/Catalog2/Catalog3)** — giữ nguyên hành vi cũ cho format 1-2 (chỉ `int`/`nvarchar(n)` như một token, không khoảng trắng với Catalog2), chỉ mở bảng kiểu đầy đủ (`bit`, `tinyint`...`float`) khi `Catalog3`, tránh thay đổi ngầm hành vi các format cũ.
3. **`SET NOCOUNT ON/OFF`** là tính năng nhỏ nhưng thực tế: một số ORM/driver gửi lệnh này như một batch độc lập trước khi gửi truy vấn thật; A93.4 nhận diện đúng một batch T-SQL dạng này và xử lý như lệnh phiên, không cần đi qua compiler.

## Đã chạy kiểm để xác minh

`docs/streams/a-tds.md` tự báo cáo "51 test TDS, 50 test server" (`cargo test -p posql-tds -p posql-server --all-targets --features catalog-lab`). Đã xác minh độc lập trên bản ghép `g93/integration`: `cargo test -p posql-tds` đạt **51/51**, `cargo test -p posql-server` đạt **50/50 (3 ignored)** — khớp chính xác. Không build được `-p posql-server` đứng một mình trên nhánh `g93/a-tds` riêng lẻ (thiếu `compile_catalog_typed`/`CatalogSnapshot` mở rộng của B, và `BindValue::Typed`/`TypeSpec` nếu D chưa merge) — đúng hệ quả của mô hình phát triển liên tục cross-merge, không phải lỗi A. `cargo clippy -p posql-tds -p posql-server --all-targets --features catalog-lab -- -D warnings` sạch trên bản ghép.

## Điểm đáng chú ý

- Tài liệu bàn giao của A ghi nhận đã đọc review `g92/a-tds` (`8394ead`) trước đó và xác nhận hai điểm tôi từng nêu (ưu tiên hết hạn trong `local_reply`, nạp lại tự chọn) "đã có kiểm tra cho format 3" — tức các bất biến về vòng đời phiên/epoch từ G9.2 được giữ nguyên và mở rộng kiểm cho format 3, không bị nới lỏng khi thêm kiểu mới.
- `guid()` trong `scalar.rs` là một hoán vị tự nghịch đảo (ghi chú rõ "apply exactly once per wire boundary") — thiết kế đúng cho một hàm cần áp dụng đối xứng ở cả hướng encode và decode, nhưng cũng là loại lỗi dễ mắc nếu ai đó vô tình gọi hai lần (sẽ quay lại giá trị gốc một cách âm thầm thay vì báo lỗi) — không phát hiện chỗ nào gọi sai trong code hiện tại, chỉ là điểm cần cẩn trọng khi mở rộng.

## Kết luận

Phần việc A mở rộng codec TDS đúng 10 kiểu mới của G9.3 theo đúng bảng biểu diễn trong ADR 0009, giữ nguyên tương thích format 1-2, và tiếp tục siết đúng các bất biến về vòng đời phiên đã thiết lập ở G9.2. Không có vấn đề cần chặn.
