using Dapper;
using System.Data.Common;
using System.Text.Json;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;
using Microsoft.EntityFrameworkCore.Diagnostics;

// No production settings, no migrations. Execute only fixed reads on the temporary fixture.
static string Required(string name) => Environment.GetEnvironmentVariable(name) ?? throw new InvalidOperationException(name);
var settings = new SqlConnectionStringBuilder
{
    DataSource = $"tcp:127.0.0.1,{int.Parse(Required("POSQL_PORT"))}",
    InitialCatalog = "Sales",
    UserID = Required("POSQL_USER"),
    Password = Required("POSQL_PASSWORD"),
    Encrypt = SqlConnectionEncryptOption.Mandatory,
    TrustServerCertificate = false,
    MultipleActiveResultSets = false,
    Pooling = false,
    ConnectRetryCount = 0,
    ConnectTimeout = 8
};
if (args is ["bench94", .. var benchArgs])
{
    await Bench94.Run(benchArgs, settings.ConnectionString);
    return;
}
if (args is ["g910", var mode910])
{
    await new ListReads().Run(mode910, settings.ConnectionString);
    return;
}
if (args is ["g99", var client99])
{
    await new ExpressionReads().Run(client99, settings.ConnectionString);
    return;
}
if (args is ["g98", var client98])
{
    await new GraphReads().Run(client98, settings.ConnectionString);
    return;
}
if (args is ["g97", var client97])
{
    await new WorkflowReads().Run(client97, settings.ConnectionString);
    return;
}
var capture = new Capture();
var options = new DbContextOptionsBuilder<Lab>().UseSqlServer(settings.ConnectionString)
    .AddInterceptors(capture).Options;
if (args is ["g96", var client96, var cases96])
{
    await OrderReads.RunPages(client96, cases96, options, settings.ConnectionString, capture);
    return;
}
if (args is ["g94" or "g95", var client94, var cases94])
{
    await OrderReads.Run(client94, cases94, options, settings.ConnectionString, capture);
    return;
}
if (args is ["g93", var client93, var cases93])
{
    await ProductReads.Run(client93, cases93, options, settings.ConnectionString, capture);
    return;
}
if (args is ["g92", var client92, var cases92])
{
    await RelationalReads.Run(client92, cases92, options, settings.ConnectionString, capture);
    return;
}
// Keep the G9.0 diagnostic intact. G9.1 is a separate, failing-on-mismatch gate.
if (args is ["g91", var mode, var file])
{
    await CatalogReads.Run(mode, file, options, settings.ConnectionString, capture);
    return;
}
var id = 2;
var name = "synthetic-none";
await Check("raw-value", true, db => db.Database.SqlQueryRaw<int>("SELECT 1 AS [Value]").ToListAsync(), [1]);
await Check("raw-page", true, db => db.Database.SqlQueryRaw<int>(
    "SELECT TOP (3) Id AS [Value] FROM dbo.Customers ORDER BY Id").ToListAsync(), [1,2,3]);
await Check("raw-id", true, db => db.Database.SqlQueryRaw<int>(
    "SELECT Id AS [Value] FROM dbo.Customers WHERE Id = @id", new SqlParameter("@id", id))
    .ToListAsync(), [2]);
await Check("linq-id", false, db => db.Customers.Where(c => c.Id == id)
    .Select(c => c.Id).ToListAsync(), [2]);
await Check("linq-page", false, db => db.Customers.OrderBy(c => c.Id)
    .Take(3).Select(c => c.Id).ToListAsync(), [1,2,3]);
await Check("linq-offset", false, db => db.Customers.OrderBy(c => c.Id)
    .Skip(1).Take(2).Select(c => c.Id).ToListAsync(), [2,3]);
await Check("linq-string", false, db => db.Customers.Where(c => c.Name == name)
    .Select(c => c.Id).ToListAsync(), []);
await Check("linq-count", false, async db => [await db.Customers.CountAsync()], [10]);

await DapperRead("dapper-page", "SELECT TOP (3) Id AS [Value] FROM dbo.Customers ORDER BY Id", null, [1,2,3]);
await DapperRead("dapper-id", "SELECT Id AS [Value] FROM dbo.Customers WHERE Id = @id", new { id }, [2]);

