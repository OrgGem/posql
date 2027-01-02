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
    [] or ["--edges"] => false, ["--lab"] => true, _ => throw new ArgumentException("Usage: [--lab|--edges]")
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
DbContextOptions<Lab> Options(bool packed)
{
    var options = new DbContextOptionsBuilder<Lab>().UseSqlServer(connection, opt => {
        if (packed) opt.UseParameterizedCollectionMode(ParameterTranslationMode.Parameter);
    }).AddInterceptors(observer);
    if (!live) options.AddInterceptors(new Offline());
    return options.Options;
}
using var expanded = new Lab(Options(false));
using var packed = new Lab(Options(true));
if (live) await connection.OpenAsync();

async Task<object?[][]> Execute(int code, JsonElement input)
{
    var nullable = input[0].Deserialize<int?[]>()!;
    var customers = expanded.Set<Customer>().AsNoTracking();
    var orders = packed.Set<Order>().AsNoTracking();
    var lines = packed.Set<Line>().AsNoTracking();
    if (code is 73 or 74)
    {
        var selected = code == 73 ? customers.Where(c => nullable.Contains(c.RegionId))
                                  : customers.Where(c => !nullable.Contains(c.RegionId));
        var rows = await selected.OrderBy(c => c.Id).Select(c => new { c.Id, c.RegionId }).ToListAsync();
        return rows.Select(c => new object?[] { c.Id, c.RegionId }).ToArray();
    }
    if (code is 78 or 79)
    {
        var selected = code == 78 ? orders.Where(o => nullable.Contains(o.PreviousOrderId))
                                  : orders.Where(o => !nullable.Contains(o.PreviousOrderId));
        var rows = await selected.OrderBy(o => o.Id).Select(o => new { o.Id, o.PreviousOrderId }).ToListAsync();
        return rows.Select(o => new object?[] { o.Id, o.PreviousOrderId }).ToArray();
    }
    var ids = input[0].Deserialize<int[]>()!;
    if (code == 75)
    {
        var rows = await customers.Where(c => !ids.Contains(c.Id)).OrderBy(c => c.Id)
            .Select(c => new { c.Id, c.RegionId }).ToListAsync();
        return rows.Select(c => new object?[] { c.Id, c.RegionId }).ToArray();
    }
    if (code == 80)
    {
        var rows = await (from l in lines join o in orders on l.OrderId equals o.Id
                          where ids.Contains(o.CustomerId) orderby l.OrderId, l.LineNo
                          select new { l.OrderId, l.LineNo, o.CustomerId }).ToListAsync();
        return rows.Select(r => new object?[] { r.OrderId, r.LineNo, r.CustomerId }).ToArray();
    }
    if (code is 76 or 77)
    {
        var selected = code == 76 ? orders.Where(o => ids.Contains(o.Id))
                                  : orders.Where(o => !ids.Contains(o.CustomerId));
        var rows = await selected.OrderBy(o => o.Id).Select(o => new { o.Id, o.CustomerId }).ToListAsync();
        return rows.Select(o => new object?[] { o.Id, o.CustomerId }).ToArray();
    }
    throw new ArgumentOutOfRangeException(nameof(code));
}
// Provider boundaries. Only the normal 32 commands belong to the gateway matrix.
if (args is ["--edges"])
{
    foreach (var (length, padded) in new[] { (20,20), (21,30), (30,30), (31,40), (32,40), (33,40) })
    {
        observer.Id = $"padding-{length}";
        try
        {
            await Execute(75, JsonSerializer.SerializeToElement(new[] { Enumerable.Range(1,length).ToArray() }));
            throw new InvalidOperationException("Expected an intercepted command");
        }
        catch (Captured cmd)
        {
            using var parsed = JsonDocument.Parse(cmd.Line);
            var values = parsed.RootElement.GetProperty("binds").EnumerateArray()
                .Select(b => b.GetProperty("value").GetInt32()).ToArray();
            if (values.Length != padded || !values.SequenceEqual(Enumerable.Range(1,length).Concat(Enumerable.Repeat(length,values.Length-length))))
                throw new InvalidOperationException("Unexpected padding values");
            Console.WriteLine($"EF padding {length} -> {values.Length}");
        }
    }
    var start = observer.Calls;
    try
    {
        await Execute(78, JsonSerializer.SerializeToElement(new[] { new int?[] {101,null,101} }));
        throw new InvalidOperationException("Recheck EF JSON conversion on this provider");
    }
    catch (InvalidCastException) when (observer.Calls == start)
    {
        Console.WriteLine("EF nullable JSON: InvalidCastException before DbCommand interception");
    }
    return;
}

for (int i = 0; i < cases.GetArrayLength(); i++)
{
    int code = 73 + i / 4;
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
if (live) await connection.CloseAsync();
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
            precision = p.Precision, scale = p.Scale, value = p.Value == DBNull.Value ? null : p.Value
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
    protected override void OnModelCreating(ModelBuilder m)
    {
        m.Entity<Customer>().ToTable("Customers", "dbo");
        m.Entity<Order>().ToTable("Orders", "dbo");
        m.Entity<Line>().ToTable("OrderLines", "dbo").HasKey(l => new { l.OrderId, l.LineNo });
    }
}
sealed class Customer { public int Id { get; set; } public int? RegionId { get; set; } }
sealed class Order { public int Id { get; set; } public int CustomerId { get; set; } public int? PreviousOrderId { get; set; } }
sealed class Line { public int OrderId { get; set; } public int LineNo { get; set; } }
