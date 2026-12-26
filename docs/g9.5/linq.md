# G9.5 · Tám truy vấn lồng do EF Core sinh

[Giới hạn kế hoạch và review](../g9.5.md#giới-hạn-kế-hoạch-và-review) · [Dữ liệu và kết quả dự kiến](cases.json)

Ngày 26-12-2026, D đã tạo 32 lệnh ngoại tuyến bằng EF Core SQL Server 10.0.6. Với mỗi R27–R34, bốn lần đổi giá trị của `n` sinh cùng một thân SQL. Cả 32 lệnh có đúng một `SqlParameter` tên `@n`, kiểu `Int` và giá trị khớp ca tương ứng. `ToQueryString()` kết thúc bằng đúng phần `CommandText` lấy từ `CreateDbCommand()`. Bước này không mở kết nối. Đã [kiểm cú pháp và mốc compiler format 4](acceptance.md#kiểm-tra-trước-khi-viết-gateway). Vẫn phải kiểm phân giải format 5, tham số trên dây, dữ liệu và kiểu thực nhận ở từng client.

## Kỳ vọng cho từng lệnh

Mọi ca đều sắp tăng theo khóa chính bảng ngoài, có ít nhất một lần bảng kết quả rỗng. Bảng dưới ghi số hàng theo thứ tự `.01` đến `.04`. Hai cột cuối mô tả dữ liệu chuẩn và điều kiện có thể làm sai kết quả.

| Mã | `n` theo ca | Số hàng dự kiến | Điểm phân biệt |
|---|---|---|---|
| R27 | 0, 1, 4, 9 | 0, 1, 4, 4 | Mỗi khách có đơn xuất hiện một lần dù khách 1 và 2 đều có hai đơn |
| R28 | 100, 103, 104, 106 | 0, 0, 1, 1 | Chỉ đơn 104 không có dòng hàng. Đơn này có thanh toán |
| R29 | 0, 1, 5, 6 | 0, 1, 4, 5 | `Contains` phát `IN (SELECT …)` cho hai cột bắt buộc. Sản phẩm 3 và 4 không lặp. Sản phẩm 5 vắng mặt |
| R30 | 1, 2, 3, 4 | 3, 3, 1, 0 | Hai lần `Any`. Với `n = 3` chỉ khách 2 có đơn chứa dòng đủ số lượng. Kiểm từng liên kết với phạm vi cha gần nhất |
| R31 | 100, 101, 104, 106 | 0, 1, 4, 6 | Đơn 104 vẫn có hàng và `LineCount = 0`. Đơn 101 có hai dòng |
| R32 | 1, 2, 3, 4 | 5, 3, 1, 0 | `MAX` trên tập rỗng là NULL, so với ngưỡng cho UNKNOWN. Đơn 104 không được chọn |
| R33 | 3, 4, 5, 9 | 0, 1, 2, 3 | Ngày giao NULL không thỏa ngưỡng. Đơn 101 có cả lần giao đã biết ngày và lần chưa biết ngày |
| R34 | 100, 101, 104, 106 | 0, 1, 4, 6 | `LastDay` bằng 5 ở đơn 101. Cùng trả NULL cho đơn 102 chỉ có ngày NULL và đơn 103, 105 chưa có lần giao |

Tám lệnh thêm **65 hàng và 9 tập rỗng trên mỗi client**. Cộng với 108 ca của [G9.4](../g9.4/results.md) thành 140 ca, 288 hàng và 35 tập rỗng cho mỗi client. Ba client cùng phải đạt 420 ca. Kiểm CTE ở bộ riêng. Không gán điểm EF Core LINQ cho CTE viết bằng SQL.

- A kiểm kiểu và giá trị thực tế của `@n` trên RPC. Các số 0 trong `Int(0,0,0)` là `Size,Precision,Scale` của đối tượng client trước thực thi. Chúng không biểu thị kích thước token. Kiểm cột ID kiểu int bắt buộc. Giữ metadata nullable của COUNT như [R20](../g9.4/acceptance.md) dù DTO nhận `LineCount` kiểu `int`. `LastDay` cần `int?`.
- B phân biệt bí danh `o`, `o0`, giữ tham số của R30 ở cấp trong cùng và phân giải hai liên kết độc lập. `SELECT 1` trong EXISTS là hằng của provider. Không trả cột phụ cho client. R29 không phải ca danh sách truyền từ ứng dụng hay OPENJSON.
- C kiểm đủ nguồn của từng cấp kể cả khi truy vấn không tạo hàng. R31 đếm hàng của từng đơn. Không lấy giới hạn số hàng phản hồi làm giới hạn đọc của truy vấn con. R32 và R34 kiểm MAX trên tập rỗng, cột cho phép NULL và cột bắt buộc.
- D chạy lại `ToListAsync()` trên dữ liệu lab. Interceptor phải bắt đúng một lệnh thực thi mỗi ca. Đối chiếu lệnh, tham số, nhãn, hàng và thứ tự. Cấm tải bảng về rồi lọc hoặc tính bằng bộ nhớ client. Nếu SQL thay đổi, ghi nhận và xác minh lại trước khi sửa hợp đồng. Kiểm Dapper và Tedious độc lập với LINQ.

## Tám thân lệnh đã quan sát

Dòng đầu mỗi khối là ghi chú của chương trình khảo sát. Không đưa dòng này hay phần khai báo do `ToQueryString()` thêm vào lệnh gửi tới gateway.

```sql
-- R27 @n=Int(0,0,0)
SELECT [c].[Id] AS [CustomerId]
FROM [dbo].[Customers] AS [c]
WHERE [c].[Id] <= @n AND EXISTS (
    SELECT 1
    FROM [dbo].[Orders] AS [o]
    WHERE [o].[CustomerId] = [c].[Id])
ORDER BY [c].[Id]
```

```sql
-- R28 @n=Int(0,0,0)
SELECT [o].[Id] AS [OrderId]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n AND NOT EXISTS (
    SELECT 1
    FROM [dbo].[OrderLines] AS [o0]
    WHERE [o0].[OrderId] = [o].[Id])
ORDER BY [o].[Id]
```

```sql
-- R29 @n=Int(0,0,0)
SELECT [p].[Id] AS [ProductId]
FROM [dbo].[Products] AS [p]
WHERE [p].[Id] <= @n AND [p].[Id] IN (
    SELECT [o].[ProductId]
    FROM [dbo].[OrderLines] AS [o]
)
ORDER BY [p].[Id]
```

```sql
-- R30 @n=Int(0,0,0)
SELECT [c].[Id] AS [CustomerId]
FROM [dbo].[Customers] AS [c]
WHERE EXISTS (
    SELECT 1
    FROM [dbo].[Orders] AS [o]
    WHERE [o].[CustomerId] = [c].[Id] AND EXISTS (
        SELECT 1
        FROM [dbo].[OrderLines] AS [o0]
        WHERE [o0].[OrderId] = [o].[Id] AND [o0].[Quantity] >= @n))
ORDER BY [c].[Id]
```

```sql
-- R31 @n=Int(0,0,0)
SELECT [o].[Id] AS [OrderId], (
    SELECT COUNT(*)
    FROM [dbo].[OrderLines] AS [o0]
    WHERE [o0].[OrderId] = [o].[Id]) AS [LineCount]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n
ORDER BY [o].[Id]
```

```sql
-- R32 @n=Int(0,0,0)
SELECT [o].[Id] AS [OrderId]
FROM [dbo].[Orders] AS [o]
WHERE (
    SELECT MAX([o0].[Quantity])
    FROM [dbo].[OrderLines] AS [o0]
    WHERE [o0].[OrderId] = [o].[Id]) >= @n
ORDER BY [o].[Id]
```

```sql
-- R33 @n=Int(0,0,0)
SELECT [o].[Id] AS [OrderId]
FROM [dbo].[Orders] AS [o]
WHERE EXISTS (
    SELECT 1
    FROM [dbo].[Shipments] AS [s]
    WHERE [s].[OrderId] = [o].[Id] AND [s].[DeliveredDay] <= @n)
ORDER BY [o].[Id]
```

```sql
-- R34 @n=Int(0,0,0)
SELECT [o].[Id] AS [OrderId], (
    SELECT MAX([s].[DeliveredDay])
    FROM [dbo].[Shipments] AS [s]
    WHERE [s].[OrderId] = [o].[Id]) AS [LastDay]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n
ORDER BY [o].[Id]
```

## Tái hiện khi đã có gói NuGet trong cache

Dùng .NET SDK 10.0.405 và Microsoft.Data.SqlClient 6.1.8 theo [lockfile](../../tests/clients/orm/efcore/packages.lock.json). Từ gốc repo, sao chép các tệp dưới đây vào thư mục tạm. Lệnh restore dùng nguồn cục bộ rỗng cùng cache đã có.

```bash
set -euo pipefail
probe=$(mktemp -d)
cp tests/clients/orm/efcore/{PoSQL.Orm.csproj,packages.lock.json} "$probe/"
cp docs/g9.5/cases.json "$probe/"
cd "$probe"
mkdir empty-cache
dotnet restore --locked-mode --source "$probe/empty-cache" -p:NuGetAudit=false
```

Lưu khối sau vào `Program.cs` trong thư mục tạm. Đây là ứng dụng thử bên ngoài gateway Rust. Mô hình tối thiểu chỉ ánh xạ những cột cần cho phép đọc, kể cả khóa ghép của OrderLines. Biến `n` được gán lại từ dữ liệu chuẩn trước khi EF tạo mỗi lệnh.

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
        string preview = source.ToQueryString();
        using var cmd = source.CreateDbCommand();
        var p = cmd.Parameters.Cast<SqlParameter>().Single();
        if (p.ParameterName != "@n" || p.SqlDbType != System.Data.SqlDbType.Int ||
            !Equals(p.Value, n) || !preview.EndsWith(cmd.CommandText, StringComparison.Ordinal))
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
var orders = db.Set<Order>().AsNoTracking();
var lines = db.Set<OrderLine>().AsNoTracking();
var products = db.Set<Product>().AsNoTracking();
var shipments = db.Set<Shipment>().AsNoTracking();

Observe(27, from c in customers
            where c.Id <= n && orders.Any(o => o.CustomerId == c.Id)
            orderby c.Id
            select new { CustomerId = c.Id });
Observe(28, from o in orders
            where o.Id <= n && !lines.Any(l => l.OrderId == o.Id)
            orderby o.Id
            select new { OrderId = o.Id });
Observe(29, from p in products
            where p.Id <= n && lines.Select(l => l.ProductId).Contains(p.Id)
            orderby p.Id
            select new { ProductId = p.Id });
Observe(30, from c in customers
            where orders.Any(o => o.CustomerId == c.Id &&
                  lines.Any(l => l.OrderId == o.Id && l.Quantity >= n))
            orderby c.Id
            select new { CustomerId = c.Id });
Observe(31, from o in orders
            where o.Id <= n
            orderby o.Id
            select new { OrderId = o.Id, LineCount = lines.Count(l => l.OrderId == o.Id) });
Observe(32, from o in orders
            where lines.Where(l => l.OrderId == o.Id).Max(l => (int?)l.Quantity) >= n
            orderby o.Id
            select new { OrderId = o.Id });
Observe(33, from o in orders
            where shipments.Any(s => s.OrderId == o.Id && s.DeliveredDay <= n)
            orderby o.Id
            select new { OrderId = o.Id });
Observe(34, from o in orders
            where o.Id <= n
            orderby o.Id
            select new { OrderId = o.Id,
                         LastDay = shipments.Where(s => s.OrderId == o.Id).Max(s => s.DeliveredDay) });

sealed class Lab(DbContextOptions<Lab> options) : DbContext(options)
{
    protected override void OnModelCreating(ModelBuilder m) {
        m.Entity<Customer>().ToTable("Customers","dbo");
        m.Entity<Order>().ToTable("Orders","dbo");
        m.Entity<OrderLine>().ToTable("OrderLines","dbo").HasKey(l => new {l.OrderId,l.LineNo});
        m.Entity<Product>().ToTable("Products","dbo");
        m.Entity<Shipment>().ToTable("Shipments","dbo");
    }
}
sealed record Customer(int Id);
sealed record Product(int Id);
sealed record Order(int Id, int CustomerId);
sealed record OrderLine(int OrderId, int LineNo, int ProductId, int Quantity);
sealed record Shipment(int Id, int OrderId, int? DeliveredDay);
```

```bash
dotnet build -c Release --no-restore
dotnet run -c Release --no-build --no-restore > linq.txt
sha256sum Program.cs linq.txt
```

Với UTF-8, xuống dòng LF trên Linux và dấu xuống dòng ở cuối `Program.cs`, hai mã SHA-256 đã quan sát là `c6cf577f83ac84bf5e5218cc028a904adcbcc5dafd8de822f86185b80eff6bb1` và `b13592ee6ac27bca86dc1169b32ba524629391cf6e0c2348087d8dff14548ce4` theo thứ tự trên. Hai mã này chỉ dùng để tái hiện lần khảo sát, không dùng trong gateway để nhận biết câu SQL.
