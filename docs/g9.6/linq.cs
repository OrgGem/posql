// External EF Core probe, run only in a temporary project with the locked lab packages.
using System.Data;
using System.Data.Common;
using System.Text.Json;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;
using Microsoft.EntityFrameworkCore.Diagnostics;

using var fixture = JsonDocument.Parse(File.ReadAllText("cases.json"));
var inputs = fixture.RootElement.GetProperty("cases").EnumerateArray()
    .ToDictionary(x => x.GetProperty("id").GetString()!, x =>
        x.GetProperty("args").EnumerateArray().Select(y => y.GetInt32()).ToArray());
var blocks = File.ReadAllText("linq.md").ReplaceLineEndings("\n")
    .Split("```sql\n").Skip(1)
    .Select(s => s.Split("\n```")[0].Split('\n', 2))
    .ToDictionary(parts => parts[0].Split(' ')[1], parts => (Label: parts[0], Sql: parts[1]));
int parameters = 0;
var observer = new CommandObserver();
using var connection = new SqlConnection();
using var db = new Lab(new DbContextOptionsBuilder<Lab>().UseSqlServer(connection)
    .AddInterceptors(new Offline(), observer).Options);
var customers = db.Set<Customer>().AsNoTracking();
var orders = db.Set<Order>().AsNoTracking();
var lines = db.Set<OrderLine>().AsNoTracking();
var payments = db.Set<Payment>().AsNoTracking();
var shipments = db.Set<Shipment>().AsNoTracking();

async Task Observe<T>(string id, IQueryable<T> query, int[] expected)
{
    string preview = query.ToQueryString();
    using var command = query.CreateDbCommand();
    var before = Signature.Read(command);
    if (!preview.EndsWith(before.Sql, StringComparison.Ordinal))
        throw new InvalidOperationException($"SQL preview mismatch in {id}");
    try {
        await query.ToListAsync();
        throw new InvalidOperationException($"Unexpected execution in {id}");
    }
    catch (CommandReady e) {
        if (e.Observed.Sql != before.Sql || !e.Observed.Bindings.SequenceEqual(before.Bindings) ||
            !expected.SequenceEqual(e.Observed.Bindings.Select(b => b.Value)))
            throw new InvalidOperationException($"SQL or bind mismatch in {id}");
        string key = blocks.ContainsKey(id) ? id : id[..3];
        string names = string.Join(" ", before.Bindings.Select(b => b.Name + "=Int(0,0,0)"));
        if (blocks[key] != ($"-- {key} {names}", before.Sql.ReplaceLineEndings("\n")))
            throw new InvalidOperationException($"Changed SQL shape or parameter names in {id}");
        parameters += before.Bindings.Length;
        Console.WriteLine(JsonSerializer.Serialize(new { id, before.Sql, before.Bindings }));
    }
}

