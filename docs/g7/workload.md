# G7 · Mẫu truy vấn và kết quả mong đợi

**Đặc tả kiểm thử trong lab tại `519a6cc`.** [Kế hoạch](../g7.md) dùng một client Microsoft.Data.SqlClient 6.1.8, database `Sales`, SQL Authentication, TDS 7.4, TLS xác minh chứng chỉ, `Pooling=false` và MARS tắt. Các ví dụ chạy trên `POSQL_SQL_PROFILE=sales-v2`. Với cấu hình mặc định, toàn bộ lệnh mới phải bị từ chối như G6. Mỗi khối T-SQL là một yêu cầu riêng.

## S · Câu lệnh phiên

D gửi tường minh từng lệnh sau qua SQLBatch trong [Sales.cs](../../tests/clients/dotnet/Sales.cs). Ghi riêng những lệnh thực sự do driver tự gửi nếu có. Không suy diễn chuỗi này là hành vi mặc định của mọi driver.

| Mẫu | T-SQL | Kỳ vọng |
|---|---|---|
| S1 | `SELECT @@VERSION AS [Version]` | Một cột Version, một hàng `PoSQL TDS 7.4` |
| S2 | `SELECT DB_NAME() AS [DatabaseName]` | Một cột DatabaseName, một hàng `Sales` |
| S3 | `SET NOCOUNT ON` | Bật cờ của phiên, một DONE, không result set |
| S4 | `SET NOCOUNT OFF` | Tắt cờ của phiên, một DONE, không result set |

S1 và S2 có thể bỏ cả cụm AS, tên cột khi đó là chuỗi rỗng. Hai giá trị là `nvarchar(50) NOT NULL` theo hợp đồng lab, không quảng bá phiên bản SQL Server. Chỉ nhận đúng chuỗi token của từng mẫu, không phân biệt hoa thường ASCII, chấp nhận khoảng trắng và tối đa một dấu chấm phẩy cuối. Cấm comment ở lệnh phiên, chuỗi nối, bí danh khác, FROM, đối số DB_NAME, RPC hoặc tham số. Không chuyển lệnh lạ xuống PostgreSQL.

**Chuỗi kiểm tra.** Mở hai kết nối X và Y. X chạy S1 và S2 một lần, gửi S3 hai lần, đọc J1, gửi một lệnh SET sai, đọc K1, chạy S4 và đọc lại J1. Y đọc J1 giữa lúc X bật cờ. X bật lại bằng S3 rồi đóng kết nối. Mở Z và đọc J1 để xác minh trạng thái mặc định. Y và Z luôn bắt đầu OFF. D xác minh dữ liệu, A xác minh byte DONE, C đối chiếu số lần thực thi. Các lệnh S không tạo truy vấn PG sau đăng nhập. X vẫn ON sau lỗi 50001.

## F · Dữ liệu nhỏ

C dùng [g7_pg.py](../../tests/g7_pg.py) chuẩn bị bảng trong **PostgreSQL 17 tạm** qua kết nối quản trị riêng. D giữ danh sách kỳ vọng độc lập trong client. Giữ nguyên schema [Customers của G6](../g6/workload.md), thêm hàng 4. Các cột Id của hai bảng là khóa chính đơn. Không cần ràng buộc khóa ngoại trong lab để thử cả đơn chưa có khách hàng.

| dbo.Customers.Id | Name | SortKey |
|---:|---|---:|
| 1 | NULL | NULL |
| 2 | Huế | 2 |
| 3 | Đà Nẵng | 1 |
| 4 | customer-4 | 4 |

| dbo.Orders.Id | CustomerId | Paid |
|---:|---:|---|
| 10 | 1 | true |
| 20 | 2 | false |
| 25 | 2 | NULL |
| 40 | 3 | true |
| 50 | 99 | false |
| 60 | 1 | NULL |

