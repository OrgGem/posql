# G8.1 · Giới hạn số hàng PostgreSQL trả về

**V2 · LIMIT-81 · Đề xuất CHG-007, v0.7.1.** [Luồng B](../streams/b-compiler.md) phụ trách SQL, [C](postgres.md) kiểm chi phí PostgreSQL và D đối chiếu phản hồi qua SqlClient. Đây là điều kiện cho [G8.1](../g8.1.md). [Đặc tả G8](../g8/order-by.md) và kết quả trên `b5d0933` giữ nguyên.

## B81.1 · Một trần và một hàng để phát hiện vượt trần

D đặt `posql_core::MAX_ROWS: usize = 1_000` trong [miền dùng chung](../../crates/posql-core/src/lib.rs). C dùng lại hằng tại [`forward_rows`](../../crates/posql-postgres/src/lib.rs). B dẫn xuất `MAX_PAGE_SIZE` kiểu `i32` và giá trị lớn hơn một hàng, kiểm ở lúc biên dịch rằng cả hai nằm trong miền int của SQL. Câu lấy thêm một hàng cho phép phân biệt kết quả vừa đúng 1.000 với kết quả bị cắt. Hàng thứ 1.001 không được đưa vào kênh trả cho client.

Với `Source::Customers` trong cả `customers-v1` và `sales-v2`, thêm `LIMIT 1001` khi thiếu TOP hoặc hạ TOP hằng lớn hơn 1.000 về giới hạn này sau khi xác thực. TOP 1.001 đã sinh đúng SQL. Đây là ngoại lệ duy nhất với yêu cầu giữ nguyên SQL của ORD-08. Trần chỉ áp dụng cho **đầu ra** của truy vấn. Lọc hoặc sắp theo SortKey có thể vẫn quét cả bảng.

## B81.2 · Ma trận trước khi sửa compiler

Trong bảng, mẫu Customers có dạng `SELECT … Id, Name FROM dbo.Customers …`. Cột giữa ghi phần cuối sau `FROM ONLY public.customers`. Mỗi ca cần so **toàn bộ** chuỗi SQL, nguồn, phiên bản ánh xạ, bind, tên cột, kiểu và cờ nullable. Chạy SQLBatch cho mẫu không tham số và RPC cho mẫu có tham số bằng cả hai hồ sơ. Đối chiếu `classify` với `compile` cho cùng mẫu Customers.

| Đầu vào hoặc biến thể | SQL G8.1 dự kiến hoặc quyết định | Bind PG hoặc điều kiện |
|---|---|---|
| Thiếu TOP, không ORDER BY | `LIMIT 1001` | Không bind, không thêm khóa |
| Thiếu TOP, `ORDER BY Id` | `ORDER BY customer_id ASC LIMIT 1001` | Cả Id và Name giữ metadata |
| Thiếu TOP, `ORDER BY SortKey` | `ORDER BY sort_key ASC NULLS FIRST LIMIT 1001` | Giữ NULL đứng đầu, cho phép khóa trùng |
| Thiếu TOP, `WHERE Id > @lo ORDER BY SortKey DESC, Id` | `WHERE customer_id > $1::integer ORDER BY sort_key DESC NULLS LAST, customer_id ASC LIMIT 1001` | `[7]` với `@lo=7`, thử thêm NULL |
| TOP hằng 0, 1, 256, 999, 1.000 kèm `ORDER BY Id DESC` | `ORDER BY customer_id DESC LIMIT n` | Thay n bằng chính số nguyên đầu vào |
| `TOP 1001`, `TOP (1002)`, `TOP 2147483647` kèm `ORDER BY Id` | `ORDER BY customer_id ASC LIMIT 1001` | Kiểm cả hai dạng có và không có ngoặc |
| TOP hằng lớn kèm `ORDER BY SortKey, Id DESC` | `ORDER BY sort_key ASC NULLS FIRST, customer_id DESC LIMIT 1001` | Id vẫn là khóa phân xử |
| TOP hằng thiếu Id, vượt int, biểu thức, PERCENT, WITH TIES | Từ chối trước executor | 50001 với yêu cầu hợp lệ ở tầng TDS |
| `TOP (@take)`, `WHERE Id > @last ORDER BY Id` | `WHERE customer_id > $2::integer ORDER BY customer_id ASC LIMIT $1::integer` | `[1000, 256]` dù client gửi `@last=256` trước `@take=1000` |
| `TOP (@take)` bằng NULL, âm, 1.001 hoặc ORDER BY có khóa phụ | Từ chối trước executor | Không tự giảm giá trị bind |

