// External EF Core probe. Offline by default. --lab uses only the loopback fixture.
using System.Data;
using System.Data.Common;
using System.Text.Json;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;
using Microsoft.EntityFrameworkCore.Diagnostics;

using var fixture = JsonDocument.Parse(File.ReadAllText("cases.json"));
var cases = fixture.RootElement.GetProperty("cases");
bool live = args switch {
    [] => false, ["--lab"] => true, _ => throw new ArgumentException("Usage: [--lab]")
};
static string Required(string name) => Environment.GetEnvironmentVariable(name)
    ?? throw new InvalidOperationException("Missing lab configuration " + name);
using var connection = new SqlConnection();
if (live)
{
    connection.ConnectionString = new SqlConnectionStringBuilder {
        DataSource = $"tcp:127.0.0.1,{ushort.Parse(Required("POSQL_PORT"))}",
        InitialCatalog = "Sales", UserID = Required("POSQL_USER"), Password = Required("POSQL_PASSWORD"),
        Encrypt = SqlConnectionEncryptOption.Mandatory, TrustServerCertificate = false,
        MultipleActiveResultSets = false, Pooling = false, ConnectRetryCount = 0, ConnectTimeout = 8
    }.ConnectionString;
}
var expected = live ? File.ReadAllLines("commands.jsonl") : null;
if (cases.GetArrayLength() != 40 || (live && expected!.Length != 40))
    throw new InvalidOperationException("Expected 40 cases");
var observer = new Observer(expected);
var options = new DbContextOptionsBuilder<Lab>().UseSqlServer(connection).AddInterceptors(observer);
if (!live) options.AddInterceptors(new Offline());
using var db = new Lab(options.Options);
if (live) await db.Database.OpenConnectionAsync();
var products = db.Set<Product>().AsNoTracking();
var lines = db.Set<Line>().AsNoTracking();
var payments = db.Set<Payment>().AsNoTracking();
var orders = db.Set<Order>().AsNoTracking();

static string Money(decimal amount, int digits)
{
    // A value outside the exact scale must fail, never be rounded into the expected value.
    if (decimal.Round(amount, digits) != amount) throw new InvalidOperationException("Scale loss");
    return amount.ToString("F" + digits, System.Globalization.CultureInfo.InvariantCulture);
}

async Task<object?[][]> Execute(int code, JsonElement input)
{
    int n = input[0].GetInt32();
    var subset = products.Where(p => p.Id <= n).OrderBy(p => p.Id);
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
for (int i = 0; i < cases.GetArrayLength(); i++)
{
    int code = 63 + i / 4;
    string id = $"R{code}.{1 + i % 4:00}";
    if (cases[i].GetProperty("id").GetString() != id)
        throw new InvalidOperationException("Expected case " + id);
    observer.Id = id;
    try
    {
        var result = await Execute(code, cases[i].GetProperty("args"));
        if (!live) throw new InvalidOperationException("Missing intercepted command " + id);
        Console.WriteLine(JsonSerializer.Serialize(new { id, result }));
    }
    catch (Captured command) when (!live)
    {
        Console.WriteLine(command.Line);
    }
    catch (SqlException e) when (live && e.Number == 50001)
    {
        Console.WriteLine(JsonSerializer.Serialize(new { id, error = e.Number }));
    }
    if (observer.Calls != i + 1) throw new InvalidOperationException("Expected one command for " + id);
    // Allow the lab to check the executor counter while the connection stays open.
    if (live && Console.ReadLine() != id)
        throw new InvalidOperationException("Missing lab receipt for " + id);
}
if (live) await db.Database.CloseConnectionAsync();
if (connection.State != ConnectionState.Closed)
    throw new InvalidOperationException("Expected a closed connection");

sealed class Offline : DbConnectionInterceptor
{
    public override ValueTask<InterceptionResult> ConnectionOpeningAsync(
        DbConnection connection, ConnectionEventData data, InterceptionResult result,
        CancellationToken token = default) => ValueTask.FromResult(InterceptionResult.Suppress());
}

sealed class Captured(string line) : Exception
{
    public string Line => line;
}

sealed class Observer(string[]? expected) : DbCommandInterceptor
{
    public string Id { get; set; } = "";
    public int Calls { get; private set; }

    public override ValueTask<InterceptionResult<DbDataReader>> ReaderExecutingAsync(
        DbCommand cmd, CommandEventData data, InterceptionResult<DbDataReader> result,
        CancellationToken token = default)
    {
        var binds = cmd.Parameters.Cast<SqlParameter>().Select(p => new {
            name = p.ParameterName, type = p.SqlDbType.ToString(), size = p.Size,
            precision = p.Precision, scale = p.Scale, value = (int)p.Value
        });
        var line = JsonSerializer.Serialize(new {
            id = Id, sql = cmd.CommandText.ReplaceLineEndings("\n"), binds
        });
        int index = Calls++;
        if (expected == null) throw new Captured(line);
        if (expected[index] != line)
            throw new InvalidOperationException("EF SQL or bind drift at " + Id);
        return ValueTask.FromResult(result);
    }
}

sealed class Lab(DbContextOptions<Lab> options) : DbContext(options)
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
