using System.Data.Common;
using System.Text.Json;
using Dapper;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;

sealed class ExpressionReads : ReadObserver
{
    int[] scales = [];

    protected override void Schema(DbDataReader reader)
    {
        if (metadata is not null) throw new InvalidOperationException("Multiple result sets");
        var columns = reader.GetColumnSchema();
        scales = columns.Select(c => c.NumericScale ?? 0).ToArray();
        metadata = columns.Select(c => new object[] {
            c.ColumnName!, c.DataTypeName!, c.AllowDBNull!.Value,
            c.DataTypeName == "decimal" ? c.NumericPrecision!.Value : 0,
            c.DataTypeName == "decimal" ? c.NumericScale!.Value : 0
        }).ToArray();
    }

    static string Money(decimal amount, int digits)
    {
        // A value outside the exact scale must fail, never be rounded into the expected value.
        if (decimal.Round(amount, digits) != amount) throw new InvalidOperationException("Scale loss");
        return amount.ToString("F" + digits, System.Globalization.CultureInfo.InvariantCulture);
    }

    static async Task<object?[][]> Execute(ExpressionDb db, int code, JsonElement input)
    {
        var products = db.Set<Product>().AsNoTracking();
        var lines = db.Set<Line>().AsNoTracking();
        var payments = db.Set<Payment>().AsNoTracking();
        var orders = db.Set<Order>().AsNoTracking();

        int n = input[0].GetInt32();
        var subset = products.Where(p => p.Id <= n).OrderBy(p => p.Id);
        if (code == 73)
        {
            var values = await products.Where(p => p.Id == n).OrderBy(p => p.Id)
                .Select(p => new { p.Id, Squared = p.Price * p.Price }).ToListAsync();
            return values.Select(p => new object?[] { p.Id, Money(p.Squared, 4) }).ToArray();
        }
        switch (code)
        {
            case 63:
            {
                var rows = await subset.Select(p => new { p.Id, p.Price }).ToListAsync();
                return rows.Select(p => new object?[] { p.Id, Money(p.Price, 2) }).ToArray();
            }
            case 64:
            {
                var rows = await subset.Select(p => new {
                    p.Id, Y = (int?)p.Published!.Value.Year, M = (int?)p.Published!.Value.Month,
                    D = (int?)p.Published!.Value.Day
                }).ToListAsync();
                return rows.Select(p => new object?[] { p.Id, p.Y, p.M, p.D }).ToArray();
            }
            case 65:
            {
                var rows = await products.Where(p => p.Updated.Year == n).OrderBy(p => p.Id)
                    .Select(p => new { p.Id, DayValue = p.Updated.Date }).ToListAsync();
                return rows.Select(p => {
                    if (p.DayValue.TimeOfDay != TimeSpan.Zero) throw new InvalidOperationException("Date");
                    return new object?[] { p.Id, p.DayValue.ToString("yyyy-MM-dd", System.Globalization.CultureInfo.InvariantCulture) };
                }).ToArray();
            }
            case 66:
            {
                var rows = await subset.Select(p => new {
                    p.Id, Days = EF.Functions.DateDiffDay(p.Published, DateOnly.FromDateTime(p.Updated))
                }).ToListAsync();
                return rows.Select(p => new object?[] { p.Id, p.Days }).ToArray();
            }
            case 67:
            {
                var rows = await subset.Select(p => new { p.Id, Twice = p.Price + p.Price }).ToListAsync();
                return rows.Select(p => new object?[] { p.Id, Money(p.Twice, 2) }).ToArray();
            }
            case 68:
            {
                var rows = await products.Where(p => p.Id <= n && p.Id != 5).OrderBy(p => p.Id)
                    .Select(p => new { p.Id, Squared = p.Price * p.Price }).ToListAsync();
                return rows.Select(p => new object?[] { p.Id, Money(p.Squared, 4) }).ToArray();
            }
            case 69:
            {
                var rows = await (from l in lines join p in products on l.ProductId equals p.Id
                                  where l.OrderId <= n orderby l.OrderId, l.LineNo
                                  select new { l.OrderId, l.LineNo, Total = l.Quantity * p.Price }).ToListAsync();
                return rows.Select(r => new object?[] { r.OrderId, r.LineNo, Money(r.Total, 4) }).ToArray();
            }
            case 70:
            {
                var rows = await payments.Where(p => p.Id <= n).OrderBy(p => p.Id)
                    .Select(p => new { p.Id, Net = p.Amount ?? 0m }).ToListAsync();
                return rows.Select(p => new object?[] { p.Id, Money(p.Net, 2) }).ToArray();
            }
            case 71:
            {
                var rows = await (from o in orders join pay in payments on o.Id equals pay.OrderId into groupRows
                                  from p in groupRows.DefaultIfEmpty()
                                  where o.Id <= n orderby o.Id, p.Id
                                  select new { o.Id, PaymentId = (int?)p.Id, Net = p.Amount ?? 0m }).ToListAsync();
                return rows.Select(r => new object?[] { r.Id, r.PaymentId, Money(r.Net, 2) }).ToArray();
            }
            case 72:
            {
                var rows = await (from l in lines join p in products on l.ProductId equals p.Id
                                  where l.OrderId <= n && p.Price + p.Price <= l.LineTotal
                                  orderby l.OrderId, l.LineNo
                                  select new { l.OrderId, l.LineNo, Difference = l.LineTotal - p.Price }).ToListAsync();
                return rows.Select(r => new object?[] { r.OrderId, r.LineNo, Money(r.Difference, 2) }).ToArray();
            }
            default: throw new ArgumentOutOfRangeException(nameof(code));
        }
    }
    public async Task Run(string mode, string settings)
    {
        await using var connection = new SqlConnection(settings);
        await connection.OpenAsync();
        using var mapper = new GraphConnection(connection, Observe, Schema);
        var options = new DbContextOptionsBuilder<ExpressionDb>().UseSqlServer(connection)
            .AddInterceptors(this).Options;
        while (await Console.In.ReadLineAsync() is string line)
        {
            using var json = JsonDocument.Parse(line);
            var req = json.RootElement;
            var id = req.GetProperty("id").GetString()!;
            command = metadata = null;
            try
            {
                object? result;
                if (mode == "linq")
                {
                    await using var db = new ExpressionDb(options);
                    int code = int.Parse(id.AsSpan(1,2));
                    result = await Execute(db, code, req.GetProperty("args"));
                    if (db.ChangeTracker.Entries().Any()) throw new InvalidOperationException("Tracked projection");
                }
                else if (mode == "dapper")
                {
                    var sql = req.GetProperty("sql").GetString()!;
                    var p = new DynamicParameters();
                    foreach (var pair in req.GetProperty("params").EnumerateArray())
                        p.Add(pair[0].GetString()!, pair[1].GetInt32());
                    result = mapper.Query(sql, p).Select(row => {
                        var values = ((IDictionary<string,object?>)row).Values.ToArray();
                        return values.Select((v,i) => v switch {
                            decimal amount => (object)Money(amount, scales[i]),
                            DateTime day when day.TimeOfDay == TimeSpan.Zero =>
                                day.ToString("yyyy-MM-dd", System.Globalization.CultureInfo.InvariantCulture),
                            null or int => v,
                            _ => throw new InvalidOperationException("Unexpected scalar type")
                        }).ToArray();
                    }).ToArray();
                }
                else throw new ArgumentException(nameof(mode));
                if (command == null || metadata == null) throw new InvalidOperationException("Missing command");
                Console.WriteLine(JsonSerializer.Serialize(new {id, command, metadata, result}));
            }
            catch (SqlException e) when (e.Number == 50001 && command != null && metadata == null)
            {
                Console.WriteLine(JsonSerializer.Serialize(new {id, command, error=e.Number}));
            }
        }
    }

    sealed class ExpressionDb(DbContextOptions<ExpressionDb> options) : DbContext(options)
    {
        protected override void OnModelCreating(ModelBuilder model)
        {
            model.Entity<Product>().ToTable("Products", "dbo");
            model.Entity<Product>().Property(p => p.Price).HasPrecision(12, 2);
            model.Entity<Product>().Property(p => p.Updated).HasPrecision(3);
            model.Entity<Line>().ToTable("OrderLines", "dbo").HasKey(l => new { l.OrderId, l.LineNo });
            model.Entity<Line>().Property(l => l.LineTotal).HasPrecision(12, 2);
            model.Entity<Payment>().ToTable("Payments", "dbo");
            model.Entity<Payment>().Property(p => p.Amount).HasPrecision(12, 2);
            model.Entity<Order>().ToTable("Orders", "dbo");
        }
    }

    sealed record Product(int Id, decimal Price, DateOnly? Published, DateTime Updated);
    sealed record Line(int OrderId, int LineNo, int ProductId, int Quantity, decimal LineTotal);
    sealed record Payment(int Id, int? OrderId, decimal? Amount);
    sealed record Order(int Id);
}
