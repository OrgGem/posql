using System.Data;
using System.Data.Common;
using System.Text.Json;
using Dapper;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;

sealed record ReadRow(int Id, string? Name);

// External application tests only. Never use a production connection or real customer data.
static class CatalogReads
{
    const string Select = "SELECT c.Id, c.Name FROM dbo.Customers AS c";
    const string ById = Select + " WHERE c.Id = @id";

    public static void VerifySchema(DbDataReader reader)
    {
        var table = reader.GetSchemaTable() ?? throw new InvalidOperationException("Missing schema");
        if (reader.FieldCount != 2 || table.Rows.Count != 2
            || reader.GetName(0) != "Id" || reader.GetFieldType(0) != typeof(int)
            || reader.GetDataTypeName(0) != "int" || (bool)table.Rows[0]["AllowDBNull"]
            || reader.GetName(1) != "Name" || reader.GetFieldType(1) != typeof(string)
            || reader.GetDataTypeName(1) != "nvarchar" || !(bool)table.Rows[1]["AllowDBNull"]
            || (int)table.Rows[1]["ColumnSize"] != 50)
            throw new InvalidOperationException("Unexpected column metadata");
    }

    public static async Task Run(string mode, string file, DbContextOptions<Lab> options,
        string connectionString, Capture capture)
    {
        await using var db = new Lab(options);
        await using var sql = new SqlConnection(connectionString);
        if (mode == "linq")
        {
            capture.CheckSchema = true;
            await db.Database.OpenConnectionAsync();
        }
        else
        {
            await sql.OpenAsync();
            if (mode == "guard") { await Guard(sql); return; }
            if (mode == "change") { await Change(sql); return; }
            if (mode != "dapper") throw new ArgumentException(nameof(mode));
        }
        using var cases = JsonDocument.Parse(await File.ReadAllTextAsync(file));
        foreach (var item in cases.RootElement.EnumerateArray())
        {
            string code = item.GetProperty("code").GetString()!;
            int[] args = item.GetProperty("args").Deserialize<int[]>()!;
            var expected = item.GetProperty("rows").EnumerateArray()
                .Select(r => new ReadRow(r[0].GetInt32(), r[1].GetString())).ToArray();
            List<ReadRow> rows;
            if (mode == "linq")
            {
                capture.Shape = null;
                int verified = capture.Verified;
                int id = args[0], n = args[^1], k = args[0];
                IQueryable<Customer> source = db.Customers.AsNoTracking();
                var query = code switch
                {
                    "R01" => source.Where(c => c.Id == id),
                    "R02" => source.OrderBy(c => c.Id).Take(n),
                    "R03" => source.OrderBy(c => c.Id).Skip(k).Take(n),
                    _ => throw new ArgumentException(nameof(code))
                };
                rows = await query.Select(c => new ReadRow(c.Id, c.Name)).ToListAsync();
                if (capture.Shape == null || capture.Verified != verified + 1)
                    throw new InvalidOperationException("Expected one actual LINQ read");
            }
            else
            {
                (string query, object parameters) = code switch
                {
                    "R01" => (ById, (object)new { id = args[0] }),
                    "R02" => ("SELECT TOP (@n) c.Id, c.Name FROM dbo.Customers AS c ORDER BY c.Id",
                        new { n = args[0] }),
                    "R03" => (Select + " ORDER BY c.Id OFFSET @k ROWS FETCH NEXT @n ROWS ONLY",
                        new { k = args[0], n = args[1] }),
                    _ => throw new ArgumentException(nameof(code))
                };
                await using var reader = await sql.ExecuteReaderAsync(query, parameters);
                VerifySchema(reader);
                var map = reader.GetRowParser<ReadRow>();
                rows = [];
                while (await reader.ReadAsync()) rows.Add(map(reader));
                if (await reader.NextResultAsync()) throw new InvalidOperationException("Extra result");
                capture.Shape = new { sql = query, types = args.Select(_ => "Int32") };
            }
            if (!rows.SequenceEqual(expected)) throw new InvalidOperationException($"Wrong rows in {code}");
            Console.WriteLine(JsonSerializer.Serialize(new {
                code, args, verifiedRows = rows.Count, metadata = true, command = capture.Shape
            }));
        }
    }

    static async Task Guard(SqlConnection sql)
    {
        string[] blocked = [
            Select + " WHERE c.sort_key = 2",
            Select + " ORDER BY c.SortKey",
            "SELECT c.sort_key FROM dbo.Customers AS c",
            "SELECT * FROM dbo.Customers",
            "SELECT x.Id FROM dbo.Customers AS c",
            "SELECT c.Id FROM public.customers AS c",
            Select + " WHERE c.Name = N'test'",
            Select + "; SELECT 1",
            "UPDATE dbo.Customers SET Id = Id",
            Select + " ORDER BY c.Id OFFSET 0 ROWS FETCH NEXT 0 ROWS ONLY"
        ];
        foreach (string query in blocked)
        {
            try { await sql.QueryAsync<int>(query); }
            catch (SqlException ex) when (ex.Number == 50001) { continue; }
            throw new InvalidOperationException("Expected unsupported read or write");
        }
        var row = await sql.QuerySingleAsync<ReadRow>(ById, new { id = 2 });
        if (row != new ReadRow(2, "Huế")) throw new InvalidOperationException("Session did not recover");
        Console.WriteLine(JsonSerializer.Serialize(new { rejected = blocked.Length, recovered = true }));
    }

    // The lab changes a fixture between reads on one warm session. Only fixed
    // commands are accepted, and no database connection details are printed.
    static async Task Change(SqlConnection sql)
    {
        while (await Console.In.ReadLineAsync() is string action)
        {
            if (action == "stop") return;
            if (action != "read") throw new ArgumentException(nameof(action));
            try
            {
                var row = await sql.QuerySingleAsync<ReadRow>(ById, new { id = 2 });
                Console.WriteLine(row switch {
                    { Id: 2, Name: "Huế" } => "original",
                    { Id: 2, Name: "Replacement" } => "replaced",
                    _ => throw new InvalidOperationException("Unexpected synthetic row")
                });
            }
            catch (SqlException ex) when (ex.Number == 50002) { Console.WriteLine("unavailable"); }
        }
    }
}
