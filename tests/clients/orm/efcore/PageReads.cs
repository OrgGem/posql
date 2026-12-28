using System.Data;
using System.Data.Common;
using System.Security.Cryptography;
using System.Text.Json;
using Dapper;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;

// G9.6 lab clients. The command interceptor observes the provider's actual
// parameter collection, including a possible shared OFFSET and FETCH slot.
static partial class OrderReads
{
    public static bool IsPage(string op) => op is
        "R35" or "R36" or "R37" or "R38" or "R39" or "R40" or "R41" or "R42" or "O42";

    static string[] Roles(string op) => op switch {
        "R35" => ["n", "take"],
        "R36" or "R39" or "R41" => ["n", "skip", "take"],
        "R37" or "R38" or "R40" or "O42" => ["skip", "take"],
        "R42" => ["afterId", "afterLine", "take"],
        _ => throw new ArgumentException(nameof(op))
    };

    public static object PageShape(DbCommand cmd, Capture capture)
    {
        capture.PageCommands++;
        capture.PageBindings = cmd.Parameters.Cast<SqlParameter>().Select(p =>
            p.SqlDbType == SqlDbType.Int && p.Value is int value
                ? new object[] { p.ParameterName, value }
                : throw new InvalidOperationException("Unexpected page parameter")).ToArray();
        return ProductReads.Shape(cmd);
    }

    public static Task<List<object?[]>> PageLinq(Lab db, string op, int[] values)
    {
        static async Task<List<object?[]>> Read<T>(IQueryable<T> query, Func<T,object?[]> row)
        {
            var result = await query.ToListAsync();
            return result.Select(row).ToList();
        }

        if (values.Length != Roles(op).Length) throw new ArgumentException(nameof(values));
        int n = values[0], take = values[^1], skip = values[^2];
        int afterId = values[0], afterLine = values[1];
        var customers = db.Set<Customer>().AsNoTracking();
        var orders = db.Set<Order>().AsNoTracking();
        var lines = db.Set<OrderLine>().AsNoTracking();
        var payments = db.Set<Payment>().AsNoTracking();
        var shipments = db.Set<Shipment>().AsNoTracking();
        return op switch {
            "R35" => Read((from o in orders
                           join l in lines on o.Id equals l.OrderId
                           where o.Id <= n
                           orderby l.Quantity descending, o.Id, l.LineNo
                           select new { OrderId = o.Id, l.LineNo, l.Quantity })
                          .Take(take), r => [r.OrderId, r.LineNo, r.Quantity]),
            "R36" => Read((from c in customers
                           join o in orders on c.Id equals o.CustomerId into joined
                           from o in joined.DefaultIfEmpty()
                           where c.Id <= n
                           orderby o.Id, c.Id
                           select new { CustomerId = c.Id, OrderId = (int?)o.Id })
                          .Skip(skip).Take(take), r => [r.CustomerId, r.OrderId]),
            "R37" => Read((from o in orders
                           join prior in orders on o.PreviousOrderId equals prior.Id into joined
                           from prior in joined.DefaultIfEmpty()
                           orderby prior.Id descending, o.Id
                           select new { OrderId = o.Id, PriorId = (int?)prior.Id })
                          .Skip(skip).Take(take), r => [r.OrderId, r.PriorId]),
            "R38" => Read((from o in orders
                           join l in lines on o.Id equals l.OrderId
                           join a in payments on o.Id equals a.OrderId into joined
                           from a in joined.DefaultIfEmpty()
                           orderby o.Id, l.LineNo, a.Id
                           select new { OrderId = o.Id, l.LineNo, PaymentId = (int?)a.Id })
                          .Skip(skip).Take(take), r => [r.OrderId, r.LineNo, r.PaymentId]),
            "R39" => Read((from o in orders
                           group o by o.CustomerId into g
                           where g.Count() >= n
                           orderby g.Key
                           select new { CustomerId = g.Key, Orders = g.Count() })
                          .Skip(skip).Take(take), r => [r.CustomerId, r.Orders]),
            "R40" => Read(orders.Select(o => o.PreviousOrderId).Distinct().OrderBy(x => x)
                          .Skip(skip).Take(take), value => [value]),
            "R41" => Read((from o in orders
                           where shipments.Any(s => s.OrderId == o.Id && s.DeliveredDay <= n)
                           orderby o.Id
                           select new { OrderId = o.Id })
                          .Skip(skip).Take(take), r => [r.OrderId]),
            "R42" => Read((from o in orders
                           join l in lines on o.Id equals l.OrderId
                           where o.Id > afterId || (o.Id == afterId && l.LineNo > afterLine)
                           orderby o.Id, l.LineNo
                           select new { OrderId = o.Id, l.LineNo, l.Quantity })
                          .Take(take), r => [r.OrderId, r.LineNo, r.Quantity]),
            "O42" => Read((from o in orders
                           join l in lines on o.Id equals l.OrderId
                           orderby o.Id, l.LineNo
                           select new { OrderId = o.Id, l.LineNo, l.Quantity })
                          .Skip(skip).Take(take), r => [r.OrderId, r.LineNo, r.Quantity]),
            _ => throw new ArgumentException(nameof(op))
        };
    }

