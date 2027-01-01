# G9.9 · Luồng A · TDS và phiên Rust

## Giới hạn kế hoạch và review

[Kế hoạch G9.9](../g9.9.md#giới-hạn-kế-hoạch-và-review), A99.1–5 và phần bàn giao B/C/D. Mục tiêu là SELECT qua TLS, khả năng khôi phục phiên và hai việc A1/A2 từ review G9.8. Chưa có kết quả G9.9. Hoãn PERF-08 và 207 đường. Staging mở 0/11.

## A99.1 · S0 · Chốt giao diện trước khi mở format 9

- Cùng D đối chiếu [40 lệnh EF](commands.jsonl) với kiểu khai báo, giá trị và thứ tự gửi thực qua TLS. Ghi riêng thành công và lỗi trên v8 gốc cho R63–R72, tổng 120 lượt ORM gồm 40 EF Core, 40 Dapper và 40 Tedious. Hai client .NET dùng chung SqlClient.
- Chốt với B kiểu đầu vào, kiểu kết quả theo vị trí, khả năng NULL, phép ép kiểu thực tế, slot PG và các vị trí dùng mỗi slot. Với C chốt hàng phẳng cùng kiểu từng ô. D giữ đáp án độc lập với compiler.
- Dùng fixture Rust tự dựng để thử codec trước khi ghép B. Chỉ thêm v9 vào `crates/posql-server/src/config.rs::QuerySurface::uses_typed_binds` và nhánh scalar trong `src/main.rs` khi có snapshot và plan của B. Tiếp tục dùng `tds::decode_catalog_v3` cho v3–9. Giữ đường cũ cho legacy, v1 và v2.
- Kiểm khởi động v9 có chủ ý, format lạ, reload cùng format đổi epoch và reload chéo 8↔9 bị từ chối. Kiểm `src/reload.rs::Generation` giữ đúng cặp catalog/backend trong lúc phiên cũ thoát. Không đổi mặc định.

## A99.2 · S1 · R63–R66 · RPC-99 và META-99

Đối chiếu `crates/posql-tds/src/rpc/declaration.rs::declarations` và `rpc/scalar.rs::{data,scalar}` với `src/scalar.rs::{type_info,encode}` và `posql_core::Kind::accepts`. Kiểm cả byte và giá trị, kể cả khi driver trả về đối tượng đã chuẩn hóa.

| Kiểu | Kiểm độc lập trên TDS |
|---|---|
| DateOnly / date | `0x28`, 3 byte little-endian tính ngày từ 0001-01-01. Thử 0, 2024-02-29, 3.652.058. Chặn 3.652.059 |
| datetime2(3) | `0x2a`, scale 3, dài 7, bốn byte mili giây rồi ba byte ngày. Thử 0, 122/123, 86.399.999. Chặn 86.400.000 và scale khác khai báo |
| int | DATEPART(year/month/day), DATEDIFF(day) là số nguyên có dấu. `0x38` khi bắt buộc, `0x26` rộng 4 khi nullable. Kiểm hai chiều qua nửa đêm cách nhau 1 ms và cùng ngày |
| decimal(p,s) | Trả `0x6a` với chiều rộng gồm byte dấu, p, s. Đầu vào `0x6a/0x6c` đúng rộng, ngoại lệ `0x6c` rộng 17 của SqlClient vẫn kiểm p, s và trị tuyệt đối hệ số nhỏ hơn 10^p |
| NULL | Các kiểu có tiền tố độ dài ở trên dùng dài 0. Phân biệt NULL với số 0, ngày đầu tiên và hệ số 0. Từ chối mã dấu ngoài 0/1, dữ liệu thiếu hoặc dài sai |

R63 kiểm giá gốc. R64 kiểm ngày tách từ Published. R65 kiểm CONVERT(date, Updated) và DATEPART ở WHERE. R66 kiểm CAST(Updated AS date) bên trong DATEDIFF. Đối chiếu COLMETADATA theo thứ tự, tên, kiểu và cờ NULL với hợp đồng B, kể cả khi không có ROW. Kiểm `RPC_NOMETADATA` theo đường driver.

## A99.3 · S2–S3 · Tham số, biểu thức và số chính xác

- Mở rộng `crates/posql-server/src/orm_lab.rs::{before_compile,same,matches_wire,matches_pg}` và `Observation::after_compile` dưới `catalog-lab`. Hiện `same` mới so được một số bind int, nvarchar(50) và decimal(12,2). So cả kiểu của NULL, ngày, ticks, scale và hệ số i128 dạng chuỗi nguyên.
- Theo dõi từ khai báo RPC đến slot PG rồi từng vị trí trong projection, predicate và toán hạng trái/phải. Thử đổi thứ tự khai báo, lặp một tham số, hai tham số bằng nhau, đảo vế trừ và DATEDIFF. Đột biến nhãn, kiểu, giá trị hoặc vai trò phải làm bộ so sánh thất bại.
- S2 dùng `d = decimal(12,2)`. R67 kiểm `d + d → (13,2)` rộng 9, R68 kiểm `d × d → (25,4)` rộng 13. So dấu 0 âm, 1 không âm và trị tuyệt đối little-endian, giữ đủ số lẻ. R70 kiểm `COALESCE(Amount,0.0)` trả d, riêng slot hằng có kiểu numeric(1,1).
- S3 kiểm R69 có CAST Quantity từ int sang d trước phép nhân với Price, kết quả (25,4). R71 phân biệt NULL thật ở Payments với hàng thiếu sau LEFT JOIN qua PaymentId, dù Net cùng bằng 0. R72 kiểm `d − d → (13,2)` và tổng ở WHERE trên INNER JOIN OrderLines với Products.
- Cùng D giới hạn bình phương trong ma trận bằng `p.Id <> 5` ngay ở SQL. Kiểm từng hệ số trong miền an toàn của JS và khả năng khôi phục đúng theo scale. So ngày giờ theo trường lịch dưới UTC và UTC+7, giữ mili giây, không tự đổi múi giờ.
- Ngoài ma trận, thử riêng `9999999999.99 × 9999999999.99 = 99999999999800000000.0001`. So hệ số nguyên từ ROW trên dây bằng bộ đọc Rust độc lập với encoder và chuỗi bất biến từ .NET decimal/SqlDecimal. Ghi sai số của Tedious nếu có. `Number.toFixed` không chứng minh độ chính xác vượt 53 bit.
- Giữ B2 từ review G9.8 bằng ca tích hợp R61/R62 và T98.02 hai chiều. Đổi dữ liệu cùng phiên, kiểm COUNT 0 và TOP(1) NULL, hai cột scalar đúng ordinal và kiểu.

## A99.4 · S4–S5 · T99, LIFE-99 và A2

- S4 đối chiếu T99 riêng cho Dapper và Tedious, mỗi client 8 SQLBatch và 4 biến thể RPC, tổng 24 lượt. Kiểm `int × d → (23,2)` rộng 13 khi không có CAST và đối chiếu với R69.
- Tách kiểm giới hạn parser 8.192/8.193 byte, 256/257 token, 32/33 bind, slot và cột khỏi giới hạn RPC 128 KiB. Nếu không cô lập được qua dây thì thử trực tiếp trong Rust. Với lệnh hợp lệ trên dây bị từ chối, đòi 50001, `posql_queries_started_total` không tăng, đọc tiếp cùng phiên. Khung hỏng theo quy tắc đóng phiên hiện hành.
- Kiểm SQLBatch kết thúc DONE, RPC thành công có DONEINPROC, RETURNSTATUS 0 rồi DONEPROC. NOCOUNT ON/OFF chỉ đổi phần đếm. Thử 1.000/1.001 hàng sau JOIN và 1 MiB ±1 byte cùng đúng ngưỡng. Khi vượt trần, hủy toàn bộ kết quả, 50002, không DONE thành công, C xác nhận rollback, đăng nhập lại.
- Giữ `crates/posql-tds/src/response.rs::attention_always_ends_in_a_single_done_attn` và test mất kết nối giữa gói trong `crates/posql-server/src/stream.rs`. Trong `stream.rs::run` thêm dấu xác nhận riêng của bản lab theo session/request **chỉ sau** `writer.attention()` ghi và flush thành công. Đếm riêng lần gửi cancel tới PG.
- Cùng D bổ sung ca cho `tests/clients/orm/life98.py` ở bộ G9.9. Giao cắt chờ khóa và đang gửi hàng với SQLBatch/RPC và hai trạng thái NOCOUNT. Cho từng ca còn nguyên đường ghi, cần đúng một xác nhận phía server và đúng một DONE `0xfd`, cờ `0x0020`, command và rowcount bằng 0 ở cuối thông điệp trên dây.
- Tách gói, ghép lại và đọc đúng biên token độc lập với callback Tedious. Kiểm mất hoặc lặp ACK làm phép thử thất bại. Khi reset, ghi dở, lỗi flush hoặc phiên bị thu hồi trước ACK, kiểm không có xác nhận thành công. Kiểm không còn khóa hoặc transaction rỗi với C.
- Lặp kiểm trên dây bằng Release không gắn observer và mỗi lần thay Tedious. Log hủy PG, `ECANCEL` hoặc `ECONNRESET` riêng lẻ chưa đủ chứng minh DONE_ATTN.

## A99.5 · S6 · CI và bàn giao

**A1** — Ở `278d42c`, `.github/workflows/gateway.yml` kiểm Rust mặc định. `g8.yml` chạy thủ công. Cả hai thiếu `--all-features`. Kết quả lab [G9.8](../g9.8/results.md) không thay cho CI.

Thêm job Rust độc lập trong `gateway.yml` cho các sự kiện ngoài lịch hiện có, giữ job mặc định, checkout ghim SHA, `persist-credentials: false` và `contents: read`. Không thêm workflow review hay trigger mới. Giữ `g8.yml` và tải cũ. Chạy riêng tại S6 vì push nhánh g99 không tự chạy job này.

```sh
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-targets --all-features
cargo test --locked --workspace --doc --all-features
```

Giao D hồ sơ trên cùng SHA sạch, tách binary lab và Release bằng checksum. Chỉ lưu dữ liệu tổng hợp, mã ca, phiên bản driver và số đo cần thiết. Không ghi bí mật, SQL hoặc giá trị ứng dụng vào log.

| Hồ sơ | Điều kiện bàn giao |
|---|---|
| BASE/SNAP | So từng ca S0 với v9, từ chối chéo format, epoch, drain và quay lui bằng binary cùng catalog v8 gốc |
| RPC/META | Lệnh, kiểu, slot, vai trò, metadata và hàng theo ordinal khớp đáp án. Tách ca số rộng, sai khác driver và ca âm khỏi tỷ lệ ORM |
| LIFE | Kết quả từng ca hủy, ACK server và trên dây, token cuối, lỗi, phiên kế tiếp và đối chiếu PG. Dấu xác nhận thiếu hoặc thừa đều phải điều tra |
| REG | Liệt kê test mặc định và đủ feature, test bị bỏ qua cùng lần chạy có fixture, trạng thái CI thực tế và kiểm Release không bật `catalog-lab`. Ghi rõ việc còn mở |
