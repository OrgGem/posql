# G9.10 · Luồng A · Danh sách số nguyên qua TDS

## Giới hạn kế hoạch và review

[Phạm vi G9.10](../g9.10.md#giới-hạn-kế-hoạch-và-review) · [Hai bước REG-99 còn mở](regression.md). Hợp đồng đã ghép từ `g910/a-tds` từ nền G9.9 `ed4d537`. A giữ giao thức Rust, phiên đọc và quan sát trong lab. B quyết định các dạng AST được phép, C kiểm miền giá trị và kiểu PG, D giữ lệnh và đáp án độc lập. Không thêm TVP, kiểu JSON trên dây, PLP cho tham số dữ liệu hoặc quyền ghi.

## Đối chiếu tại S6

[RPC](../evidence/g9/fa4b6f2/g9.10/rpc910.json) ghi 116 yêu cầu khớp về lệnh, tham số và kết quả, [LIFE](../evidence/g9/fa4b6f2/g9.10/life910.json) kiểm cả ACK trên dây và flush tại writer. [Probe Tedious](width.py) quan sát 4.000 đơn vị UTF-16 đi qua NVARCHAR(4000) và 4.001 đi qua NVARCHAR(MAX) mà không bị cắt. Trường hợp PLP trả 50001 trước executor. Lần gọi hợp lệ tiếp theo giữ cùng PID và trả dữ liệu mới. Phân biệt với [lỗi EF trước khi gửi](acceptance.md#tiền-kiểm-và-s0).

## Hợp đồng RPC

1. Mở format 10 trong [`uses_typed_binds`](../../crates/posql-server/src/config.rs) và nhánh scalar của [`requests`](../../crates/posql-server/src/main.rs) cùng lúc với catalog của B. Dùng `decode_catalog_v3` như format 3–9. Giữ v1, v2 và các profile tĩnh. Vẫn chỉ một SQLBatch hoặc một RPC `sp_executesql` cho mỗi yêu cầu. Giữ preamble Tedious và NOCOUNT hiện có.
2. Ghim lệnh thực của EF Core, Dapper qua SqlClient và Tedious độc lập. Ghi cả số phần tử gốc, số tên khai báo, số giá trị thực gửi và số slot PG. [R43](../g9.7/commands.jsonl) đã có trường hợp EF đệm từ 12 lên 20 tham số. So danh sách sau đệm kể cả số lặp. Không tự bỏ phần tử, tách nhiều lệnh hay đổi cách truyền sau khi bị từ chối.
3. [Bộ giải mã](../../crates/posql-tds/src/rpc.rs) ghép tên đối số với khai báo không phân biệt hoa thường, cho phép đảo thứ tự gửi. Chỉ nhận input. Đối chiếu riêng thứ tự khai báo, thứ tự trên dây và vị trí trong cây của B. Dùng hai tên khác nhau cùng giá trị, nhiều lần dùng một tên và một lần đảo hai giá trị khác nhau để thử bộ kiểm.

| Đầu vào | Điều kiện tại decoder Rust | Kiểm tiếp theo |
|---|---|---|
| `int` | INT4 `0x38` có bốn byte little-endian hoặc INTN `0x26` rộng 4, độ dài dữ liệu 4 hoặc 0 cho NULL | Thử hai biên i32, 0, NULL. Giữ nguyên phần bù NULL do ORM sinh. So riêng SQL `NOT IN` chứa NULL với LINQ phủ định `Contains` |
| `nvarchar(n)` | `0xe7`, n từ 1 đến 4.000 đơn vị UTF-16. Maximum trên dây là số byte chẵn từ 2 đến 8.000. Bỏ qua 5 byte collation khi xử lý dữ liệu. Dài thực phải vừa cả n và maximum, hai giới hạn không nhất thiết bằng nhau. Dài dữ liệu `0xffff` là SQL NULL | Với chế độ JSON, ghim đúng kiểu provider gửi, kể cả `nvarchar(4000)`. Tách SQL NULL, chuỗi rỗng, `[]`, `[null]` và `[0]`. A chuyển nguyên bind đã kiểm kiểu cho B. Kiểm đúng dạng AST đã ghim cho `OPENJSON` với cột `int` và đường dẫn `$` |

R73–75 kiểm lệnh EF mở rộng thành tham số riêng. R76–80 kiểm chế độ JSON theo lệnh provider thực tế. Với một mảng JSON thử 0, 1, 256 và 257 phần tử, chỉ gồm int32 hoặc JSON null. Tính cả phần tử lặp và null. Một mảng 257 số 0 vẫn vừa khung RPC, phải bị chặn ở tầng kiểm danh sách. Thử riêng chuỗi vượt 4.000 đơn vị để phát hiện driver đổi sang `nvarchar(max)` hoặc cắt dữ liệu. Không tính trường hợp driver chưa gửi được lệnh vào nhóm thành công.

Các quy tắc [khai báo](../../crates/posql-tds/src/rpc/declaration.rs) và [dữ liệu](../../crates/posql-tds/src/rpc/scalar.rs) vẫn độc lập. Chỉ hai đối số văn bản chứa SQL và khai báo có thể dùng PLP như trước. Thử riêng khai báo `nvarchar(max)`, maximum PLP trên tham số dữ liệu, UTF-16 lỗi, NUL, độ dài lẻ, giá trị quá giới hạn và tên lặp.

## Phân biệt tầng từ chối

| Điểm kiểm | Ca sát biên | Tiêu chí |
|---|---|---|
| [Khung TDS](../../crates/posql-tds/src/transport.rs) | Payload ghép tối đa 128 KiB gồm 22 byte ALL_HEADERS, tối đa 256 gói, mỗi gói đến 4.096 byte kể cả header 8 byte | Thử tách tại giữa mã UTF-16 và qua nhiều gói. Quá trần hoặc framing sai thì đóng phiên. Trần thân RPC 128 KiB chỉ chạm trực tiếp trong unit test |
| RPC đã nhận đủ khung | 32 và 33 khai báo dữ liệu theo giới hạn typed (không tính hai đối số hệ thống), chuỗi khai báo 8.192 byte và hơn một byte, sai TYPE_INFO dù dữ liệu NULL | Khi decoder từ chối, trả 50001, `queries_started_total` không tăng. Đọc tốt ngay sau đó trên cùng phiên. Chạy nhóm riêng vì chưa có sự kiện `orm_wire` |
| Đã giải mã | 32 slot và thêm một hằng tạo slot thứ 33. Kiểm giới hạn danh sách và ngân sách toàn câu tách biệt. Thử JSON đúng kiểu TDS nhưng ngoài miền cho phép | B từ chối trước executor với 50001. Có `orm_wire`, `orm_plan` ghi `compiled=false` khi bật quan sát. Không ghi nhận lỗi xảy ra ở driver như một phản hồi TDS |

## Kiểm chứng và bàn giao

- Mở rộng [quan sát Rust](../../crates/posql-server/src/orm_lab.rs) sau cờ `catalog-lab`. So giá trị thật với fixture trong bộ nhớ, không log SQL, tên tham số hoặc payload. Chạy tuần tự theo ID để phát hiện thiếu hoặc lặp sự kiện. Tách các ca bị decoder chặn khỏi dãy so khớp của compiler. D kiểm cùng câu trên Release mặc định.
- Phát lại RPC với tùy chọn 0 và `RPC_NOMETADATA`, SQLBatch cho câu không bind. Kiểm COLMETADATA mới kể cả khi không có hàng, từng ordinal, nullability và số lần xuất hiện mỗi khóa sau JOIN. Giữ DONE cho SQLBatch, DONEINPROC, RETURNSTATUS 0 rồi DONEPROC cho RPC thành công. Thử NOCOUNT cả hai trạng thái và lỗi 50001 kết thúc bằng DONE hoặc DONEPROC có cờ lỗi.
- Giữ [kiểm vòng đời](../g9.9/tds.md) trên truy vấn danh sách. So ACK thực với sự kiện sau flush khi hủy lúc chờ khóa và đang truyền. Kiểm ngắt kết nối, 1.000/1.001 hàng, 1 MiB và lệch một byte, lỗi muộn 50002, reload cùng format và bác reload chéo 9/10. Kiểm quay lui bằng cặp Release và catalog v9 đã ghim.
- A giao B/C/D bảng đối chiếu theo client và mã ca, số bind, loại lỗi, trạng thái cuối, số phiên còn lại, SHA của hai binary và kết quả riêng của job Rust đủ feature. A phối hợp D phân tích phiên G7 và chi phí ghi TDS theo [kế hoạch hồi quy](regression.md). Giữ PERF-08 và 207 đường hoãn, staging mở 0/11.
