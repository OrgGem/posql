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
if (cases.GetArrayLength() != 32 || (live && expected!.Length != 32))
    throw new InvalidOperationException("Expected 32 cases");
var observer = new Observer(expected);
var options = new DbContextOptionsBuilder<Lab>().UseSqlServer(connection).AddInterceptors(observer);
if (!live) options.AddInterceptors(new Offline());
using var db = new Lab(options.Options);
if (live) await db.Database.OpenConnectionAsync();
var customers = db.Set<Customer>().AsNoTracking().AsSingleQuery();
var orders = db.Set<Order>().AsNoTracking().AsSingleQuery();

// Serialize the actual graph after materialization, preserving all list positions.
static object?[] OrderRow(Order o) => [o.Id, o.CustomerId, o.PreviousOrderId];
static object?[] CollectionRow(Customer c) => [c.Id, c.RegionId, c.Orders.Select(OrderRow).ToArray()];

async Task<object?[][]> Execute(int code, JsonElement input)
{
    int n = input[0].GetInt32();
    switch (code)
    {
        case 55:
        {
            var rows = await orders.Where(o => o.Id <= n).OrderBy(o => o.Id)
                .Include(o => o.Customer).ToListAsync();
            return rows.Select(o => new object?[] {
                o.Id, o.CustomerId, o.PreviousOrderId, new object?[] { o.Customer.Id, o.Customer.RegionId }
            }).ToArray();
        }
        case 56:
        case 57:
        case 58:
        {
            var ordered = customers.OrderBy(c => c.Id);
            var parents = code switch {
                56 => ordered.Where(c => c.Id <= n),
                57 => ordered.Take(n),
                _ => ordered.Skip(n).Take(input[1].GetInt32())
            };
            var rows = await parents.Include(c => c.Orders.OrderByDescending(o => o.Id)).ToListAsync();
            return rows.Select(CollectionRow).ToArray();
        }
        case 59:
        {
            int floor = input[1].GetInt32();
            var rows = await customers.Where(c => c.Id <= n).OrderBy(c => c.Id)
                .Include(c => c.Orders.Where(o => o.Id >= floor).OrderByDescending(o => o.Id))
                .ToListAsync();
            return rows.Select(CollectionRow).ToArray();
        }
        case 60:
        {
            var rows = await orders.Where(o => o.Id <= n).OrderBy(o => o.Id)
                .Include(o => o.Customer).ThenInclude(c => c.Region).ToListAsync();
            return rows.Select(o => new object?[] {
                o.Id, o.CustomerId, o.PreviousOrderId, new object?[] { o.Customer.Id, o.Customer.RegionId,
                    o.Customer.Region is { } r ? new object[] { r.Id, r.Active } : null }
            }).ToArray();
        }
        case 61:
        {
            var rows = await customers.Where(c => c.Id <= n).OrderBy(c => c.Id)
                .Select(c => new { c.Id, OrderCount = c.Orders.Count() }).ToListAsync();
            return rows.Select(c => new object?[] { c.Id, c.OrderCount }).ToArray();
        }
        case 62:
        {
            var rows = await customers.Where(c => c.Id <= n).OrderBy(c => c.Id)
                .Select(c => new { c.Id, FirstOrderId = c.Orders.OrderBy(o => o.Id)
                    .Select(o => (int?)o.Id).FirstOrDefault() }).ToListAsync();
            return rows.Select(c => new object?[] { c.Id, c.FirstOrderId }).ToArray();
        }
        default: throw new ArgumentOutOfRangeException(nameof(code));
    }
}

for (int i = 0; i < cases.GetArrayLength(); i++)
{
    int code = 55 + i / 4;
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
        model.Entity<Order>().ToTable("Orders", "dbo")
            .HasOne(o => o.Customer).WithMany(c => c.Orders).HasForeignKey(o => o.CustomerId);
        model.Entity<Customer>().ToTable("Customers", "dbo")
            .HasOne(c => c.Region).WithMany().HasForeignKey(c => c.RegionId);
        model.Entity<Region>().ToTable("Regions", "dbo");
    }
}

sealed class Order
{
    public int Id { get; init; }
    public int CustomerId { get; init; }
    public int? PreviousOrderId { get; init; }
    public Customer Customer { get; set; } = null!;
}

sealed class Customer
{
    public int Id { get; init; }
    public int? RegionId { get; init; }
    public Region? Region { get; set; }
    public List<Order> Orders { get; } = [];
}

sealed record Region(int Id, bool Active);