    sealed class PageBinds(string op, int[] args, Capture capture) : SqlMapper.IDynamicParameters
    {
        public void AddParameters(IDbCommand command, SqlMapper.Identity identity)
        {
            var cmd = (SqlCommand)command;
            var roles = Roles(op);
            if (args.Length != roles.Length) throw new ArgumentException(op);
            for (int i = 0; i < args.Length; i++)
                cmd.Parameters.Add("@" + roles[i], SqlDbType.Int).Value = args[i];
            capture.Shape = PageShape(cmd, capture);
        }
    }

    public static async Task<List<object?[]>> PageDapper(SqlConnection sql, string op, int[] args,
        Capture capture, Action? first = null)
    {
        const string Page = " OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY";
        const string Items = " o.Id AS OrderId,l.LineNo,l.Quantity FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId";
        string text = op switch {
            "R35" => "SELECT TOP(@take)" + Items + " WHERE o.Id<=@n ORDER BY l.Quantity DESC,o.Id,l.LineNo",
            "R36" => "SELECT c.Id AS CustomerId,o.Id AS OrderId FROM dbo.Customers c LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId WHERE c.Id<=@n ORDER BY o.Id,c.Id" + Page,
            "R37" => "SELECT o.Id AS OrderId,p.Id AS PriorId FROM dbo.Orders o LEFT JOIN dbo.Orders p ON o.PreviousOrderId=p.Id ORDER BY p.Id DESC,o.Id" + Page,
            "R38" => "SELECT o.Id AS OrderId,l.LineNo,p.Id AS PaymentId FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId LEFT JOIN dbo.Payments p ON p.OrderId=o.Id ORDER BY o.Id,l.LineNo,p.Id" + Page,
            "R39" => "SELECT o.CustomerId,COUNT(*) AS Orders FROM dbo.Orders o GROUP BY o.CustomerId HAVING COUNT(*)>=@n ORDER BY o.CustomerId" + Page,
            "R40" => "SELECT DISTINCT o.PreviousOrderId FROM dbo.Orders o ORDER BY o.PreviousOrderId" + Page,
            "R41" => "SELECT o.Id AS OrderId FROM dbo.Orders o WHERE EXISTS (SELECT 1 FROM dbo.Shipments s WHERE s.OrderId=o.Id AND s.DeliveredDay<=@n) ORDER BY o.Id" + Page,
            "R42" => "SELECT TOP(@take)" + Items + " WHERE o.Id>@afterId OR (o.Id=@afterId AND l.LineNo>@afterLine) ORDER BY o.Id,l.LineNo",
            "O42" => "SELECT" + Items + " ORDER BY o.Id,l.LineNo" + Page,
            _ => throw new ArgumentException(op)
        };
        await using var reader = await sql.ExecuteReaderAsync(text, new PageBinds(op,args,capture));
        Metadata(reader, op);
        List<object?[]> rows = [];
        while (await reader.ReadAsync())
        {
            if (rows.Count == 0) first?.Invoke();
            var row = new object?[reader.FieldCount];
            for (int i = 0; i < row.Length; i++)
                row[i] = reader.IsDBNull(i) ? null : reader.GetInt32(i);
            rows.Add(row);
        }
        if (await reader.NextResultAsync()) throw new InvalidOperationException("Extra result set");
        return rows;
    }

    public static async Task RunPages(string mode, string path, DbContextOptions<Lab> options,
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
                !Roles(op).SequenceEqual(spec.GetProperty("params").Deserialize<string[]>()!) ||
                spec.GetProperty("comparison").GetString() != "ordered")
                throw new InvalidOperationException("Oracle does not match " + op);
            int[] args = item.GetProperty("args").Deserialize<int[]>()!;
            capture.OrderQuery = op;
            capture.Shape = null;
            capture.PageBindings = null;
            capture.PageCommands = 0;
            int before = capture.Verified;
            try
            {
                var rows = mode == "linq" ? await PageLinq(db, op, args) : await PageDapper(sql, op, args, capture);
                if (baseline || capture.Shape == null || capture.PageCommands != 1 ||
                    mode == "linq" && capture.Verified != before + 1)
                    throw new InvalidOperationException("Missing, duplicate or unexpected page in " + id);
                if (!JsonElement.DeepEquals(item.GetProperty("rows"), JsonSerializer.SerializeToElement(rows)))
                    throw new InvalidOperationException("Wrong result in " + id);
                var digest = Convert.ToHexStringLower(SHA256.HashData(JsonSerializer.SerializeToUtf8Bytes(rows)));
                Console.WriteLine(JsonSerializer.Serialize(new {
                    id, command = capture.Shape, binds = capture.PageBindings,
                    verifiedRows = rows.Count, metadata = true, digest
                }));
            }
            catch (SqlException e) when (baseline && e.Number == 50001 &&
                capture.Shape != null && capture.PageCommands == 1 && capture.Verified == before)
            {
                Console.WriteLine(JsonSerializer.Serialize(new {
                    id, command = capture.Shape, binds = capture.PageBindings, error = e.Number
                }));
            }
        }
    }
}
