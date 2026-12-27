# G9.6 · Phân trang do EF Core sinh

[Giới hạn](../g9.6.md#giới-hạn-kế-hoạch-và-review) · [Ca kiểm](cases.json) · [Khảo sát ngoại tuyến](linq.cs)

Ngày 27-12-2026, D đã chặn **32/32 lệnh, 12 thân SQL, 76 tham số int** của EF Core SQL Server 10.0.6 trên .NET SDK 10.0.405 với SqlClient 6.1.8. Mỗi lệnh lấy từ một lời gọi `ToListAsync()` dùng LINQ. Interceptor chặn mở kết nối, thu lệnh ngay trước bước đọc và chủ động dừng. Đã đối chiếu `ReaderExecutingAsync`, `CreateDbCommand()` và phần SQL của `ToQueryString()`. Bằng chứng này chỉ xác nhận lệnh do provider tạo. Chưa truyền TDS hay đọc dữ liệu qua gateway.

## Từ đối số đến tham số

Trong bảng, `@p` là số hàng lấy khi chỉ có TOP, hoặc số hàng bỏ qua khi có OFFSET. Với hai giá trị `skip` và `take` bằng nhau ở bốn ca .02, provider dùng lại `@p` trong FETCH. Các dòng .02 này có thân SQL riêng bên dưới. Các ca còn lại của cùng mã dùng thân chính. Mỗi dòng liệt kê tham số theo thứ tự trong bộ sưu tập của `SqlCommand`.

| Mã | Đối số trong fixture | Tham số chính | Tham số riêng cho .02 | Tổng tham số | Số hàng dự kiến .01–.04 |
|---|---|---|---|---:|---|
| R35 | n, take | `@p @n` | — | 8 | 0, 1, 3, 7 |
| R36 | n, skip, take | `@n @p @p2` | `@n @p` | 11 | 3, 3, 2, 0 |
| R37 | skip, take | `@p @p1` | `@p` | 7 | 2, 2, 1, 0 |
| R38 | skip, take | `@p @p1` | `@p` | 7 | 2, 2, 3, 0 |
| R39 | n, skip, take | `@n @p @p2` | `@n @p` | 11 | 2, 2, 2, 0 |
| R40 | skip, take | `@p @p1` | — | 8 | 1, 2, 1, 0 |
| R41 | n, skip, take | `@n @p @p2` | — | 12 | 1, 2, 1, 0 |
| R42 | afterId, afterLine, take | `@p @afterId @afterLine` | — | 12 | 2, 2, 3, 0 |

- **A** kiểm tên và giá trị trên RPC. `Int(0,0,0)` ghi Size, Precision và Scale của `SqlParameter` trước khi gửi. Ba số 0 không cho biết kích thước token trên dây.
- **B** phân giải tham số theo tên. R36.03 có `n = skip = 9` nhưng giữ hai tham số `@n` và `@p`. R42 dùng `@afterId` hai lần với một giá trị. R40 có SELECT ngoài bao lấy DISTINCT, EF chỉ sắp xếp và cắt trang ở tầng ngoài.
- **C** kiểm chữ ký statement thay đổi khi một tham số trong FETCH dùng chung với OFFSET. So đúng thứ tự cả khi cột được bù NULL hoặc nhiều hàng trùng khóa đầu.
- **D** kiểm lại lệnh khi chạy với gateway, gồm số lần gửi, giá trị bind, nhãn, kiểu, NULL và thứ tự. Mục tiêu thêm 52 hàng và 8 tập rỗng mỗi client. Trên 172 biến thể mỗi client, dự kiến 340 hàng và 43 tập rỗng. Dapper và Tedious có bộ lệnh riêng, không suy số tham số hai client đó từ 76 tham số của EF.

## Lệnh được chặn

Dòng đầu sau dấu mở của mỗi khối là nhãn khảo sát, không thuộc `CommandText`. Truy vấn giữ nguyên SQL đã thu, kể cả tên tham số và bí danh do EF chọn.

```sql
-- R35 @p=Int(0,0,0) @n=Int(0,0,0)
SELECT TOP(@p) [o].[Id] AS [OrderId], [o0].[LineNo], [o0].[Quantity]
FROM [dbo].[Orders] AS [o]
INNER JOIN [dbo].[OrderLines] AS [o0] ON [o].[Id] = [o0].[OrderId]
WHERE [o].[Id] <= @n
ORDER BY [o0].[Quantity] DESC, [o].[Id], [o0].[LineNo]
```

```sql
-- R36 @n=Int(0,0,0) @p=Int(0,0,0) @p2=Int(0,0,0)
SELECT [c].[Id] AS [CustomerId], [o].[Id] AS [OrderId]
FROM [dbo].[Customers] AS [c]
LEFT JOIN [dbo].[Orders] AS [o] ON [c].[Id] = [o].[CustomerId]
WHERE [c].[Id] <= @n
ORDER BY [o].[Id], [c].[Id]
OFFSET @p ROWS FETCH NEXT @p2 ROWS ONLY
```

```sql
-- R36.02 @n=Int(0,0,0) @p=Int(0,0,0)
SELECT [c].[Id] AS [CustomerId], [o].[Id] AS [OrderId]
FROM [dbo].[Customers] AS [c]
LEFT JOIN [dbo].[Orders] AS [o] ON [c].[Id] = [o].[CustomerId]
WHERE [c].[Id] <= @n
ORDER BY [o].[Id], [c].[Id]
OFFSET @p ROWS FETCH NEXT @p ROWS ONLY
```

```sql
-- R37 @p=Int(0,0,0) @p1=Int(0,0,0)
SELECT [o].[Id] AS [OrderId], [o0].[Id] AS [PriorId]
FROM [dbo].[Orders] AS [o]
LEFT JOIN [dbo].[Orders] AS [o0] ON [o].[PreviousOrderId] = [o0].[Id]
ORDER BY [o0].[Id] DESC, [o].[Id]
OFFSET @p ROWS FETCH NEXT @p1 ROWS ONLY
```

```sql
-- R37.02 @p=Int(0,0,0)
SELECT [o].[Id] AS [OrderId], [o0].[Id] AS [PriorId]
FROM [dbo].[Orders] AS [o]
LEFT JOIN [dbo].[Orders] AS [o0] ON [o].[PreviousOrderId] = [o0].[Id]
ORDER BY [o0].[Id] DESC, [o].[Id]
OFFSET @p ROWS FETCH NEXT @p ROWS ONLY
```

```sql
-- R38 @p=Int(0,0,0) @p1=Int(0,0,0)
SELECT [o].[Id] AS [OrderId], [o0].[LineNo], [p].[Id] AS [PaymentId]
FROM [dbo].[Orders] AS [o]
INNER JOIN [dbo].[OrderLines] AS [o0] ON [o].[Id] = [o0].[OrderId]
LEFT JOIN [dbo].[Payments] AS [p] ON [o].[Id] = [p].[OrderId]
ORDER BY [o].[Id], [o0].[LineNo], [p].[Id]
OFFSET @p ROWS FETCH NEXT @p1 ROWS ONLY
```

```sql
-- R38.02 @p=Int(0,0,0)
SELECT [o].[Id] AS [OrderId], [o0].[LineNo], [p].[Id] AS [PaymentId]
FROM [dbo].[Orders] AS [o]
INNER JOIN [dbo].[OrderLines] AS [o0] ON [o].[Id] = [o0].[OrderId]
LEFT JOIN [dbo].[Payments] AS [p] ON [o].[Id] = [p].[OrderId]
ORDER BY [o].[Id], [o0].[LineNo], [p].[Id]
OFFSET @p ROWS FETCH NEXT @p ROWS ONLY
```

```sql
-- R39 @n=Int(0,0,0) @p=Int(0,0,0) @p2=Int(0,0,0)
SELECT [o].[CustomerId], COUNT(*) AS [Orders]
FROM [dbo].[Orders] AS [o]
GROUP BY [o].[CustomerId]
HAVING COUNT(*) >= @n
ORDER BY [o].[CustomerId]
OFFSET @p ROWS FETCH NEXT @p2 ROWS ONLY
```

```sql
-- R39.02 @n=Int(0,0,0) @p=Int(0,0,0)
SELECT [o].[CustomerId], COUNT(*) AS [Orders]
FROM [dbo].[Orders] AS [o]
GROUP BY [o].[CustomerId]
HAVING COUNT(*) >= @n
ORDER BY [o].[CustomerId]
OFFSET @p ROWS FETCH NEXT @p ROWS ONLY
```

```sql
-- R40 @p=Int(0,0,0) @p1=Int(0,0,0)
SELECT [o0].[PreviousOrderId]
FROM (
    SELECT DISTINCT [o].[PreviousOrderId]
    FROM [dbo].[Orders] AS [o]
) AS [o0]
ORDER BY [o0].[PreviousOrderId]
OFFSET @p ROWS FETCH NEXT @p1 ROWS ONLY
```

```sql
-- R41 @n=Int(0,0,0) @p=Int(0,0,0) @p2=Int(0,0,0)
SELECT [o].[Id] AS [OrderId]
FROM [dbo].[Orders] AS [o]
WHERE EXISTS (
    SELECT 1
    FROM [dbo].[Shipments] AS [s]
    WHERE [s].[OrderId] = [o].[Id] AND [s].[DeliveredDay] <= @n)
ORDER BY [o].[Id]
OFFSET @p ROWS FETCH NEXT @p2 ROWS ONLY
```

```sql
-- R42 @p=Int(0,0,0) @afterId=Int(0,0,0) @afterLine=Int(0,0,0)
SELECT TOP(@p) [o].[Id] AS [OrderId], [o0].[LineNo], [o0].[Quantity]
FROM [dbo].[Orders] AS [o]
INNER JOIN [dbo].[OrderLines] AS [o0] ON [o].[Id] = [o0].[OrderId]
WHERE [o].[Id] > @afterId OR ([o].[Id] = @afterId AND [o0].[LineNo] > @afterLine)
ORDER BY [o].[Id], [o0].[LineNo]
```

## Tái hiện ngoại tuyến

Dùng [dự án client](../../tests/clients/orm/efcore/PoSQL.Orm.csproj) và [lockfile](../../tests/clients/orm/efcore/packages.lock.json) với cache NuGet đã có. Chạy từ thư mục gốc repo trên Linux. Mã C# dưới dạng tệp khảo sát chỉ dùng ở phía client, bên ngoài gateway Rust.

```bash
set -euo pipefail
probe=$(mktemp -d)
cp tests/clients/orm/efcore/{PoSQL.Orm.csproj,packages.lock.json} "$probe/"
cp docs/g9.6/{cases.json,linq.md} "$probe/"
cp docs/g9.6/linq.cs "$probe/Program.cs"
cd "$probe"
mkdir empty-cache
dotnet restore --locked-mode --source "$probe/empty-cache" -p:NuGetAudit=false
dotnet build -c Release --no-restore
dotnet run -c Release --no-build --no-restore > commands.jsonl
sha256sum commands.jsonl
```

Trên Linux với xuống dòng LF, SHA-256 của 32 dòng JSON là `7d72c50027948e91e22ce3df0780ea2f13584798c5d18de274c6012596d6a110`. Chương trình kiểm cả lệnh và tham số theo từng ca với 12 khối ở trên. Tệp xuất chỉ chứa dữ liệu mẫu. Không dùng hash hoặc thân SQL này để nhận diện truy vấn trong gateway.
