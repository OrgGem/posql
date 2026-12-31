using Dapper;
using System.Text.Json;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;

sealed class GraphReads : ReadObserver
{
    static void CheckTracking(GraphDb db, bool tracking, int code)
    {
        var entries = db.ChangeTracker.Entries().ToArray();
        if (!tracking && entries.Length != 0 || entries.Any(e => e.State != EntityState.Unchanged))
            throw new InvalidOperationException("Unexpected track state");
        if (!tracking) return;
        var customers = db.Set<Customer>().Local.ToDictionary(c => c.Id);
        var orders = db.Set<Order>().Local.ToDictionary(o => o.Id);
        var regions = db.Set<Region>().Local.ToDictionary(r => r.Id);
        foreach (var o in orders.Values)
            if (!ReferenceEquals(o.Customer, customers[o.CustomerId]) ||
                o.Customer.Orders.Count(x => ReferenceEquals(o, x)) != 1)
                throw new InvalidOperationException("Order identity or inverse");
        foreach (var c in customers.Values)
        {
            if (c.Orders.Any(o => !ReferenceEquals(o, orders[o.Id]) || !ReferenceEquals(o.Customer, c)))
                throw new InvalidOperationException("Collection identity");
            if (code == 60 && !ReferenceEquals(c.Region, c.RegionId is int id ? regions[id] : null))
                throw new InvalidOperationException("Region identity");
        }
    }

    static object?[] OrderRow(Order o) => [o.Id, o.CustomerId, o.PreviousOrderId];
    static object?[] CollectionRow(Customer c) => [c.Id, c.RegionId, c.Orders.Select(OrderRow).ToArray()];

    static async Task<object?[][]> Execute(GraphDb db, bool tracking, int code, JsonElement input)
    {
        var customers = (tracking ? db.Set<Customer>().AsTracking() : db.Set<Customer>().AsNoTracking()).AsSingleQuery();
        var orders = (tracking ? db.Set<Order>().AsTracking() : db.Set<Order>().AsNoTracking()).AsSingleQuery();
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

    sealed record CountRow(int Id, int OrderCount);
    sealed record FirstRow(int Id, int? FirstOrderId);

    static object?[][] Map(GraphConnection conn, int code, string sql, DynamicParameters p)
    {
        IEnumerable<object?[]> rows = code switch {
            55 => conn.Query<Order, Customer, object?[]>(sql,
                (o,c) => [o.Id, o.CustomerId, o.PreviousOrderId, c.Id, c.RegionId], p, splitOn: "Id"),
            >= 56 and <= 59 => conn.Query<Customer, Order, object?[]>(sql,
                (c,o) => [c.Id, c.RegionId, o?.Id, o?.CustomerId, o?.PreviousOrderId], p, splitOn: "Id"),
            60 => conn.Query<Order, Customer, Region, object?[]>(sql,
                (o,c,r) => [o.Id, o.CustomerId, o.PreviousOrderId, c.Id, c.RegionId, r?.Id, r?.Active],
                p, splitOn: "Id,Id"),
            61 => conn.Query<CountRow>(sql,p).Select(x => new object?[] {x.Id,x.OrderCount}),
            62 => conn.Query<FirstRow>(sql,p).Select(x => new object?[] {x.Id,x.FirstOrderId}),
            _ => throw new ArgumentException(nameof(code))
        };
        return rows.ToArray();
    }

    public async Task Run(string mode, string settings)
    {
        await using var connection = new SqlConnection(settings);
        await connection.OpenAsync();
        using var mapper = new GraphConnection(connection, Observe, Schema);
        var options = new DbContextOptionsBuilder<GraphDb>().UseSqlServer(connection)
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
                int[]? tracked = null;
                if (mode == "linq")
                {
                    await using var db = new GraphDb(options);
                    int code = int.Parse(id.AsSpan(1,2));
                    bool tracking = req.GetProperty("tracking").GetBoolean();
                    result = await Execute(db, tracking, code, req.GetProperty("args"));
                    CheckTracking(db, tracking, code);
                    tracked = [db.Set<Customer>().Local.Count, db.Set<Order>().Local.Count, db.Set<Region>().Local.Count];
                }
                else if (mode == "dapper")
                {
                    var sql = req.GetProperty("sql").GetString()!;
                    var p = new DynamicParameters();
                    foreach (var pair in req.GetProperty("params").EnumerateArray())
                        p.Add(pair[0].GetString()!, pair[1].GetInt32());
                    if (id.StartsWith('R'))
                        result = Map(mapper, int.Parse(id.AsSpan(1,2)), sql, p);
                    else
                    {
                        using var r = mapper.ExecuteReader(sql,p);
                        var rows = new List<object?[]>();
                        while (r.Read())
                            rows.Add(Enumerable.Range(0,r.FieldCount)
                                .Select(i => r.IsDBNull(i) ? null : r.GetValue(i)).ToArray());
                        if (r.NextResult()) throw new InvalidOperationException("Extra result set");
                        result = rows;
                    }
                }
                else throw new ArgumentException(nameof(mode));
                if (command == null || metadata == null) throw new InvalidOperationException("Missing command");
                Console.WriteLine(JsonSerializer.Serialize(new {id, command, metadata, result, tracked}));
            }
            catch (SqlException e) when (e.Number == 50001 && command != null && metadata == null)
            {
                Console.WriteLine(JsonSerializer.Serialize(new {id, command, error=e.Number}));
            }
        }
    }

    sealed class GraphDb(DbContextOptions<GraphDb> options) : DbContext(options)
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
}
