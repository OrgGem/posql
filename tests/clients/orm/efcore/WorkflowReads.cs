using System.Data;
using System.Data.Common;
using System.Globalization;
using System.Text.Json;
using Dapper;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;
using Microsoft.EntityFrameworkCore.Diagnostics;

// Each process owns one TLS session. The orchestrator sends one application input
// at a time, so a later command can consume a value that actually came off TDS.
sealed class WorkflowReads : DbCommandInterceptor
{
    object? command, metadata;

    void Observe(DbCommand cmd)
    {
        if (command != null) throw new InvalidOperationException("More than one statement");
        var binds = cmd.Parameters.Cast<SqlParameter>().Select(p => new {
            name = "@" + p.ParameterName.TrimStart('@'), type = p.SqlDbType.ToString(),
            size = p.Size, precision = p.Precision, scale = p.Scale,
            value = p.Value is decimal n ? n.ToString("F2", CultureInfo.InvariantCulture) : p.Value
        }).ToArray();
        command = new { sql = cmd.CommandText.ReplaceLineEndings("\n"), binds };
    }

    void Schema(DbDataReader reader)
    {
        var rows = reader.GetSchemaTable()?.Rows ?? throw new InvalidOperationException("Missing metadata");
        metadata = Enumerable.Range(0,reader.FieldCount).Select(i => new object[] {
            reader.GetName(i), reader.GetDataTypeName(i), (bool)rows[i]["AllowDBNull"],
            reader.GetDataTypeName(i) == "nvarchar" ? (int)rows[i]["ColumnSize"] : 0
        }).ToArray();
    }

    public override ValueTask<InterceptionResult<DbDataReader>> ReaderExecutingAsync(
        DbCommand cmd, CommandEventData data, InterceptionResult<DbDataReader> result,
        CancellationToken token = default)
    {
        Observe(cmd);
        return ValueTask.FromResult(result);
    }

    public override ValueTask<DbDataReader> ReaderExecutedAsync(
        DbCommand cmd, CommandExecutedEventData data, DbDataReader result, CancellationToken token = default)
    {
        Schema(result);
        return ValueTask.FromResult(result);
    }