Ánh xạ Orders chỉ gồm `public.orders(order_id int4 PRIMARY KEY, customer_id int4 NOT NULL, is_paid boolean NULL)`. Hai cột CustomerId và Paid lần lượt ánh xạ tới customer_id và is_paid. PG dùng `ONLY` cho cả hai bảng. Role gateway được cấp SELECT, không cấp quyền ghi.

## J · Đọc đơn hàng

**J1 · Trang đầu.** Tên và thứ tự trường đầu ra là một phần của mẫu. Chỉ dùng phép nối INNER JOIN và các bí danh c, o như dưới đây. Mốc là khóa **đơn hàng**. Nếu dùng mã khách hàng, đơn 25 có thể bị bỏ qua sau đơn 20.

```sql
SELECT TOP (@take) o.Id AS OrderId, c.Id AS CustomerId, c.Name AS Name,
       ISNULL(c.SortKey, 0) AS RankKey, o.Paid AS Paid
FROM dbo.Customers AS c
INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId
ORDER BY o.Id ASC
```

**J2 · Trang sau.** Gửi RPC `sp_executesql` khai báo hai tham số int theo thứ tự `@after, @take` để kiểm tra binder. Không dùng giá trị canh gác ở trang đầu vì khóa có thể bằng INT_MIN.

```sql
SELECT TOP (@take) o.Id AS OrderId, c.Id AS CustomerId, c.Name AS Name,
       ISNULL(c.SortKey, 0) AS RankKey, o.Paid AS Paid
FROM dbo.Customers AS c
INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId
WHERE o.Id > @after
ORDER BY o.Id ASC
```

Cho phép thay `@take` bằng hằng int từ 0 đến 1.000 trong J1 hoặc J2. Đối chiếu riêng SQLBatch J1 với `TOP (2)`. Khi có tham số, dùng RPC, giữ kiểu int và kiểm tra lại mỗi lần. J2 hằng chỉ bind `@after` tại vị trí 1. Giữ thứ tự ASC tường minh. Không nhận cột tự chọn, khóa sắp khác hay điều kiện tùy ý. Giữ quy tắc tên ASCII không phân biệt hoa thường, cho phép dấu ngoặc vuông trên định danh bảng, cột và bí danh, sinh nhãn chuẩn như bảng dưới.

| Trang khi take = 2 | OrderId | CustomerId | Name | RankKey | Paid |
|---:|---:|---:|---|---:|---|
| 1 | 10 | 1 | NULL | 0 | true |
| 1 | 20 | 2 | Huế | 2 | false |
| 2 | 25 | 2 | Huế | 2 | NULL |
| 2 | 40 | 3 | Đà Nẵng | 1 | true |
| 3 | 60 | 1 | NULL | 0 | NULL |

Trang 4 với `@after=60` trả đúng schema và không có hàng. Khách 4 và đơn 50 vắng mặt. J2 với `@after=NULL` cũng rỗng. TOP 0 kiểm tra schema, không dùng làm cỡ trong vòng lặp. Chỉ lưu OrderId sau khi đóng reader thành công, không cộng 1 vào khóa. Nếu có lỗi, bỏ toàn bộ trang dở, không tự thử lại.

**SQL PG tham chiếu J2.** J1 bỏ WHERE. Cả hai đều bind TOP trước, kể cả khi gửi ngược tên qua RPC. D dùng SQL viết riêng để đối chiếu thay vì lấy SQL từ plan của B.

```sql
SELECT o.order_id AS "OrderId", c.customer_id AS "CustomerId",
       c.customer_name AS "Name", COALESCE(c.sort_key, 0) AS "RankKey",
       o.is_paid AS "Paid"
FROM ONLY public.customers AS c
INNER JOIN ONLY public.orders AS o ON c.customer_id = o.customer_id
WHERE o.order_id > $2::integer
ORDER BY o.order_id ASC NULLS FIRST LIMIT $1::integer
```

## K · Đếm hàng khớp

**K1** là SQLBatch dưới đây. **K2** thêm đúng `WHERE o.Id > @after` và dùng RPC int. Không có TOP, GROUP BY, ORDER BY hay cột thứ hai. Chỉ đếm các cặp khớp trên cùng phép nối.

