# G9.4 · 12 lệnh do EF Core sinh trên sáu bảng

**Phạm vi khảo sát** — [Giới hạn kế hoạch và review](../g9.4.md#giới-hạn-kế-hoạch-và-review) · [Dữ liệu và kỳ vọng](cases.json). Ngày 26-12-2026, D dùng `CreateDbCommand()` với 48 bộ đối số trong `cases.json` cho R15–R26 ngoài tiến trình gateway. Mỗi nhóm giữ cùng SQL và kiểu tham số ở cả bốn lần tạo lệnh. Cả 48 lệnh có đúng một tham số `@n` kiểu int, giá trị khớp từng ca, kể cả khi tên trùng ở hai nhánh tập hợp. Không mở kết nối, không gửi TDS, không dịch sang PostgreSQL. Sau khảo sát, nhóm đã chạy lại LINQ qua TDS trên [bản ghép Rust](results.md). Phần chạy trong gateway vẫn viết bằng Rust.

## Điểm bàn giao cho bốn luồng

| Nhóm | Quan sát từ EF Core SQL Server 10.0.6 | Việc phải kiểm khi triển khai |
|---|---|---|
| R15–R18 | R15 dùng bốn bảng. R17 có ba INNER JOIN rồi hai LEFT JOIN. R18 ghép Orders với chính nó | B giữ riêng mỗi lần xuất hiện của bảng. A kiểm cờ NULL cho cột bắt buộc ở phía có thể thiếu, kể cả trước hàng đầu tiên. C xác minh đủ nguồn vật lý. D so cả số lần lặp mỗi dòng hàng khi có nhiều thanh toán |
| R19 | Provider thêm `COALESCE(SUM(Quantity), 0)` và `COALESCE(SUM(LineTotal), 0.0)` | B phải nhận cả hai dạng, giữ kiểu số chính xác và không đưa 0.0 qua float. A/C kiểm kiểu, scale, tràn và NULL. Khi không có nhóm, D phải nhận tập rỗng dù truy vấn có COALESCE |
| R20–R21 | COUNT(*) lặp ở SELECT và HAVING. R21 dùng AVG trên decimal có thể NULL và sắp theo khóa nhóm cũng có thể NULL | B giữ HAVING sau khi nhóm. Với OrderId tăng dần, cần NULL đứng trước. C kiểm trường hợp nhóm có hàng nhưng Amount đều NULL. A và D so kiểu, scale và dữ liệu kể cả khi không có hàng |
| R22–R26 | DISTINCT và bốn phép tập hợp đều không có ORDER BY. Nhánh thứ hai dùng `AS [PreviousOrderId]`. Cả hai nhánh dùng cùng `@n` | A kiểm đúng một tham số và nhãn từ nhánh đầu. B giữ phạm vi tên riêng, dùng lại slot của `@n`. C kiểm cả hai nguồn. D so đa tập, giữ lần lặp của UNION ALL và kiểm quy tắc loại trùng với NULL |

## Lệnh đã quan sát ngoại tuyến

Mỗi khối dưới đây đại diện cho bốn biến thể cùng hình dạng của một DbCommand. Dòng chú thích ghi mã ca và `SqlDbType(Size,Precision,Scale)` đọc từ `SqlParameter` trước thực thi. Với Int, các số 0 là thuộc tính mặc định của driver. Bề rộng token TDS phải được đo riêng trên dây. Không đưa chú thích này vào lệnh gửi đến gateway.

```sql
-- R15 @n=Int(0,0,0)
SELECT [o].[Id] AS [OrderId], [o0].[LineNo], [c].[Id] AS [CustomerId], [p].[Id] AS [ProductId], [p].[Sku], [o0].[LineTotal]
FROM [dbo].[Orders] AS [o]
INNER JOIN [dbo].[Customers] AS [c] ON [o].[CustomerId] = [c].[Id]
INNER JOIN [dbo].[OrderLines] AS [o0] ON [o].[Id] = [o0].[OrderId]
INNER JOIN [dbo].[Products] AS [p] ON [o0].[ProductId] = [p].[Id]
WHERE [o].[Id] <= @n
ORDER BY [o].[Id], [o0].[LineNo]
```

```sql
-- R16 @n=Int(0,0,0)
SELECT [c].[Id] AS [CustomerId], [o].[Id] AS [OrderId]
FROM [dbo].[Customers] AS [c]
LEFT JOIN [dbo].[Orders] AS [o] ON [c].[Id] = [o].[CustomerId]
WHERE [c].[Id] <= @n
ORDER BY [c].[Id], [o].[Id]
```

```sql
-- R17 @n=Int(0,0,0)
SELECT [o].[Id] AS [OrderId], [o0].[LineNo], [p].[Id] AS [ProductId], [r].[Id] AS [RegionId], [p0].[Id] AS [PaymentId], [p0].[Amount]
FROM [dbo].[Orders] AS [o]
INNER JOIN [dbo].[Customers] AS [c] ON [o].[CustomerId] = [c].[Id]
INNER JOIN [dbo].[OrderLines] AS [o0] ON [o].[Id] = [o0].[OrderId]
INNER JOIN [dbo].[Products] AS [p] ON [o0].[ProductId] = [p].[Id]
LEFT JOIN [dbo].[Regions] AS [r] ON [c].[RegionId] = [r].[Id]
LEFT JOIN [dbo].[Payments] AS [p0] ON [o].[Id] = [p0].[OrderId]
WHERE [o].[Id] <= @n
ORDER BY [o].[Id], [o0].[LineNo], [p0].[Id]
```

```sql
-- R18 @n=Int(0,0,0)
SELECT [o].[Id] AS [OrderId], [o0].[Id] AS [PriorId]
FROM [dbo].[Orders] AS [o]
LEFT JOIN [dbo].[Orders] AS [o0] ON [o].[PreviousOrderId] = [o0].[Id]
WHERE [o].[Id] <= @n
ORDER BY [o].[Id]
```

```sql
-- R19 @n=Int(0,0,0)
SELECT [o].[OrderId], COALESCE(SUM([o].[Quantity]), 0) AS [Units], COALESCE(SUM([o].[LineTotal]), 0.0) AS [Total], MIN([o].[Quantity]) AS [Low], MAX([o].[Quantity]) AS [High]
FROM [dbo].[OrderLines] AS [o]
WHERE [o].[OrderId] <= @n
GROUP BY [o].[OrderId]
ORDER BY [o].[OrderId]
```

```sql
-- R20 @n=Int(0,0,0)
SELECT [o].[CustomerId], COUNT(*) AS [Orders]
FROM [dbo].[Orders] AS [o]
GROUP BY [o].[CustomerId]
HAVING COUNT(*) >= @n
ORDER BY [o].[CustomerId]
```

```sql
-- R21 @n=Int(0,0,0)
SELECT [p].[OrderId], AVG([p].[Amount]) AS [Mean]
FROM [dbo].[Payments] AS [p]
WHERE [p].[Id] <= @n
GROUP BY [p].[OrderId]
ORDER BY [p].[OrderId]
```

```sql
-- R22 @n=Int(0,0,0)
SELECT DISTINCT [c].[RegionId]
FROM [dbo].[Customers] AS [c]
WHERE [c].[Id] <= @n
```

```sql
-- R23 @n=Int(0,0,0)
SELECT [o].[PreviousOrderId]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n
UNION
SELECT [p].[OrderId] AS [PreviousOrderId]
FROM [dbo].[Payments] AS [p]
WHERE [p].[Id] <= @n
```

```sql
-- R24 @n=Int(0,0,0)
SELECT [o].[PreviousOrderId]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n
UNION ALL
SELECT [p].[OrderId] AS [PreviousOrderId]
FROM [dbo].[Payments] AS [p]
WHERE [p].[Id] <= @n
```

```sql
-- R25 @n=Int(0,0,0)
SELECT [o].[PreviousOrderId]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n
EXCEPT
SELECT [p].[OrderId] AS [PreviousOrderId]
FROM [dbo].[Payments] AS [p]
WHERE [p].[Id] <= @n
```

```sql
-- R26 @n=Int(0,0,0)
SELECT [o].[PreviousOrderId]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n
INTERSECT
SELECT [p].[OrderId] AS [PreviousOrderId]
FROM [dbo].[Payments] AS [p]
WHERE [p].[Id] <= @n
```

## Tái hiện độc lập

Dùng .NET SDK 10.0.405, Microsoft.Data.SqlClient 6.1.8 và [lockfile của lab](../../tests/clients/orm/efcore/packages.lock.json). Đoạn C# dưới đây chỉ dành cho ứng dụng thử ngoại tuyến. Mô hình chiếu các cột cần dùng, giữ đúng thứ tự khóa chính OrderLines và khai báo tiền tệ `decimal(12,2)`. Các phép JOIN được viết rõ để không cần cấu hình navigation hoặc tạo schema. Lambda giữ tham chiếu đến biến `n`. Trước mỗi lần gọi `CreateDbCommand()`, vòng lặp gán đúng giá trị của ca .01 đến .04 và đối chiếu tham số thực tế do EF tạo.

Từ gốc repo, tạo thư mục tạm và sao chép tệp dự án, lockfile và dữ liệu chuẩn. Lệnh restore dùng cache NuGet đã nạp đủ gói, không cần nguồn mạng.

```bash
set -euo pipefail
probe=$(mktemp -d)
cp tests/clients/orm/efcore/{PoSQL.Orm.csproj,packages.lock.json} "$probe/"
cp docs/g9.4/cases.json "$probe/"
cd "$probe"
mkdir empty-cache
dotnet restore --locked-mode --source "$probe/empty-cache" -p:NuGetAudit=false
```

Lưu nguyên khối sau vào `Program.cs` trong thư mục vừa tạo.

```csharp
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;
using System.Text.Json;

using var cases = JsonDocument.Parse(File.ReadAllText("cases.json"));
int n = 0;
void Observe<T>(int number, IQueryable<T> source)
{
    string? first = null;
    for (int i = 1; i <= 4; i++) {
        string id = $"R{number}.{i:00}";
        var row = cases.RootElement.GetProperty("cases").EnumerateArray()
            .Single(r => r.GetProperty("id").GetString() == id);
        n = row.GetProperty("args")[0].GetInt32();
        using var cmd = source.CreateDbCommand();
        var p = cmd.Parameters.Cast<SqlParameter>().Single();
        if (p.ParameterName != "@n" || !Equals(p.Value, n))
            throw new InvalidOperationException(id);
        string shape = $"-- R{number} {p.ParameterName}={p.SqlDbType}({p.Size},{p.Precision},{p.Scale})"
            + Environment.NewLine + cmd.CommandText;
        first ??= shape;
        if (first != shape) throw new InvalidOperationException(id);
    }
    Console.WriteLine(first);
    Console.WriteLine();
}

using var db = new Lab(new DbContextOptionsBuilder<Lab>().UseSqlServer().Options);
var customers = db.Set<Customer>().AsNoTracking();
var regions = db.Set<Region>().AsNoTracking();
var orders = db.Set<Order>().AsNoTracking();
var lines = db.Set<OrderLine>().AsNoTracking();
var products = db.Set<Product>().AsNoTracking();
var payments = db.Set<Payment>().AsNoTracking();

Observe(15, from o in orders
            join c in customers on o.CustomerId equals c.Id
            join l in lines on o.Id equals l.OrderId
            join p in products on l.ProductId equals p.Id
            where o.Id <= n
            orderby o.Id, l.LineNo
            select new { OrderId = o.Id, l.LineNo, CustomerId = c.Id,
                         ProductId = p.Id, p.Sku, l.LineTotal });
Observe(16, from c in customers
            join o in orders on c.Id equals o.CustomerId into found
            from o in found.DefaultIfEmpty()
            where c.Id <= n
            orderby c.Id, o.Id
            select new { CustomerId = c.Id, OrderId = (int?)o.Id });
Observe(17, from o in orders
            join c in customers on o.CustomerId equals c.Id
            join l in lines on o.Id equals l.OrderId
            join p in products on l.ProductId equals p.Id
            join r in regions on c.RegionId equals r.Id into byRegion
            from r in byRegion.DefaultIfEmpty()
            join a in payments on o.Id equals a.OrderId into byPayment
            from a in byPayment.DefaultIfEmpty()
            where o.Id <= n
            orderby o.Id, l.LineNo, a.Id
            select new { OrderId = o.Id, l.LineNo, ProductId = p.Id,
                         RegionId = (int?)r.Id, PaymentId = (int?)a.Id, a.Amount });
Observe(18, from o in orders
            join prior in orders on o.PreviousOrderId equals prior.Id into found
            from prior in found.DefaultIfEmpty()
            where o.Id <= n
            orderby o.Id
            select new { OrderId = o.Id, PriorId = (int?)prior.Id });
Observe(19, from l in lines
            where l.OrderId <= n
            group l by l.OrderId into g
            orderby g.Key
            select new { OrderId = g.Key, Units = g.Sum(l => l.Quantity),
                         Total = g.Sum(l => l.LineTotal), Low = g.Min(l => l.Quantity),
                         High = g.Max(l => l.Quantity) });
Observe(20, from o in orders
            group o by o.CustomerId into g
            where g.Count() >= n
            orderby g.Key
            select new { CustomerId = g.Key, Orders = g.Count() });
Observe(21, from a in payments
            where a.Id <= n
            group a by a.OrderId into g
            orderby g.Key
            select new { OrderId = g.Key, Mean = g.Average(a => a.Amount) });
Observe(22, customers.Where(c => c.Id <= n).Select(c => c.RegionId).Distinct());
var a1 = orders.Where(o => o.Id <= n).Select(o => o.PreviousOrderId);
var a2 = payments.Where(a => a.Id <= n).Select(a => a.OrderId);
Observe(23, a1.Union(a2));
Observe(24, a1.Concat(a2));
Observe(25, a1.Except(a2));
Observe(26, a1.Intersect(a2));

sealed class Lab(DbContextOptions<Lab> options) : DbContext(options)
{
    protected override void OnModelCreating(ModelBuilder m) {
        m.Entity<Customer>().ToTable("Customers","dbo").Property(c => c.Name).HasMaxLength(50);
        m.Entity<Region>().ToTable("Regions","dbo").Property(r => r.Code).HasMaxLength(50);
        m.Entity<Product>().ToTable("Products","dbo").Property(p => p.Label).HasMaxLength(80);
        m.Entity<Product>().Property(p => p.Price).HasPrecision(12,2);
        m.Entity<Order>().ToTable("Orders","dbo");
        m.Entity<OrderLine>().ToTable("OrderLines","dbo").HasKey(l => new {l.OrderId,l.LineNo});
        m.Entity<OrderLine>().Property(l => l.LineTotal).HasPrecision(12,2);
        m.Entity<Payment>().ToTable("Payments","dbo").Property(a => a.Amount).HasPrecision(12,2);
    }
}
sealed record Customer(int Id, string? Name, int? RegionId);
sealed record Region(int Id, string Code);
sealed record Product(int Id, long Sku, decimal Price, string? Label);
sealed record Order(int Id, int CustomerId, int? PreviousOrderId);
sealed record OrderLine(int OrderId, int LineNo, int ProductId, int Quantity, decimal LineTotal);
sealed record Payment(int Id, int? OrderId, decimal? Amount);
```

Chạy tiếp trong thư mục tạm.

```bash
dotnet build -c Release --no-restore
dotnet run -c Release --no-build --no-restore > linq.txt
sha256sum Program.cs linq.txt
```

Với UTF-8 và xuống dòng LF trên Linux, kết quả SHA-256 của lượt khảo sát là `6aa02cc6b764175fae4a503a32300ef689cb6bb78c87b8ea25e8107377419b8b` cho `Program.cs` và `454c2345512ad121fd7726268b0cb0d8f29f488068c24da996f5b742f1791f9a` cho `linq.txt`. Băm dùng để đối chiếu cách tái hiện cùng phiên bản. Thay tên biến, cách viết truy vấn hoặc phiên bản provider có thể làm thay đổi SQL.

## Giới hạn kết luận

Khi có bản ghép Rust, D chạy `ToListAsync()` cho từng biến thể qua kết nối thật. Interceptor phải quan sát lệnh thực thi và đối số. Xác minh một lệnh mỗi lần, không phát sinh truy vấn phụ và không dùng bộ nhớ client để thực hiện phép nối, nhóm, lọc hay tập hợp. Kiểm DTO, metadata, số hàng, giá trị và dấu kết thúc phù hợp từng driver. Nếu provider sinh SQL khác, cô lập ca, lưu lệnh tổng hợp và phân tích trước khi đổi hợp đồng. Không dùng SQL viết tay để tính điểm LINQ. Dapper và Tedious chạy kiểm riêng.
