# G9.9 · Luồng A · TDS và phiên Rust

## Giới hạn kế hoạch và review

[A99.1–5](../g9.9.md#giới-hạn-kế-hoạch-và-review) gồm SELECT qua TLS, kiểm kiểu và thứ tự trên dây, khôi phục phiên, A1 và A2 từ review G9.8. Tài liệu mô tả mã tích hợp `4d7da84`. [Kết quả phát triển của A](../streams/a-tds.md#bàn-giao-g99) dùng binary `dev`. D chốt S6 riêng trên cùng SHA sạch. Hoãn PERF-08 và 207 đường. Staging mở 0/11.

## A99.1 · S0 · Chốt giao diện trước khi mở format 9

- `QuerySurface::uses_typed_binds` trong `crates/posql-server/src/config.rs` nhận format 2–9. `main.rs` dùng `tds::decode_catalog_v3` cho 3–9. Giữ đường cũ cho legacy, v1 và v2. Chỉ bật v9 khi chỉ định catalog tương ứng.
- [RPC-99](../../tests/clients/orm/observe99.py) so [40 lệnh EF](commands.jsonl) và truy vấn riêng của Dapper, Tedious với yêu cầu đã giải mã. EF Core và Dapper dùng chung SqlClient. Với `--format8` trên binary mới, mỗi client chạy được 4 ca R63 và nhận 36 lỗi 50001. D đo riêng binary v8 gốc.
- LIFE-99 thử reload v9 sang v8 và mapping hỏng, cả hai giữ epoch 1. Khi công bố v9 hợp lệ, phiên mới thấy cột bổ sung ở epoch 2, phiên cũ đọc hết kết quả đang gửi. D quay lui bằng cặp binary và catalog v8 gốc.

## A99.2 · S1 · R63–R66 · RPC-99 và META-99

[Kiểm codec Rust](../../crates/posql-tds/src/rpc/tests/v3.rs) so byte khai báo, dữ liệu RPC và ROW. [Kiểm phiên Rust](../../crates/posql-server/src/typed_rpc/orm/expressions.rs) phát lại 40 lệnh qua SQLBatch và RPC với NOCOUNT ON/OFF. Executor giả lập cấp hàng đã ghim. So COLMETADATA theo vị trí, kể cả khi rỗng, cùng ROW và token cuối. RPC-99 ghi nhận `RPC_NOMETADATA` theo từng driver.

| Kiểu | Hợp đồng trên dây |
|---|---|
| date | `0x28`, ba byte little-endian, từ 0 đến 3.652.058 ngày kể từ 0001-01-01 |
| datetime2(3) | `0x2a`, scale 3, bốn byte mili giây 0–86.399.999 rồi ba byte ngày. Hai mẫu 122 và 123 ms phải phân biệt được |
| int | `0x38` khi bắt buộc, `0x26` rộng 4 khi nullable. DATEPART và DATEDIFF trả số nguyên có dấu |
| decimal(p,s) | Đầu ra `0x6a`, độ rộng, p, s. Độ rộng dữ liệu gồm một byte dấu và trị tuyệt đối little-endian. Dấu 0 âm, 1 không âm. Nhận `0x6a/0x6c` đúng rộng, riêng `0x6c` của SqlClient có thể rộng 17. Vẫn kiểm p, s và trị tuyệt đối hệ số nhỏ hơn 10^p |
| NULL | Dữ liệu của các kiểu có tiền tố độ dài ở trên dùng dài 0. Phân biệt ngày đầu tiên, số 0 và NULL |

R63 đọc giá gốc. R64 tách năm, tháng, ngày từ Published. R65 chuyển Updated sang date và lọc theo năm. R66 tính chênh lệch ngày lịch. Bốn RPC ngày hỏng bị chặn trước PG. Bốn RPC hợp lệ kế tiếp cùng phiên kiểm đảo thứ tự gửi, giá trị bằng nhau, NULL và dấu của hiệu.

## A99.3 · S2–S3 · Tham số, biểu thức và số chính xác

[Observer Rust](../../crates/posql-server/src/orm_lab/expressions.rs) dưới `catalog-lab` đối chiếu kiểu cột, NULL, hệ số i128 dạng chuỗi và đường đến từng slot từ SELECT hoặc WHERE. R68 đảo thứ tự hai điều kiện giữa EF và hai client còn lại. T99.08 dùng hai slot riêng cho hai hằng `0.0`. [Bộ ứng dụng](../../tests/clients/orm/g99.py) kiểm lại 120 lượt ở `Asia/Ho_Chi_Minh` so với UTC.

- Với `d = decimal(12,2)`, R67 và R72 cộng trừ cho `(13,2)` rộng 9. R72 còn so tổng ở WHERE. R68 và R69 nhân `d × d` cho `(25,4)` rộng 13 vì R69 ép Quantity sang d. T99.04 nhân trực tiếp `int × d` cho `(23,2)` rộng 13.
- R70/R71 trả d cho `COALESCE(Amount,0.0)`, hằng dùng `numeric(1,1)`. PaymentId phân biệt Amount NULL thật với hàng thiếu sau LEFT JOIN.
- R68 loại `Id = 5` ngay ở SQL. Ngoài ma trận, W73 kiểm EF và Dapper với kết quả `99999999999800000000.0001`. Rust kiểm vector byte cố định. [Bộ đọc TLS](../../tests/clients/orm/tedious/life99.mjs) dùng BigInt đọc trực tiếp hệ số `999999999998000000000001`. Tedious 18.6.1 qua Number cho `99999999999800000512.0000`. Khi nâng driver cần đối chiếu lại sai số này.

## A99.4 · S4–S5 · T99, LIFE-99 và A2

Dapper và Tedious mỗi client chạy 8 SQLBatch và 4 RPC [T99](tsql.json). Cộng với 120 lượt ORM, RPC-99 v9 kiểm 144 yêu cầu và 441 hàng. Kiểm phiên Rust giữ đối chứng R61, R62 và T98.02 cả hai chiều sắp xếp cho B2.

| Tầng kiểm | Giới hạn và xử lý |
|---|---|
| Decoder Rust | Tối đa 32 tham số trên đường scalar. Thử trực tiếp thân RPC đúng 128 KiB và thêm một byte. Tầng vận chuyển còn tính ALL_HEADERS |
| Compiler và adapter | B kiểm SQL 8.192 byte, 256 token, 32 slot gồm hằng, 32 cột, 8 khóa sắp xếp, 16 mức sâu và 128 nút. C kiểm 256 phụ thuộc trên plan. Các biên nội bộ được thử riêng bằng Rust |
| Phiên | [Ca từ chối của D](../../tests/clients/orm/compose99.py) yêu cầu 50001, `posql_queries_started_total` không tăng, câu hợp lệ kế tiếp chạy cùng phiên. Khung TDS hỏng đóng phiên |
| Kết quả | [LIFE-99](../../tests/clients/orm/life99.py) thử 1.000/1.001 hàng sau JOIN OrderLines với Products. Dùng lại `life98.boundaries` cho số byte ROW đúng 1 MiB và lệch một byte. Vượt trần trả lỗi muộn 50002, đóng phiên, client phải bỏ cả các hàng đã nhận |

Khi thành công, SQLBatch kết thúc bằng DONE. RPC có DONEINPROC, RETURNSTATUS 0 rồi DONEPROC. NOCOUNT chỉ đổi phần đếm. LIFE-99 còn kiểm timeout chờ khóa, reset, SIGTERM khi đang truyền và hết phiên PG sau từng ca.

**A2.** [`stream.rs::run`](../../crates/posql-server/src/stream.rs) ghi `profile=done_attn flushed=true` khi bật `catalog-lab` và `POSQL_PROFILE=1`, chỉ sau `writer.attention()` ghi và flush thành công. Ghép theo session/request với sự kiện gửi cancel tới PG và kiểm đúng RPC, NOCOUNT. Bộ đọc TLS ghép gói, kiểm metadata và từng ROW trước khi đòi đúng một DONE `0xfd` ở cuối, cờ `0x0020`, command và rowcount bằng 0.

Hai thời điểm hủy (chờ khóa, đang truyền) × SQLBatch/RPC × NOCOUNT ON/OFF cho **8 ACK trên dây mỗi binary**. Bản lab cần 8 sự kiện sau flush, bản thường cần 0. Reset khi chờ và đang truyền không được có ACK. Rust thử riêng ghi dở, thu hồi phiên và lỗi flush. Callback Tedious hay log hủy PG riêng lẻ chưa đủ chứng minh ACK.

## A99.5 · S6 · CI và bàn giao

**A1.** [`gateway.yml`](../../.github/workflows/gateway.yml) thêm job độc lập `rust-all-features` chạy Clippy với cảnh báo thành lỗi, test mọi target và doctest toàn workspace với `--all-features --locked`. Giữ job mặc định, quyền đọc, checkout ghim SHA và `g8.yml`. Job mới chạy khi push main, mở hoặc cập nhật PR và kích hoạt thủ công. Push nhánh g99 và lịch tuần không kích hoạt job này.

D dùng [lệnh chạy lại](../streams/a-tds.md#bàn-giao-g99), đối chiếu SHA và checksum binary cho RPC-99 v8/v9 cùng LIFE-99, kiểm ngoại tuyến bằng `verify(report)`. Báo riêng test cần fixture PG/TLS, kết quả lab, trạng thái GitHub Actions và phần còn mở.