    static async Task<object?> Linq(Lab db, int code, JsonElement input)
    {
        var customers = db.Set<Customer>().AsNoTracking();
        var orders = db.Set<Order>().AsNoTracking();
        var lines = db.Set<OrderLine>().AsNoTracking();
        var products = db.Set<Product>().AsNoTracking();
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

    sealed class Parameters(DynamicParameters binds, WorkflowReads observer) : SqlMapper.IDynamicParameters
    {
        public void AddParameters(IDbCommand command, SqlMapper.Identity identity)
        {
            ((SqlMapper.IDynamicParameters)binds).AddParameters(command, identity);
            observer.Observe((SqlCommand)command);
        }
    }

    // The reader is sequential. Materialize each row once via Dapper's
    // constructor/scalar mapping before projecting the existing JSON shape.
    sealed record RegionRow(int Id, int? RegionId);
    sealed record NameRow(int Id, string? Name);
    sealed record BandRow(int Id, int Band);
    sealed record LinesRow(int CustomerId, int? Lines);
    sealed record OrdersRow(int CustomerId, int? Orders);
    sealed record CustomerOrderRow(int CustomerId, int OrderId);
    sealed record ProductRow(int OrderId, int LineNo, int ProductId);
    sealed record LastOrderRow(int OrderId, int? PreviousOrderId);
    sealed record CustomerRow(int Id, string? Name, int? RegionId);

    static Func<object?[]> Materializer(DbDataReader reader, int code)
    {
        Func<object?[]> Map<T>(Func<T, object?[]> project)
        {
            var parse = reader.GetRowParser<T>();
            return () => project(parse(reader));
        }
        return code switch {
            43 or 45 => Map<RegionRow>(x => [x.Id, x.RegionId]),
            44 => Map<NameRow>(x => [x.Id, x.Name]),
            46 => Map<bool>(x => [x]),
            47 => Map<int>(x => [x]),
            48 => Map<BandRow>(x => [x.Id, x.Band]),
            49 => Map<LinesRow>(x => [x.CustomerId, x.Lines]),
            50 => Map<OrdersRow>(x => [x.CustomerId, x.Orders]),
            51 => Map<CustomerOrderRow>(x => [x.CustomerId, x.OrderId]),
            52 => Map<ProductRow>(x => [x.OrderId, x.LineNo, x.ProductId]),
            53 => Map<LastOrderRow>(x => [x.OrderId, x.PreviousOrderId]),
            54 => Map<CustomerRow>(x => [x.Id, x.Name, x.RegionId]),
            _ => throw new ArgumentOutOfRangeException(nameof(code))
        };
    }

    async Task<List<object?[]>> DapperRead(SqlConnection connection, int code, JsonElement input, bool countCase)
    {
        int Number(int i = 0) => input[i].GetInt32();
        const string Page = " OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY";
        const string Lines = " FROM dbo.Orders o INNER JOIN dbo.OrderLines l ON o.Id=l.OrderId";
        const string Prefix = @" WHERE c.Name IS NOT NULL AND c.Name LIKE @prefix ESCAPE N'\'";
        var p = new DynamicParameters();
        if (code is 44 or 51)
        {
            string prefix = input[0].GetString()!.Replace(@"\", @"\\").Replace("%", @"\%")
                .Replace("[", @"\[").Replace("_", @"\_");
            p.Add("prefix", prefix + "%", DbType.String, size: 50);
        }
        if (code is 49 or 51)
        {
            if (code == 49) p.Add("minimum", Number());
            p.Add("skip", Number(1));
            p.Add("take", Number(2));
        }
        int[] ids = code == 43 ? input[0].Deserialize<int[]>()! : [];
        if (ids.Length > 0) p.Add("ids", ids);
        if (code == 45) p.Add("region", Number());
        if (code is 46 or 47 or 53 or 54) p.Add("cid", Number());
        if (code == 48) p.Add("pivot", Number(1));
        if (code is 48 or 50) p.Add("n", Number());
        if (code == 52)
        {
            p.Add("orderId", Number());
            p.Add("price", decimal.Parse(input[1].GetString()!, CultureInfo.InvariantCulture),
                  DbType.Decimal, precision: 12, scale: 2);
        }
        string text = code switch {
            43 => "SELECT Id,RegionId FROM dbo.Customers WHERE " +
                  (ids.Length == 0 ? "0=1" : "Id IN @ids") + " ORDER BY Id",
            44 => "SELECT c.Id,c.Name FROM dbo.Customers c" + Prefix + " ORDER BY c.Id",
            45 => "SELECT Id,RegionId FROM dbo.Customers WHERE RegionId<>@region OR RegionId IS NULL ORDER BY Id",
            46 => "SELECT CASE WHEN EXISTS (SELECT 1 FROM dbo.Orders WHERE CustomerId=@cid) THEN CAST(1 AS bit) ELSE CAST(0 AS bit) END",
            47 => "SELECT COUNT(*)" + Lines + " WHERE o.CustomerId=@cid",
            48 => "SELECT Id,CASE WHEN PreviousOrderId IS NULL THEN 0 WHEN PreviousOrderId<@pivot THEN 1 ELSE 2 END AS Band FROM dbo.Orders WHERE Id<=@n ORDER BY Id",
            49 => "SELECT o.CustomerId,COUNT(*) AS Lines" + Lines +
                  " GROUP BY o.CustomerId HAVING COUNT(*)>=@minimum ORDER BY o.CustomerId" + Page,
            50 => "SELECT c.Id AS CustomerId,COUNT(o.Id) AS Orders FROM dbo.Customers c LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId WHERE c.Id<=@n GROUP BY c.Id ORDER BY c.Id",
            51 => "SELECT c.Id AS CustomerId,o.Id AS OrderId FROM dbo.Customers c JOIN dbo.Orders o ON c.Id=o.CustomerId" +
                  Prefix + " ORDER BY c.Id,o.Id" + Page,
            52 => "SELECT l.OrderId,l.LineNo,l.ProductId FROM dbo.OrderLines l JOIN dbo.Products p ON l.ProductId=p.Id WHERE l.OrderId=@orderId AND p.Price>=@price ORDER BY l.LineNo",
            53 => "SELECT TOP(1) Id AS OrderId,PreviousOrderId FROM dbo.Orders WHERE CustomerId=@cid ORDER BY Id DESC",
            54 => "SELECT TOP(2) Id,Name,RegionId FROM dbo.Customers WHERE Id=@cid",
            _ => throw new ArgumentException(nameof(code))
        };
        if (countCase)
        {
            if (code != 50) throw new ArgumentException(nameof(countCase));
            text = text.Replace("COUNT(o.Id)", "COUNT(CASE WHEN o.Id IS NOT NULL THEN 1 END)");
        }
        await using var r = await connection.ExecuteReaderAsync(text, new Parameters(p, this));
        Schema(r);
        var materialize = Materializer(r, code);
        List<object?[]> result = [];
        while (await r.ReadAsync())
            result.Add(materialize());
        if (await r.NextResultAsync()) throw new InvalidOperationException("Extra result set");
        return result;
    }

    public async Task Run(string client, string connectionString)
    {
        await using var connection = new SqlConnection(connectionString);
        await using var db = new Lab(new DbContextOptionsBuilder<Lab>()
            .UseSqlServer(connection).AddInterceptors(this).Options);
        await connection.OpenAsync();
        while (await Console.In.ReadLineAsync() is string line)
        {
            using var json = JsonDocument.Parse(line);
            string id = json.RootElement.GetProperty("id").GetString()!;
            var input = json.RootElement.GetProperty("args");
            int code = int.Parse(id.AsSpan(1,2), CultureInfo.InvariantCulture);
            command = metadata = null;
            try
            {
                object? result = client switch {
                    "linq" => await Linq(db, code, input),
                    "dapper" => await DapperRead(connection, code, input,
                        json.RootElement.TryGetProperty("countCase", out var replay) && replay.GetBoolean()),
                    _ => throw new ArgumentException(nameof(client))
                };
                if (command == null || metadata == null) throw new InvalidOperationException("Missing command");
                Console.WriteLine(JsonSerializer.Serialize(new {id, command, metadata, result}));
            }
            catch (SqlException e) when (e.Number == 50001 && command != null && metadata == null)
            {
                Console.WriteLine(JsonSerializer.Serialize(new {id, command, error = e.Number}));
            }
        }
    }
}
