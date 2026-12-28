// External preflight only. Offline by default. --lab uses the disposable loopback fixture.
using System.Data;
using System.Data.Common;
using System.Globalization;
using System.Text.Json;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;
using Microsoft.EntityFrameworkCore.Diagnostics;

using var fixture = JsonDocument.Parse(File.ReadAllText("cases.json"));
var inputs = fixture.RootElement.GetProperty("cases").EnumerateArray()
    .ToDictionary(x => x.GetProperty("id").GetString()!, x => x.GetProperty("args"));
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
var observer = new Observer(live ? File.ReadAllLines("commands.jsonl") : null);
var options = new DbContextOptionsBuilder<Lab>().UseSqlServer(connection).AddInterceptors(observer);
if (!live) options.AddInterceptors(new Offline());
using var db = new Lab(options.Options);
if (live) await db.Database.OpenConnectionAsync();
var customers = db.Set<Customer>().AsNoTracking();
var orders = db.Set<Order>().AsNoTracking();
var lines = db.Set<OrderLine>().AsNoTracking();
var products = db.Set<Product>().AsNoTracking();

async Task<object?> Execute(int code, JsonElement input)
{
    int Number(int i = 0) => input[i].GetInt32();
    switch (code)
    {
        case 43:
        {
            var ids = input[0].Deserialize<List<int>>()!;
            return await customers.Where(c => ids.Contains(c.Id)).OrderBy(c => c.Id)
                .Select(c => new { c.Id, c.RegionId }).ToListAsync();
        }
        case 44:
        {
            string prefix = input[0].GetString()!;
            return await customers.Where(c => c.Name != null && c.Name.StartsWith(prefix)).OrderBy(c => c.Id)
                .Select(c => new { c.Id, c.Name }).ToListAsync();
        }
        case 45:
        {
            int region = Number();
            return await customers.Where(c => c.RegionId != region).OrderBy(c => c.Id)
                .Select(c => new { c.Id, c.RegionId }).ToListAsync();
        }
        case 46:
        {
            int cid = Number();
            return await orders.AnyAsync(o => o.CustomerId == cid);
        }
        case 47:
        {
            int cid = Number();
            return await (from o in orders
                   join l in lines on o.Id equals l.OrderId
                   where o.CustomerId == cid
                   select l).CountAsync();
        }
        case 48:
        {
            int n = Number(), pivot = Number(1);
            return await orders.Where(o => o.Id <= n).OrderBy(o => o.Id).Select(o => new {
                o.Id, Band = o.PreviousOrderId == null ? 0 : o.PreviousOrderId < pivot ? 1 : 2
            }).ToListAsync();
        }
        case 49:
        {
            int minimum = Number(), skip = Number(1), take = Number(2);
            return await (from o in orders
                   join l in lines on o.Id equals l.OrderId
                   group l by o.CustomerId into g
                   where g.Count() >= minimum
                   orderby g.Key
                   select new { CustomerId = g.Key, Lines = g.Count() })
                .Skip(skip).Take(take).ToListAsync();
        }
        case 50:
        {
            int n = Number();
            return await (from c in customers
                   join o in orders on c.Id equals o.CustomerId into joined
                   from o in joined.DefaultIfEmpty()
                   where c.Id <= n
                   group new { OrderId = (int?)o.Id } by c.Id into g
                   orderby g.Key
                   select new { CustomerId = g.Key, Orders = g.Count(x => x.OrderId != null) })
                .ToListAsync();
        }
        case 51:
        {
            string prefix = input[0].GetString()!;
            int skip = Number(1), take = Number(2);
            return await (from c in customers
                   join o in orders on c.Id equals o.CustomerId
                   where c.Name != null && c.Name.StartsWith(prefix)
                   orderby c.Id, o.Id
                   select new { CustomerId = c.Id, OrderId = o.Id })
                .Skip(skip).Take(take).ToListAsync();
        }
        case 52:
        {
            int oid = Number();
            decimal price = decimal.Parse(input[1].GetString()!, CultureInfo.InvariantCulture);
            return await (from l in lines
                   join p in products on l.ProductId equals p.Id
                   where l.OrderId == oid && p.Price >= price
                   orderby l.LineNo
                   select new { l.OrderId, l.LineNo, l.ProductId }).ToListAsync();
        }
        case 53:
        {
            int cid = Number();
            return await orders.Where(o => o.CustomerId == cid).OrderByDescending(o => o.Id)
                .Select(o => new { OrderId = o.Id, o.PreviousOrderId }).FirstOrDefaultAsync();
        }
        case 54:
        {
            int cid = Number();
            return await customers.Where(c => c.Id == cid).Select(c => new { c.Id, c.Name, c.RegionId })
                .SingleOrDefaultAsync();
        }
        default: throw new ArgumentOutOfRangeException(nameof(code));
    }
}

for (int code = 43; code <= 54; code++)
for (int variant = 1; variant <= 4; variant++)
{
    string id = $"R{code}.{variant:00}";
    observer.Id = id;
    try
    {
        var result = await Execute(code, inputs[id]);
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
    // Keep the connection open, waiting for the lab to check the counter delta.
    if (live && Console.ReadLine() != id)
        throw new InvalidOperationException("Missing lab receipt for " + id);
}
if (live) await db.Database.CloseConnectionAsync();
if (observer.Calls != 48 || inputs.Count != 48 || connection.State != ConnectionState.Closed)
    throw new InvalidOperationException("Expected 48 intercepted calls on a closed connection");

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

    private static object[] Bindings(DbCommand command) => command.Parameters.Cast<SqlParameter>().Select(p => new {
        name = p.ParameterName, type = p.SqlDbType.ToString(), size = p.Size,
        precision = p.Precision, scale = p.Scale,
        value = p.Value switch {
            int n => (object)n,
            string s => s,
            decimal d when decimal.Round(d, 2) == d => d.ToString("F2", CultureInfo.InvariantCulture),
            _ => throw new InvalidOperationException("Unexpected parameter")
        }
    }).ToArray();

    public override ValueTask<InterceptionResult<DbDataReader>> ReaderExecutingAsync(
        DbCommand cmd, CommandEventData data, InterceptionResult<DbDataReader> result,
        CancellationToken token = default)
    {
        var line = JsonSerializer.Serialize(new {
            id = Id, sql = cmd.CommandText.ReplaceLineEndings("\n"), binds = Bindings(cmd)
        });
        int index = Calls++;
        if (expected == null) throw new Captured(line);
        if (expected.Length != 48 || expected[index] != line)
            throw new InvalidOperationException("EF SQL or bind drift at " + Id);
        return ValueTask.FromResult(result);
    }
}

sealed class Lab(DbContextOptions<Lab> options) : DbContext(options)
{
    protected override void OnModelCreating(ModelBuilder model)
    {
        model.Entity<Customer>().ToTable("Customers", "dbo").Property(c => c.Name).HasMaxLength(50);
        model.Entity<Order>().ToTable("Orders", "dbo");
        model.Entity<OrderLine>().ToTable("OrderLines", "dbo").HasKey(l => new { l.OrderId, l.LineNo });
        model.Entity<Product>().ToTable("Products", "dbo").Property(p => p.Price).HasPrecision(12, 2);
    }
}

sealed record Customer(int Id, string? Name, int? RegionId);
sealed record Order(int Id, int CustomerId, int? PreviousOrderId);
sealed record OrderLine(int OrderId, int LineNo, int ProductId);
sealed record Product(int Id, decimal Price);