Giữ các ca bí danh trùng tên khóa, chứa dấu nháy hoặc chuỗi `LIMIT 1001`, bind lặp khác hoa thường, mốc NULL và cỡ thay đổi trên phiên đã chuẩn bị câu lệnh. [SELECT không bảng](../../crates/posql-compiler/src/tests.rs) giữ nguyên, kể cả `SELECT 1 AS [Value]`. [Sales](../g7/workload.md) giữ J1/J2, K1/K2 và S1–S4, gồm từ chối TOP hằng quá 1.000 ở J. Kiểm lại toàn bộ 22 ca REJ-06 và 24 ca REJ-07.

## B81.3 · Điểm sửa và điều kiện dừng

1. Trong [`plan` và `order_and_limit`](../../crates/posql-compiler/src/lib.rs), giữ `Binder::top` và phân giải ORDER BY trước khi quyết định giá trị LIMIT phát ra. Khi có TOP tường minh, kiểm Id và ràng buộc khóa của TOP tham số như hiện tại. Chỉ xét trường hợp thiếu TOP khi `select.from` có bảng Customers đã được xác thực. Không thay chuỗi trên SQL đã sinh. Giữ riêng [`sales::plan`](../../crates/posql-compiler/src/sales.rs).
2. Tách SQL mẫu gốc trong test `workload_read_preserves_explicit_and_unbounded_shapes` khỏi hậu tố LIMIT kỳ vọng. Tránh ghép hai LIMIT khi so TOP hằng. So từng mẫu với G8. Mọi khác biệt ngoài hai nhánh V2 nêu trên đều dừng ghép.
3. A/C/D kiểm [`PageChecks`](../../tests/clients/dotnet/PageChecks.cs) trên dữ liệu hợp lệ từ 0 đến đúng 1.000 hàng và vượt trần. Kết quả vừa trần phải hoàn tất. Câu thiếu TOP hoặc TOP lớn thực sự có hơn 1.000 hàng phải báo 50002 sau 1.000 hàng, đóng phiên, giữ mốc trang trước và dọn PG. Giữ đường lỗi sớm nếu sai quyền, kiểu, dữ liệu hoặc vượt ngân sách byte. Chỉ so từng vị trí khi thứ tự xác định. Với SortKey trùng, kiểm thứ tự nhóm, quy tắc NULL và dữ liệu hợp lệ trong nhóm.

## B81.4 · Tách giới hạn hàng khỏi PERF-08

| Nhóm | Mẫu cần khóa | Dấu hiệu cần điều tra |
|---|---|---|
| Customers 1.000, 1 phiên, cặp 2 | [RPC đầu và sau](../g6/workload.md) có TOP tham số, 4 RPC mỗi lượt | SQL và vị trí bind của G8.1 phải trùng G8. Kiểm thời gian compile từng mẫu, số lần chuẩn bị và dùng lại cùng C |
| Sales 256, 1 phiên cặp 3 và 10 phiên cặp 1 | K1 rồi J1/J2 trên L, 12 lệnh mỗi lượt | K1 giữ phép đếm, J giữ LIMIT tham số. So riêng từng mẫu, cả trang rỗng và thời gian đến hàng đầu |
| REG-08, bộ ba 27 đường | [Client](../../tests/clients/dotnet/Load.cs) luân phiên `SELECT 1 AS [Value]` và `SELECT [Id], [Name] FROM dbo.Customers ORDER BY [Id]` trên 256 hàng | Ở 9 đường ứng viên chỉ câu Customers nhận LIMIT mới. Giữ G5 và [đối chứng trực tiếp](../../crates/posql-postgres/examples/pg_load.rs) theo lịch gốc, ghi băm riêng từng phía |

**PROOF-81.** B giao D danh sách mã mẫu và SHA-256 của từng `QueryPlan.sql` theo byte UTF-8 nguyên gốc. C ghi riêng băm SQL trực tiếp, kể cả khoảng trắng. D đối chiếu cùng SHA binary, phiên bản công cụ và số thứ tự bind. Chỉ dùng mẫu tổng hợp. Không lưu nội dung client hay giá trị bind trong log.

Nếu SQL của PERF-08 giống G8, không gán cải thiện cho LIMIT-81. Khi cần cô lập chi phí compiler, D so hai bản chỉ khác phần B trên cùng dữ liệu, kết nối, cấu hình log và công cụ. Giữ các lượt chẩn đoán, kể cả đo thời gian từng công đoạn, ngoài [lịch chấm 207 đường](performance.md). Chỉ kết luận theo [tiêu chí nghiệm thu](acceptance.md) trên một ứng viên sạch.
