# G9.3 · Hình dạng lệnh của EF Core

**Phạm vi khảo sát** — [Giới hạn review](../g9.3.md#giới-hạn-kế-hoạch-và-review) · [Ca kỳ vọng](cases.json) · [Kiểm khi triển khai](acceptance.md). Ngày 26-12-2026, D dùng .NET SDK 10.0.405, EF Core SQL Server 10.0.6, SqlClient 6.1.8 và [lockfile của lab](../../tests/clients/orm/efcore/packages.lock.json). Tạo `DbCommand` ngoại tuyến cho một mẫu mỗi mã, với cùng kiểu nhưng có thể khác giá trị của ca .01. Không mở socket, không đăng nhập, không thực thi SQL qua gateway. Mục đích là biết provider phát toán tử, tên và kiểu tham số nào trước khi chốt compiler Rust.

Sau khi ghép, [client EF Core](../../tests/clients/orm/efcore/ProductReads.cs) đã thực thi qua TLS. [Ma trận thực chạy](../evidence/g9/b439cd3/g9.3/matrix.json) lưu SQL từ interceptor cùng metadata khai báo và kết quả kiểm hàng. Các lệnh dưới đây vẫn giữ nguyên ở thời điểm khảo sát.

## Cách dựng lại trong ứng dụng thử

Dùng `UseSqlServer()`, ánh xạ `Product` vào `dbo.Products` với tên thuộc tính trùng tên cột logic. Đặt `HasPrecision(12,2)` trên Price, `HasPrecision(3)` trên Updated, `HasMaxLength(16)` trên Tag và `HasMaxLength(80)` trên Label. [Hợp đồng kiểu](../decisions/0009-g93.md#ánh-xạ-bảng-products) ghi kiểu CLR và khả năng NULL. Khởi điểm `Set<Product>().AsNoTracking()`. Dùng biến local được bắt qua lambda cho mọi đối số trong bảng. Mỗi truy vấn gọi `Where`, `OrderBy(p => p.Id)` rồi `Select`. Thứ tự và tên trường đầu ra theo `queries` trong JSON. Gọi `CreateDbCommand()`, đọc `CommandText` và thuộc tính của từng `SqlParameter`. Không lấy chuỗi hiển thị `DECLARE` làm SQLBatch.

| Mã | Điều kiện LINQ, hàm chiếu đặc biệt | Biến đầu vào khảo sát |
|---|---|---|
| R07 | `p.Sku == sku` | `long sku = 9007199254740993` trong khảo sát. Ca .01 của fixture dùng `long.MinValue`, cùng dạng lệnh |
| R08 | `p.Price >= min && p.Active == flag` | `decimal min = 9.99m`, `bool flag = true` |
| R09 | `p.Published >= from && p.Updated < before` | `DateOnly from` ngày 29-02-2024, `DateTime before` ngày 01-01-2025 lúc 00:00:00.123, không múi giờ |
| R10 | `p.ExternalId == guid`, `Effective = p.Tag ?? fallback` | `Guid guid` của sản phẩm 1 và `byte[] fallback` chứa DE AD |
| R11 | `ids.Contains(p.Id) && (p.Tier == tier \|\| p.Active == null)` | `int[] ids = [1, 2, 3]`, `byte tier = 1`. Ba tham số Id riêng, không ghép danh sách thành chuỗi |
| R12 | `p.Id <= n`, `Wide = (long)p.Id`, `Quantity = p.Stock ?? unit`, `State = p.Active == true ? 1 : 0` | `short unit = -1`, `int n = 4` |
| R13 | `p.Label == label` | `string label = "Huế"` |
| R14 | `p.Weight <= max && p.Ratio >= lower` | `float max = 1.25f`, `double lower = 0.5d` |

## Lệnh quan sát

Mỗi khối là một lệnh độc lập. Dòng đầu mô tả tham số theo thứ tự `SqlDbType(Size,Precision,Scale)`. Số 0 có thể là thuộc tính mặc định của client, không phải độ rộng hoặc giá trị truyền TDS đã đo. Khi chạy thật phải lưu thêm khai báo RPC và TYPE_INFO đã ẩn giá trị.

```sql
-- R07 @sku=BigInt(0,0,0)
SELECT [p].[Id], [p].[Sku], [p].[Tier], [p].[Stock], [p].[Active]
FROM [dbo].[Products] AS [p]
WHERE [p].[Sku] = @sku
ORDER BY [p].[Id]
```

```sql
-- R08 @min=Decimal(0,12,2) @flag=Bit(0,0,0)
SELECT [p].[Id], [p].[Price], [p].[Active]
FROM [dbo].[Products] AS [p]
WHERE [p].[Price] >= @min AND [p].[Active] = @flag
ORDER BY [p].[Id]
```

```sql
-- R09 @from=Date(0,0,0) @before=DateTime2(0,0,3)
SELECT [p].[Id], [p].[Published], [p].[Updated]
FROM [dbo].[Products] AS [p]
WHERE [p].[Published] >= @from AND [p].[Updated] < @before
ORDER BY [p].[Id]
```

```sql
-- R10 @fallback=VarBinary(16,0,0) @guid=UniqueIdentifier(0,0,0)
SELECT [p].[Id], [p].[ExternalId], [p].[Tag], COALESCE([p].[Tag], @fallback) AS [Effective]
FROM [dbo].[Products] AS [p]
WHERE [p].[ExternalId] = @guid
ORDER BY [p].[Id]
```

```sql
-- R11 @ids1=Int(0,0,0) @ids2=Int(0,0,0) @ids3=Int(0,0,0) @tier=TinyInt(1,0,0)
SELECT [p].[Id]
FROM [dbo].[Products] AS [p]
WHERE [p].[Id] IN (@ids1, @ids2, @ids3) AND ([p].[Tier] = @tier OR [p].[Active] IS NULL)
ORDER BY [p].[Id]
```

```sql
-- R12 @unit=SmallInt(0,0,0) @n=Int(0,0,0)
SELECT [p].[Id], CAST([p].[Id] AS bigint) AS [Wide], COALESCE([p].[Stock], @unit) AS [Quantity], CASE
    WHEN [p].[Active] = CAST(1 AS bit) THEN 1
    ELSE 0
END AS [State]
FROM [dbo].[Products] AS [p]
WHERE [p].[Id] <= @n
ORDER BY [p].[Id]
```

```sql
-- R13 @label=NVarChar(80,0,0)
SELECT [p].[Id], [p].[Label]
FROM [dbo].[Products] AS [p]
WHERE [p].[Label] = @label
ORDER BY [p].[Id]
```

```sql
-- R14 @max=Real(0,0,0) @lower=Float(0,0,0)
SELECT [p].[Id], [p].[Weight], [p].[Ratio]
FROM [dbo].[Products] AS [p]
WHERE [p].[Weight] <= @max AND [p].[Ratio] >= @lower
ORDER BY [p].[Id]
```

## Giới hạn kết luận

Gọi `ToListAsync()` trên từng biến thể khi nghiệm thu. D đối chiếu lệnh thực thi và cột trả về để phát hiện EF tự tính trong bộ nhớ. Lệnh có thể đổi tên placeholder, số tham số, kiểu, hình dạng danh sách hay phép bù NULL khi thay phiên bản hoặc dữ liệu. Nếu xuất hiện phép mới như OPENJSON, dừng ca đó để phân tích thay vì thay LINQ bằng SQL viết tay. Dapper và Tedious kiểm riêng qua ứng dụng dùng tham số tương đương. Không tính `CreateDbCommand()`, `ToQueryString()` hoặc truy vấn thủ công vào điểm LINQ.