```sql
SELECT COUNT(*) AS Total
FROM dbo.Customers AS c
INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId
```

```sql
SELECT count(*)::integer AS "Total"
FROM ONLY public.customers AS c
INNER JOIN ONLY public.orders AS o ON c.customer_id = o.customer_id
WHERE o.order_id > $1::integer
```

K1 bỏ WHERE ở PG, trả 5. K2 lần lượt trả 3, 0, 0 với mốc 20, 60, NULL. Mỗi lần trả đúng **một hàng**, kể cả khi giá trị bằng 0. Cột Total mang metadata int nullable theo quy ước COUNT của lab, giá trị thực luôn có mặt khi thành công. Nếu số đếm vượt 2.147.483.647, phép ép int4 phải báo lỗi và đóng phiên theo 50002. Kiểm tra biên bằng phép ép kiểu độc lập trên PG và lỗi executor giả lập. Không cần tạo hàng tỷ bản ghi. Không hứa tái hiện mọi tổ hợp ANSI_WARNINGS và ARITHABORT của SQL Server.

## Hợp đồng kiểu dữ liệu

| Cột | T-SQL và SqlClient | PostgreSQL | Điều cần kiểm tra |
|---|---|---|---|
| OrderId, CustomerId | int NOT NULL · Int32 | int4 | Khóa âm, trùng CustomerId, biên int32 |
| Name | nvarchar(50) NULL · String | varchar(50) | Giữ NULL, Unicode, trần 50 đơn vị UTF-16 |
| RankKey | int NOT NULL · Int32 | int4 | Chỉ nhận ISNULL trên c.SortKey với hằng 0, không thay giá trị khác NULL |
| Paid | bit NULL · Boolean | bool | BITN 0x68, tối đa 1 byte. Độ dài 0 là NULL, độ dài 1 theo sau 00 hoặc 01 |
| Total | int NULL · Int32 | int4 sau ép kiểu | Đếm sau JOIN, không cắt kết quả ở 1.000 bản ghi nguồn |

## L · Dữ liệu đo và các biến thể

- L dùng Customers 1–2.501 theo G6. Tạo 2.501 đơn có Id i từ 1 đến 2.501, CustomerId bằng `1 + ((i - 1) / 2)` với phép chia nguyên, Paid lần lượt true, false, NULL lặp lại từ Id 1. Thêm đơn 2.502 trỏ tới khách 9.999 không tồn tại. K1 trả 2.501. Không dùng dữ liệu L cho các phép đo G6 cũ.
- Với L ổn định, cỡ 256 cho 9 trang đầy, 197 hàng, rồi 0 hàng. Cỡ 1.000 cho 1.000, 1.000, 501 rồi 0. D so từng ô với công thức trên cùng tên và SortKey do [G6](../g6/workload.md) quy định. K1 là truy vấn riêng, không mặc định K1 và J1 thấy cùng ảnh chụp khi dữ liệu thay đổi.
- Thử riêng bảng Orders rỗng, không khớp, đúng 256, 1.001 hàng, khóa thưa gồm INT_MIN và INT_MAX, khách có ba đơn qua hai trang, SortKey âm và bằng 0. Sau trang đầu của F, đổi tên khách 2, thêm đơn 21 của khách 2 với Paid bằng true và xóa đơn 40 trong một giao dịch khác. Khi commit xong, J2 sau 20 với cỡ 2 phải thấy 21 và 25, cả hai thuộc khách 2 với tên mới. K1 vẫn bằng 5. Khôi phục F trước ca sau.
- Thử khách có tên gồm 25 và 26 ký tự ngoài BMP, đặt trường hợp vượt trần ở hàng thứ hai. D kiểm tra lỗi giữa trang không cập nhật mốc. C ghi trạng thái sau khi dọn phiên. Xem [ma trận](acceptance.md) và [cách đo](benchmark.md).