for (int code = 35; code <= 42; code++)
for (int variant = 1; variant <= 4; variant++) {
    string id = $"R{code}.{variant:00}";
    var values = inputs[id];
    int n = values[0], take = values[^1];
    int skip = code is 35 or 42 ? 0 : values[^2];
    int[] page = skip == take ? [skip] : [skip, take];
    switch (code)
    {
        case 35:
            await Observe(id, (from o in orders
                               join l in lines on o.Id equals l.OrderId
                               where o.Id <= n
                               orderby l.Quantity descending, o.Id, l.LineNo
                               select new { OrderId = o.Id, l.LineNo, l.Quantity })
                              .Take(take), [take, n]);
            break;
        case 36:
            await Observe(id, (from c in customers
                               join o in orders on c.Id equals o.CustomerId into joined
                               from o in joined.DefaultIfEmpty()
                               where c.Id <= n
                               orderby o.Id, c.Id
                               select new { CustomerId = c.Id, OrderId = (int?)o.Id })
                              .Skip(skip).Take(take), [n, ..page]);
            break;
        case 37:
            await Observe(id, (from o in orders
                               join prior in orders on o.PreviousOrderId equals prior.Id into joined
                               from prior in joined.DefaultIfEmpty()
                               orderby prior.Id descending, o.Id
                               select new { OrderId = o.Id, PriorId = (int?)prior.Id })
                              .Skip(skip).Take(take), page);
            break;
        case 38:
            await Observe(id, (from o in orders
                               join l in lines on o.Id equals l.OrderId
                               join a in payments on o.Id equals a.OrderId into joined
                               from a in joined.DefaultIfEmpty()
                               orderby o.Id, l.LineNo, a.Id
                               select new { OrderId = o.Id, l.LineNo, PaymentId = (int?)a.Id })
                              .Skip(skip).Take(take), page);
            break;
        case 39:
            await Observe(id, (from o in orders
                               group o by o.CustomerId into g
                               where g.Count() >= n
                               orderby g.Key
                               select new { CustomerId = g.Key, Orders = g.Count() })
                              .Skip(skip).Take(take), [n, ..page]);
            break;
        case 40:
            await Observe(id, orders.Select(o => o.PreviousOrderId).Distinct()
                              .OrderBy(x => x).Skip(skip).Take(take), page);
            break;
        case 41:
            await Observe(id, (from o in orders
                               where shipments.Any(s => s.OrderId == o.Id && s.DeliveredDay <= n)
                               orderby o.Id
                               select new { OrderId = o.Id })
                              .Skip(skip).Take(take), [n, ..page]);
            break;
        case 42:
            int afterId = values[0], afterLine = values[1];
            await Observe(id, (from o in orders
                               join l in lines on o.Id equals l.OrderId
                               where o.Id > afterId || (o.Id == afterId && l.LineNo > afterLine)
                               orderby o.Id, l.LineNo
                               select new { OrderId = o.Id, l.LineNo, l.Quantity })
                              .Take(take), [take, afterId, afterLine]);
            break;
    }
}
if (observer.Calls != 32 || inputs.Count != 32 || blocks.Count != 12 ||
    parameters != 76 || connection.State != ConnectionState.Closed)
    throw new InvalidOperationException("Expected 32 intercepted calls on a closed connection");

sealed class Offline : DbConnectionInterceptor
{
    public override ValueTask<InterceptionResult> ConnectionOpeningAsync(
        DbConnection connection, ConnectionEventData data, InterceptionResult result,
        CancellationToken token = default) => ValueTask.FromResult(InterceptionResult.Suppress());
}

sealed record Binding(string Name, int Value);
sealed record Signature(string Sql, Binding[] Bindings)
{
    public static Signature Read(DbCommand cmd) => new(cmd.CommandText,
        cmd.Parameters.Cast<SqlParameter>().Select(p =>
            p.SqlDbType == SqlDbType.Int && p.Value is int n &&
            (p.Size, p.Precision, p.Scale) == (0, 0, 0)
                ? new Binding(p.ParameterName, n)
                : throw new InvalidOperationException("Unexpected parameter")).ToArray());
}

sealed class CommandReady(Signature observed) : Exception
{
    public Signature Observed => observed;
}

sealed class CommandObserver : DbCommandInterceptor
{
    public int Calls { get; private set; }
    public override ValueTask<InterceptionResult<DbDataReader>> ReaderExecutingAsync(
        DbCommand cmd, CommandEventData data, InterceptionResult<DbDataReader> result,
        CancellationToken token = default)
    {
        Calls++;
        throw new CommandReady(Signature.Read(cmd));
    }
}

sealed class Lab(DbContextOptions<Lab> options) : DbContext(options)
{
    protected override void OnModelCreating(ModelBuilder m)
    {
        m.Entity<Customer>().ToTable("Customers", "dbo");
        m.Entity<Order>().ToTable("Orders", "dbo");
        m.Entity<OrderLine>().ToTable("OrderLines", "dbo").HasKey(l => new { l.OrderId, l.LineNo });
        m.Entity<Payment>().ToTable("Payments", "dbo");
        m.Entity<Shipment>().ToTable("Shipments", "dbo");
    }
}
sealed record Customer(int Id, int? RegionId);
sealed record Order(int Id, int CustomerId, int? PreviousOrderId);
sealed record OrderLine(int OrderId, int LineNo, int ProductId, int Quantity);
sealed record Payment(int Id, int? OrderId);
sealed record Shipment(int Id, int OrderId, int? DeliveredDay);
