using System.Data;
using System.Data.Common;
using System.Globalization;
using System.Text.Json;
using Dapper;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;

sealed record Shipment(int Id, int OrderId, int? DeliveredDay);
sealed record Order(int Id, int CustomerId, int? PreviousOrderId);
sealed record OrderLine(int OrderId, int LineNo, int ProductId, int Quantity, decimal LineTotal);
sealed record Payment(int Id, int? OrderId, decimal? Amount);

// Disposable ORM application. SQL, types and expected rows are independent of the Rust compiler.
static partial class OrderReads
{
    record Column(string Name, bool Nullable = false, string Type = "int", int Precision = 0, int Scale = 0);
    static readonly Dictionary<string, Column[]> Schema = new()
    {
        ["R35"] = [new("OrderId"), new("LineNo"), new("Quantity")],
        ["R36"] = [new("CustomerId"), new("OrderId", true)],
        ["R37"] = [new("OrderId"), new("PriorId", true)],
        ["R38"] = [new("OrderId"), new("LineNo"), new("PaymentId", true)],
        ["R39"] = [new("CustomerId"), new("Orders", true)],
        ["R40"] = [new("PreviousOrderId", true)],
        ["R41"] = [new("OrderId")],
        ["R42"] = [new("OrderId"), new("LineNo"), new("Quantity")],
        ["O42"] = [new("OrderId"), new("LineNo"), new("Quantity")],
        ["R27"] = [new("CustomerId")],
        ["R28"] = [new("OrderId")],
        ["R29"] = [new("ProductId")],
        ["R30"] = [new("CustomerId")],
        ["R31"] = [new("OrderId"), new("LineCount", true)],
        ["R32"] = [new("OrderId")],
        ["R33"] = [new("OrderId")],
        ["R34"] = [new("OrderId"), new("LastDay", true)],
        ["T1"] = [new("OrderId"), new("LastDay", true)],
        ["T2"] = [new("OrderId"), new("DeliveredCount", true)],
        ["R15"] = [new("OrderId"), new("LineNo"), new("CustomerId"), new("ProductId"),
            new("Sku", false, "bigint"), new("LineTotal", false, "decimal", 12, 2)],
        ["R16"] = [new("CustomerId"), new("OrderId", true)],
        ["R17"] = [new("OrderId"), new("LineNo"), new("ProductId"), new("RegionId", true),
            new("PaymentId", true), new("Amount", true, "decimal", 12, 2)],
        ["R18"] = [new("OrderId"), new("PriorId", true)],
        ["R19"] = [new("OrderId"), new("Units"), new("Total", false, "decimal", 38, 2),
            new("Low", true), new("High", true)],
        ["R20"] = [new("CustomerId"), new("Orders", true)],
        ["R21"] = [new("OrderId", true), new("Mean", true, "decimal", 38, 6)],
        ["R22"] = [new("RegionId", true)],
        ["R23"] = [new("PreviousOrderId", true)],
        ["R24"] = [new("PreviousOrderId", true)],
        ["R25"] = [new("PreviousOrderId", true)],
        ["R26"] = [new("PreviousOrderId", true)]
    };

    public static void Metadata(DbDataReader reader, string op)
    {
        var columns = Schema[op];
        var schema = reader.GetSchemaTable() ?? throw new InvalidOperationException("Missing schema");
        if (schema.Rows.Count != columns.Length || reader.FieldCount != columns.Length)
            throw new InvalidOperationException("Invalid projection width");
        for (int i = 0; i < columns.Length; i++)
        {
            var col = columns[i];
            var field = schema.Rows[i];
            if (reader.GetName(i) != col.Name || reader.GetDataTypeName(i) != col.Type ||
                (bool)field["AllowDBNull"] != col.Nullable ||
                col.Type == "decimal" && (Convert.ToInt32(field["NumericPrecision"]) != col.Precision ||
                                          Convert.ToInt32(field["NumericScale"]) != col.Scale))
                throw new InvalidOperationException($"{op} metadata mismatch for {col.Name} at {i} " +
                    $"{reader.GetName(i)} {reader.GetDataTypeName(i)} nullable={field["AllowDBNull"]} " +
                    $"precision={field["NumericPrecision"]} scale={field["NumericScale"]}");
        }
    }

