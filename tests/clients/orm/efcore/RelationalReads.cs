using System.Data.Common;
using System.Text.Json;
using Dapper;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;

// External test application only. Never send migration or fixture DDL over TDS.
static class RelationalReads
{
    sealed record Area(int Id, int? RegionId, string? Code, bool? Active);
    internal record Input(string Id, string Op, JsonElement[] Args, JsonElement Rows);

    public static void Metadata(DbDataReader reader, string op)
    {
        var schema = reader.GetSchemaTable() ?? throw new InvalidOperationException("Missing schema");
        bool join = op is "inner" or "left", optional = op == "left";
        bool count = op.StartsWith("count_");
        if (reader.FieldCount != (join ? 4 : 1) || schema.Rows.Count != reader.FieldCount)
            throw new InvalidOperationException("Incorrect projection width");

        void Column(int i, string label, string type, bool nullable)
        {
            if (reader.GetName(i) != label || reader.GetDataTypeName(i) != type ||
                (bool)schema.Rows[i]["AllowDBNull"] != nullable ||
                type == "nvarchar" && (int)schema.Rows[i]["ColumnSize"] != 50)
                throw new InvalidOperationException($"Incorrect {op} metadata at {i}: " +
                    $"{reader.GetName(i)} {reader.GetDataTypeName(i)} nullable={schema.Rows[i]["AllowDBNull"]}");
        }
        Column(0, count ? "" : "Id", "int", count);
        if (join)
        {
            Column(1, "RegionId", "int", optional);
            Column(2, "Code", "nvarchar", optional);
            Column(3, "Active", "bit", optional);
        }
    }

    internal static async Task<List<object?[]>> Linq(Lab db, Input input)
    {
        var customers = db.Customers.AsNoTracking();
        var regions = db.Set<Region>().AsNoTracking();
        int n = input.Args.Length == 1 && input.Op != "name_eq" ? input.Args[0].GetInt32() : 0;
        if (input.Op == "count_all") return [[await customers.CountAsync()]];
        if (input.Op == "count_region") return [[await customers.CountAsync(c => c.RegionId == n)]];
        if (input.Op is "left" or "inner")
        {
            var rows = input.Op == "inner"
                ? customers.Join(regions, c => c.RegionId, r => (int?)r.Id,
                    (c, r) => new { c.Id, RegionId = (int?)r.Id, r.Code, Active = (bool?)r.Active })
                : customers.LeftJoin(regions, c => c.RegionId, r => (int?)r.Id,
                    (c, r) => new { c.Id, RegionId = (int?)r!.Id, r.Code, Active = (bool?)r.Active });
            var result = await rows.Where(row => row.Id <= n).OrderBy(row => row.Id).ToListAsync();
            return result.Select(row => new object?[] { row.Id, row.RegionId, row.Code, row.Active }).ToList();
        }
        var name = input.Op == "name_eq" ? input.Args[0].GetString() : null;
        var filtered = input.Op switch {
            "name_eq" => customers.Where(c => c.Name == name),
            "name_null" => customers.Where(c => c.Name == null),
            "name_not_null" => customers.Where(c => c.Name != null),
            _ => throw new ArgumentException(input.Id)
        };
        var ids = await filtered.OrderBy(c => c.Id).Select(c => c.Id).ToListAsync();
        return ids.Select(id => new object?[] { id }).ToList();
    }

    internal static async Task<List<object?[]>> DapperRead(SqlConnection sql, Input input, Action? firstRow = null)
    {
        const string Names = "SELECT c.Id FROM dbo.Customers AS c WHERE c.Name ";
        const string Count = "SELECT COUNT(*) FROM dbo.Customers AS c";
        const string Projection = "SELECT c.Id, r.Id AS RegionId, r.Code, r.Active FROM dbo.Customers AS c ";
        const string On = " JOIN dbo.Regions AS r ON c.RegionId = r.Id WHERE c.Id <= @n ORDER BY c.Id";
        var command = input.Op switch {
            "name_eq" => Names + "= @name ORDER BY c.Id",
            "name_null" => Names + "IS NULL ORDER BY c.Id",
            "name_not_null" => Names + "IS NOT NULL ORDER BY c.Id",
            "count_all" => Count,
            "count_region" => Count + " WHERE c.RegionId = @n",
            "inner" => Projection + "INNER" + On,
            "left" => Projection + "LEFT" + On,
            _ => throw new ArgumentException(input.Id)
        };
        object? args = input.Args.Length == 0 ? null : input.Op == "name_eq"
            ? new { name = input.Args[0].GetString() } : new { n = input.Args[0].GetInt32() };
        await using var reader = await sql.ExecuteReaderAsync(command, args);
        Metadata(reader, input.Op);
        List<object?[]> rows = [];
        if (input.Op is "left" or "inner")
        {
            var parse = reader.GetRowParser<Area>();
            while (await reader.ReadAsync())
            {
                if (rows.Count == 0) firstRow?.Invoke();
                var row = parse(reader);
                rows.Add([row.Id, row.RegionId, row.Code, row.Active]);
            }
        }
        else
        {
            while (await reader.ReadAsync())
            {
                if (rows.Count == 0) firstRow?.Invoke();
                rows.Add([reader.GetInt32(0)]);
            }
        }
        if (await reader.NextResultAsync()) throw new InvalidOperationException("Unexpected result set");
        return rows;
    }

    public static async Task Run(string mode, string file, DbContextOptions<Lab> options,
        string connectionString, Capture capture)
    {
        bool baseline = mode.StartsWith("baseline-");
        if (baseline) mode = mode["baseline-".Length..];
        using var json = JsonDocument.Parse(await File.ReadAllTextAsync(file));
        await using var db = new Lab(options);
        await using var sql = new SqlConnection(connectionString);
        if (mode == "linq") await db.Database.OpenConnectionAsync();
        else if (mode == "dapper") await sql.OpenAsync();
        else throw new ArgumentException(nameof(mode));
        foreach (var item in json.RootElement.GetProperty("cases").EnumerateArray())
        {
            var input = item.Deserialize<Input>(JsonSerializerOptions.Web)!;
            capture.Operation = input.Op;
            capture.Shape = null;
            var before = capture.Verified;
            try
            {
                var rows = mode == "linq" ? await Linq(db, input) : await DapperRead(sql, input);
                if (mode == "linq" && (capture.Verified != before + 1 || capture.Shape is null))
                    throw new InvalidOperationException("Missing LINQ command");
                if (!JsonElement.DeepEquals(input.Rows, JsonSerializer.SerializeToElement(rows)))
                    throw new InvalidOperationException("Unexpected rows " + input.Id);
                Console.WriteLine(JsonSerializer.Serialize(new {
                    id = input.Id, command = capture.Shape, verifiedRows = rows.Count, metadata = true
                }));
            }
            catch (SqlException e) when (baseline && e.Number == 50001)
            {
                Console.WriteLine(JsonSerializer.Serialize(new { id = input.Id, command = capture.Shape, error = e.Number }));
            }
        }
    }
}