async Task DapperRead(string label, string sql, object? args, int[] expected)
{
    await using var db = new SqlConnection(settings.ConnectionString);
    int? code = null;
    try
    {
        var rows = await db.QueryAsync<int>(sql, args);
        if (!rows.SequenceEqual(expected)) throw new InvalidOperationException($"Wrong result in {label}");
    }
    catch (SqlException ex)
    {
        code = ex.Number;
    }
    Console.WriteLine(JsonSerializer.Serialize(new {
        label, client = "Dapper", matched = code == null, error = code,
        command = new { sql, types = args == null ? Array.Empty<string>() : new[] { "Int32" } }
    }));
}

async Task Check(string label, bool handWritten, Func<Lab, Task<List<int>>> run, int[] expected)
{
    capture.Shape = null;
    await using var db = new Lab(options);
    int? code = null;
    try
    {
        var rows = await run(db);
        if (!rows.SequenceEqual(expected)) throw new InvalidOperationException($"Wrong result in {label}");
    }
    catch (SqlException ex)
    {
        code = ex.Number;
    }
    // The model, table, predicates and constants are synthetic. Never save parameter values.
    Console.WriteLine(JsonSerializer.Serialize(new {
        label, client = handWritten ? "EF Core raw" : "EF Core LINQ", matched = code == null, error = code, command = capture.Shape
    }));
}

sealed class Lab(DbContextOptions<Lab> options) : DbContext(options)
{
    public DbSet<Customer> Customers => Set<Customer>();
    protected override void OnModelCreating(ModelBuilder model)
    {
        model.Entity<Shipment>().ToTable("Shipments", "dbo");
        model.Entity<Order>().ToTable("Orders", "dbo");
        model.Entity<OrderLine>().ToTable("OrderLines", "dbo").HasKey(l => new { l.OrderId, l.LineNo });
        model.Entity<OrderLine>().Property(l => l.LineTotal).HasPrecision(12, 2);
        model.Entity<Payment>().ToTable("Payments", "dbo").Property(a => a.Amount).HasPrecision(12, 2);
        var product = model.Entity<Product>().ToTable("Products", "dbo");
        product.Property(p => p.Price).HasPrecision(12, 2);
        product.Property(p => p.Updated).HasPrecision(3);
        product.Property(p => p.Tag).HasMaxLength(16);
        product.Property(p => p.Label).HasMaxLength(80);
        model.Entity<Region>().ToTable("Regions", "dbo").HasKey(r => r.Id);
        model.Entity<Region>().Property(r => r.Code).HasMaxLength(50);
        model.Entity<Customer>().ToTable("Customers", "dbo").HasKey(c => c.Id);
        model.Entity<Customer>().Property(c => c.Name).HasMaxLength(50);
    }
}
sealed class Customer
{
    public int Id { get; set; }
    public string? Name { get; set; }
    public int? RegionId { get; set; }
}
sealed class Region
{
    public int Id { get; set; }
    public string Code { get; set; } = null!;
    public bool Active { get; set; }
}
sealed class Capture : DbCommandInterceptor
{
    public string? OrderQuery { get; set; }
    public object[][]? PageBindings { get; set; }
    public int PageCommands { get; set; }
    public int ExpectedN { get; set; }
    public object? Shape { get; set; }
    public string[]? Products { get; set; }
    public string? Operation { get; set; }
    public bool CheckSchema { get; set; }
    public int Verified { get; private set; }

    public override ValueTask<DbDataReader> ReaderExecutedAsync(
        DbCommand command, CommandExecutedEventData eventData, DbDataReader result,
        CancellationToken cancellationToken = default)
    {
        if (OrderQuery is string query)
        {
            OrderReads.Metadata(result, query);
            Verified++;
        }
        if (Products is not null)
        {
            ProductReads.Metadata(result, Products);
            Verified++;
        }
        if (Operation is string operation)
        {
            RelationalReads.Metadata(result, operation);
            Verified++;
        }
        if (CheckSchema)
        {
            CatalogReads.VerifySchema(result);
            Verified++;
        }
        return ValueTask.FromResult(result);
    }

    public override ValueTask<InterceptionResult<DbDataReader>> ReaderExecutingAsync(
        DbCommand command, CommandEventData data, InterceptionResult<DbDataReader> result,
        CancellationToken cancellationToken = default)
    {
        if (OrderQuery is not null)
        {
            Shape = OrderReads.IsPage(OrderQuery)
                ? OrderReads.PageShape(command, this)
                : OrderReads.Shape(command, ExpectedN);
            return ValueTask.FromResult(result);
        }
        Shape = Products is not null ? ProductReads.Shape(command) : new {
            sql = command.CommandText,
            types = command.Parameters.Cast<DbParameter>().Select(p => p.DbType.ToString()).ToArray()
        };
        return ValueTask.FromResult(result);
    }
}