    public static object Shape(DbCommand command, int n)
    {
        var p = command.Parameters.Cast<SqlParameter>().Single();
        if (p.ParameterName != "@n" || p.SqlDbType != SqlDbType.Int || !Equals(p.Value, n))
            throw new InvalidOperationException("Expected one typed @n bind");
        return ProductReads.Shape(command);
    }

    static object? Normalize(object? v, string op) => v switch
    {
        DBNull => null,
        long sku => sku.ToString(CultureInfo.InvariantCulture),
        decimal number => number.ToString(op == "R21" ? "F6" : "F2", CultureInfo.InvariantCulture),
        _ => v
    };

    public static Task<List<object?[]>> Linq(Lab db, string op, int n)
    {
        // Each branch materializes a single provider query. Only formatting and oracle checks
        // happen on the returned values. No join, grouping or set operation is done in memory.
        async Task<List<object?[]>> Read<T>(IQueryable<T> query, Func<T, object?[]> project)
        {
            var result = await query.ToListAsync();
            var output = new List<object?[]>(result.Count);
            foreach (var item in result)
            {
                var row = project(item);
                for (int i = 0; i < row.Length; i++) row[i] = Normalize(row[i], op);
                output.Add(row);
            }
            return output;
        }

        var orders = db.Set<Order>().AsNoTracking();
        var lines = db.Set<OrderLine>().AsNoTracking();
        var customers = db.Set<Customer>().AsNoTracking();
        var products = db.Set<Product>().AsNoTracking();
        var payments = db.Set<Payment>().AsNoTracking();
        var shipments = db.Set<Shipment>().AsNoTracking();
        var regions = db.Set<Region>().AsNoTracking();
        switch (op)
        {
            case "R27":
                return Read(from c in customers
                            where c.Id <= n && orders.Any(o => o.CustomerId == c.Id)
                            orderby c.Id
                            select new { CustomerId = c.Id },
                    r => [r.CustomerId]);
            case "R28":
                return Read(from o in orders
                            where o.Id <= n && !lines.Any(l => l.OrderId == o.Id)
                            orderby o.Id
                            select new { OrderId = o.Id },
                    r => [r.OrderId]);
            case "R29":
                return Read(from p in products
                            where p.Id <= n && lines.Select(l => l.ProductId).Contains(p.Id)
                            orderby p.Id
                            select new { ProductId = p.Id },
                    r => [r.ProductId]);
            case "R30":
                return Read(from c in customers
                            where orders.Any(o => o.CustomerId == c.Id &&
                                  lines.Any(l => l.OrderId == o.Id && l.Quantity >= n))
                            orderby c.Id
                            select new { CustomerId = c.Id },
                    r => [r.CustomerId]);
            case "R31":
                return Read(from o in orders
                            where o.Id <= n
                            orderby o.Id
                            select new { OrderId = o.Id, LineCount = lines.Count(l => l.OrderId == o.Id) },
                    r => [r.OrderId, r.LineCount]);
            case "R32":
                return Read(from o in orders
                            where lines.Where(l => l.OrderId == o.Id).Max(l => (int?)l.Quantity) >= n
                            orderby o.Id
                            select new { OrderId = o.Id },
                    r => [r.OrderId]);
            case "R33":
                return Read(from o in orders
                            where shipments.Any(s => s.OrderId == o.Id && s.DeliveredDay <= n)
                            orderby o.Id
                            select new { OrderId = o.Id },
                    r => [r.OrderId]);
            case "R34":
                return Read(from o in orders
                            where o.Id <= n
                            orderby o.Id
                            select new { OrderId = o.Id,
                                         LastDay = shipments.Where(s => s.OrderId == o.Id).Max(s => s.DeliveredDay) },
                    r => [r.OrderId, r.LastDay]);
            case "R15":
                return Read(from o in orders
                            join c in customers on o.CustomerId equals c.Id
                            join l in lines on o.Id equals l.OrderId
                            join p in products on l.ProductId equals p.Id
                            where o.Id <= n
                            orderby o.Id, l.LineNo
                            select new { OrderId = o.Id, l.LineNo, CustomerId = c.Id, ProductId = p.Id,
                                         p.Sku, l.LineTotal },
                    r => [r.OrderId, r.LineNo, r.CustomerId, r.ProductId, r.Sku, r.LineTotal]);
            case "R16":
                return Read(from c in customers
                            join o in orders on c.Id equals o.CustomerId into found
                            from o in found.DefaultIfEmpty()
                            where c.Id <= n
                            orderby c.Id, o.Id
                            select new { CustomerId = c.Id, OrderId = (int?)o.Id },
                    r => [r.CustomerId, r.OrderId]);
            case "R17":
                return Read(from o in orders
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
                                         RegionId = (int?)r.Id, PaymentId = (int?)a.Id, a.Amount },
                    r => [r.OrderId, r.LineNo, r.ProductId, r.RegionId, r.PaymentId, r.Amount]);
            case "R18":
                return Read(from o in orders
                            join prior in orders on o.PreviousOrderId equals prior.Id into found
                            from prior in found.DefaultIfEmpty()
                            where o.Id <= n
                            orderby o.Id
                            select new { OrderId = o.Id, PriorId = (int?)prior.Id },
                    r => [r.OrderId, r.PriorId]);
            case "R19":
                return Read(from l in lines
                            where l.OrderId <= n
                            group l by l.OrderId into g
                            orderby g.Key
                            select new { OrderId = g.Key, Units = g.Sum(l => l.Quantity),
                                         Total = g.Sum(l => l.LineTotal), Low = g.Min(l => l.Quantity),
                                         High = g.Max(l => l.Quantity) },
                    r => [r.OrderId, r.Units, r.Total, r.Low, r.High]);
            case "R20":
                return Read(from o in orders
                            group o by o.CustomerId into g
                            where g.Count() >= n
                            orderby g.Key
                            select new { CustomerId = g.Key, Orders = g.Count() },
                    r => [r.CustomerId, r.Orders]);
            case "R21":
                return Read(from a in payments
                            where a.Id <= n
                            group a by a.OrderId into g
                            orderby g.Key
                            select new { OrderId = g.Key, Mean = g.Average(a => a.Amount) },
                    r => [r.OrderId, r.Mean]);
            case "R22":
                return Read(customers.Where(c => c.Id <= n).Select(c => c.RegionId).Distinct(), v => [v]);
            default:
                var left = orders.Where(o => o.Id <= n).Select(o => o.PreviousOrderId);
                var right = payments.Where(a => a.Id <= n).Select(a => a.OrderId);
                return Read(op switch
                {
                    "R23" => left.Union(right),
                    "R24" => left.Concat(right),
                    "R25" => left.Except(right),
                    "R26" => left.Intersect(right),
                    _ => throw new ArgumentException(op)
                }, v => [v]);
        }
    }

    sealed class Parameter(int n, Capture capture) : SqlMapper.IDynamicParameters
    {
        public void AddParameters(IDbCommand command, SqlMapper.Identity identity)
        {
            var cmd = (SqlCommand)command;
            cmd.Parameters.Add("@n", SqlDbType.Int).Value = n;
            capture.Shape = Shape(cmd, n);
        }
    }

    public static async Task<List<object?[]>> DapperRead(SqlConnection sql, string op, int n, Capture capture, Action? firstRow = null)
    {
        const string Lines = " FROM dbo.Orders o JOIN dbo.Customers c ON o.CustomerId=c.Id" +
            " JOIN dbo.OrderLines l ON o.Id=l.OrderId JOIN dbo.Products p ON l.ProductId=p.Id";
        const string First = "SELECT o.PreviousOrderId FROM dbo.Orders o WHERE o.Id<=@n ";
        const string Second = " SELECT a.OrderId AS PreviousOrderId FROM dbo.Payments a WHERE a.Id<=@n";
        string text = op switch
        {
            "R27" => "SELECT c.Id AS CustomerId FROM dbo.Customers c WHERE c.Id<=@n AND EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId=c.Id) ORDER BY c.Id",
            "R28" => "SELECT o.Id AS OrderId FROM dbo.Orders o WHERE o.Id<=@n AND NOT EXISTS (SELECT 1 FROM dbo.OrderLines l WHERE l.OrderId=o.Id) ORDER BY o.Id",
            "R29" => "SELECT p.Id AS ProductId FROM dbo.Products p WHERE p.Id<=@n AND p.Id IN (SELECT l.ProductId FROM dbo.OrderLines l) ORDER BY p.Id",
            "R30" => "SELECT c.Id AS CustomerId FROM dbo.Customers c WHERE EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId=c.Id AND EXISTS (SELECT 1 FROM dbo.OrderLines l WHERE l.OrderId=o.Id AND l.Quantity>=@n)) ORDER BY c.Id",
            "R31" => "SELECT o.Id AS OrderId,(SELECT COUNT(*) FROM dbo.OrderLines l WHERE l.OrderId=o.Id) AS LineCount FROM dbo.Orders o WHERE o.Id<=@n ORDER BY o.Id",
            "R32" => "SELECT o.Id AS OrderId FROM dbo.Orders o WHERE (SELECT MAX(l.Quantity) FROM dbo.OrderLines l WHERE l.OrderId=o.Id)>=@n ORDER BY o.Id",
            "R33" => "SELECT o.Id AS OrderId FROM dbo.Orders o WHERE EXISTS (SELECT 1 FROM dbo.Shipments s WHERE s.OrderId=o.Id AND s.DeliveredDay<=@n) ORDER BY o.Id",
            "R34" => "SELECT o.Id AS OrderId,(SELECT MAX(s.DeliveredDay) FROM dbo.Shipments s WHERE s.OrderId=o.Id) AS LastDay FROM dbo.Orders o WHERE o.Id<=@n ORDER BY o.Id",
            "T1" => "WITH [Latest] AS ( SELECT [s].[OrderId], MAX([s].[DeliveredDay]) AS [LastDay] FROM [dbo].[Shipments] AS [s] GROUP BY [s].[OrderId] ) SELECT [l].[OrderId], [l].[LastDay] FROM [Latest] AS [l] WHERE [l].[OrderId] <= @n ORDER BY [l].[OrderId]",
            "T2" => "WITH [Delivered] AS ( SELECT [s].[OrderId], [s].[DeliveredDay] FROM [dbo].[Shipments] AS [s] WHERE [s].[DeliveredDay] IS NOT NULL ), [Totals] AS ( SELECT [d].[OrderId], COUNT(*) AS [DeliveredCount] FROM [Delivered] AS [d] GROUP BY [d].[OrderId] ) SELECT [t].[OrderId], [t].[DeliveredCount] FROM [Totals] AS [t] WHERE [t].[OrderId] <= @n ORDER BY [t].[OrderId]",
            "R15" => "SELECT o.Id AS OrderId,l.LineNo,c.Id AS CustomerId,p.Id AS ProductId,p.Sku,l.LineTotal"
                + Lines + " WHERE o.Id<=@n ORDER BY o.Id,l.LineNo",
            "R16" => "SELECT c.Id AS CustomerId,o.Id AS OrderId FROM dbo.Customers c" +
                " LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId WHERE c.Id<=@n ORDER BY c.Id,o.Id",
            "R17" => "SELECT o.Id AS OrderId,l.LineNo,p.Id AS ProductId,r.Id AS RegionId,a.Id AS PaymentId,a.Amount"
                + Lines + " LEFT JOIN dbo.Regions r ON c.RegionId=r.Id LEFT JOIN dbo.Payments a ON o.Id=a.OrderId" +
                " WHERE o.Id<=@n ORDER BY o.Id,l.LineNo,a.Id",
            "R18" => "SELECT o.Id AS OrderId,p.Id AS PriorId FROM dbo.Orders o" +
                " LEFT JOIN dbo.Orders p ON o.PreviousOrderId=p.Id WHERE o.Id<=@n ORDER BY o.Id",
            "R19" => "SELECT l.OrderId, COALESCE(SUM(l.Quantity),0) AS Units, COALESCE(SUM(l.LineTotal),0.0) AS Total," +
                " MIN(l.Quantity) AS Low, MAX(l.Quantity) AS High FROM dbo.OrderLines l" +
                " WHERE l.OrderId<=@n GROUP BY l.OrderId ORDER BY l.OrderId",
            "R20" => "SELECT o.CustomerId,COUNT(*) AS Orders FROM dbo.Orders o GROUP BY o.CustomerId" +
                " HAVING COUNT(*)>=@n ORDER BY o.CustomerId",
            "R21" => "SELECT a.OrderId,AVG(a.Amount) AS Mean FROM dbo.Payments a WHERE a.Id<=@n" +
                " GROUP BY a.OrderId ORDER BY a.OrderId",
            "R22" => "SELECT DISTINCT c.RegionId FROM dbo.Customers c WHERE c.Id<=@n",
            "R23" => First + "UNION" + Second,
            "R24" => First + "UNION ALL" + Second,
            "R25" => First + "EXCEPT" + Second,
            "R26" => First + "INTERSECT" + Second,
            _ => throw new ArgumentException(op)
        };
        await using var reader = await sql.ExecuteReaderAsync(text, new Parameter(n,capture));
        Metadata(reader, op);
        List<object?[]> rows = [];
        while (await reader.ReadAsync())
        {
            if (rows.Count == 0) firstRow?.Invoke();
            var row = new object?[reader.FieldCount];
            for (int i = 0; i < row.Length; i++) row[i] = Normalize(reader.GetValue(i), op);
            rows.Add(row);
        }
        if (await reader.NextResultAsync()) throw new InvalidOperationException("Extra result set");
        return rows;
    }

    public static bool Bag(string op) => op is "R22" or "R23" or "R24" or "R25" or "R26";
    public static int Compare(object?[] a, object?[] b) => Nullable.Compare((int?)a[0], (int?)b[0]);

    public static async Task Run(string mode, string path, DbContextOptions<Lab> options,
        string connectionString, Capture capture)
    {
        bool baseline = mode.StartsWith("baseline-");
        if (baseline) mode = mode["baseline-".Length..];
        using var json = JsonDocument.Parse(await File.ReadAllTextAsync(path));
        await using var sql = new SqlConnection(connectionString);
        await using var db = new Lab(options);
        if (mode == "linq") await db.Database.OpenConnectionAsync();
        else if (mode == "dapper") await sql.OpenAsync();
        else throw new ArgumentException(nameof(mode));
        foreach (var item in json.RootElement.GetProperty("cases").EnumerateArray())
        {
            var id = item.GetProperty("id").GetString()!;
            var op = id.Split('.')[0];
            var spec = json.RootElement.GetProperty("queries").GetProperty(op);
            if (!Schema[op].Select(c => c.Name).SequenceEqual(spec.GetProperty("columns").Deserialize<string[]>()!) ||
                spec.GetProperty("comparison").GetString() != (Bag(op) ? "bag" : "ordered"))
                throw new InvalidOperationException("Oracle does not match " + op);
            int n = item.GetProperty("args").EnumerateArray().Single().GetInt32();
            capture.OrderQuery = op;
            capture.ExpectedN = n;
            capture.Shape = null;
            int before = capture.Verified;
            try
            {
                var rows = mode == "linq" ? await Linq(db, op, n) : await DapperRead(sql, op, n, capture);
                if (capture.Shape == null || mode == "linq" && capture.Verified != before + 1)
                    throw new InvalidOperationException("Missing or duplicate command");
                if (Bag(op)) rows.Sort(Compare);
                if (!JsonElement.DeepEquals(item.GetProperty("rows"), JsonSerializer.SerializeToElement(rows)))
                    throw new InvalidOperationException("Wrong result in " + id);
                Console.WriteLine(JsonSerializer.Serialize(new {
                    id, command = capture.Shape, verifiedRows = rows.Count, metadata = true
                }));
            }
            catch (SqlException e) when (baseline && e.Number == 50001 && capture.Shape != null)
            {
                Console.WriteLine(JsonSerializer.Serialize(new { id, command = capture.Shape, error = e.Number }));
            }
        }
    }
}
