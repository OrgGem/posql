using System.Data.Common;
using System.Text.Json;
using Dapper;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;

sealed class ListReads : ReadObserver
{

    protected override void Schema(DbDataReader reader)
    {
        if (metadata is not null) throw new InvalidOperationException("Multiple result sets");
        var columns = reader.GetColumnSchema();
        if (columns.Any(c => c.DataTypeName != "int")) throw new InvalidOperationException("Expected integer");
        metadata = columns.Select(c => new object[] {
            c.ColumnName!, c.DataTypeName!, c.AllowDBNull!.Value,
            0, 0
        }).ToArray();
    }

    static async Task<object?[][]> Execute(Lab expanded, Lab packed, int code, JsonElement input)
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

    public async Task Run(string mode, string settings)
    {
        await using var connection = new SqlConnection(settings);
        await connection.OpenAsync();
        using var mapper = new GraphConnection(connection, Observe, Schema);
        Lab Context(bool packed)
        {
            var options = new DbContextOptionsBuilder<Lab>().UseSqlServer(connection, opt => {
                if (packed) opt.UseParameterizedCollectionMode(ParameterTranslationMode.Parameter);
            }).AddInterceptors(this);
            return new Lab(options.Options);
        }
        await using var expanded = Context(false);
        await using var packed = Context(true);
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
                    int code = int.Parse(id.AsSpan(1,2));
                    result = await Execute(expanded, packed, code, req.GetProperty("args"));
                    if (expanded.ChangeTracker.Entries().Any() || packed.ChangeTracker.Entries().Any()) throw new InvalidOperationException("Tracked projection");
                }
                else if (mode == "dapper")
                {
                    var sql = req.GetProperty("sql").GetString()!;
                    var p = new DynamicParameters();
                    foreach (var pair in req.GetProperty("params").EnumerateArray())
                    {
                        var name = pair[0].GetString()!;
                        if (pair[1].ValueKind == JsonValueKind.String)
                            p.Add(name, pair[1].GetString(), System.Data.DbType.String, size: 4000);
                        else
                            p.Add(name, pair[1].GetInt32());
                    }
                    result = mapper.Query(sql, p).Select(row =>
                        ((IDictionary<string,object?>)row).Values.Cast<int?>().ToArray()).ToArray();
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
}
