using System.Data;
using System.Data.Common;
using System.Globalization;
using System.Text.Json;
using Dapper;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;

sealed class Product
{
    public int Id { get; set; }
    public long Sku { get; set; }
    public byte Tier { get; set; }
    public short? Stock { get; set; }
    public bool? Active { get; set; }
    public decimal Price { get; set; }
    public DateOnly? Published { get; set; }
    public DateTime Updated { get; set; }
    public Guid? ExternalId { get; set; }
    public byte[]? Tag { get; set; }
    public string? Label { get; set; }
    public float? Weight { get; set; }
    public double Ratio { get; set; }
}

// Application oracle for the synthetic lab. Never issue DDL or send a connection string to logs.
static class ProductReads
{
    static readonly CultureInfo Inv = CultureInfo.InvariantCulture;
    record Input(string Id, JsonElement[] Args, JsonElement Rows);
    internal record Query(string[] Columns, string[] Params);
    static readonly Dictionary<string, (string Type, bool Nullable)> Schema = new()
    {
        ["Id"] = ("int",false), ["Sku"] = ("bigint",false), ["Tier"] = ("tinyint",false),
        ["Stock"] = ("smallint",true), ["Active"] = ("bit",true), ["Price"] = ("decimal",false),
        ["Published"] = ("date",true), ["Updated"] = ("datetime2",false),
        ["ExternalId"] = ("uniqueidentifier",true), ["Tag"] = ("varbinary",true),
        ["Label"] = ("nvarchar",true), ["Weight"] = ("real",true), ["Ratio"] = ("float",false),
        ["Effective"] = ("varbinary",true), ["Wide"] = ("bigint",false),
        ["Quantity"] = ("smallint",true), ["State"] = ("int",false)
    };

    public static void Metadata(DbDataReader reader, string[] columns)
    {
        var schema = reader.GetSchemaTable() ?? throw new InvalidOperationException("Missing schema");
        if (schema.Rows.Count != columns.Length || reader.FieldCount != columns.Length)
            throw new InvalidOperationException("Invalid projection width");
        for (int i = 0; i < columns.Length; i++)
        {
            var name = columns[i];
            var (type, nullable) = Schema[name];
            var field = schema.Rows[i];
            if (reader.GetName(i) != name || reader.GetDataTypeName(i) != type ||
                (bool)field["AllowDBNull"] != nullable ||
                type == "varbinary" && (int)field["ColumnSize"] != 16 ||
                type == "nvarchar" && (int)field["ColumnSize"] != 80 ||
                type == "decimal" && (Convert.ToInt32(field["NumericPrecision"]) != 12 ||
                    Convert.ToInt32(field["NumericScale"]) != 2) ||
                type == "datetime2" && Convert.ToInt32(field["NumericScale"]) != 3)
                throw new InvalidOperationException($"Metadata mismatch for {name} at {i} " +
                    $"{reader.GetName(i)} {reader.GetDataTypeName(i)} nullable={field["AllowDBNull"]}");
        }
    }

    static object? Normalize(object? value, string column) => value switch {
        DBNull => null,
        long v => v.ToString(Inv),
        decimal v when decimal.Round(v,2) == v => v.ToString("F2", Inv),
        DateTime v when column == "Published" && v.TimeOfDay == TimeSpan.Zero => v.ToString("yyyy-MM-dd", Inv),
        DateTime v when v.Kind == DateTimeKind.Unspecified && v.Ticks % TimeSpan.TicksPerMillisecond == 0
            => v.ToString("yyyy-MM-dd'T'HH:mm:ss.fff", Inv),
        DateOnly v => v.ToString("yyyy-MM-dd", Inv),
        byte[] bytes => Convert.ToHexStringLower(bytes),
        Guid v => v.ToString("D"),
        decimal or DateTime => throw new InvalidOperationException("Lossy conversion"),
        _ => value
    };

    internal static async Task<List<object?[]>> Linq(Lab db, string op, JsonElement[] args, string[] columns)
    {
        var products = db.Set<Product>().AsNoTracking();
        async Task<List<object?[]>> Read<T>(IQueryable<T> query)
        {
            var fields = columns.Select(name => typeof(T).GetProperty(name)
                ?? throw new InvalidOperationException(name)).ToArray();
            var rows = await query.ToListAsync();
            return rows.Select(row => fields.Select(p => Normalize(p.GetValue(row),p.Name)).ToArray()).ToList();
        }
        switch (op)
        {
            case "R07":
                long sku = long.Parse(args[0].GetString()!, Inv);
                return await Read(products.Where(p => p.Sku == sku).OrderBy(p => p.Id)
                    .Select(p => new {p.Id, p.Sku, p.Tier, p.Stock, p.Active}));
            case "R08":
                decimal min = decimal.Parse(args[0].GetString()!, Inv);
                bool flag = args[1].GetBoolean();
                return await Read(products.Where(p => p.Price >= min && p.Active == flag).OrderBy(p => p.Id)
                    .Select(p => new {p.Id, p.Price, p.Active}));
            case "R09":
                DateOnly from = DateOnly.Parse(args[0].GetString()!, Inv);
                DateTime before = args[1].GetDateTime();
                return await Read(products.Where(p => p.Published >= from && p.Updated < before).OrderBy(p => p.Id)
                    .Select(p => new {p.Id, p.Published, p.Updated}));
            case "R10":
                var fallback = Convert.FromHexString(args[0].GetString()!);
                var guid = args[1].GetGuid();
                return await Read(products.Where(p => p.ExternalId == guid).OrderBy(p => p.Id)
                    .Select(p => new {p.Id, p.ExternalId, p.Tag, Effective = p.Tag ?? fallback}));
            case "R11":
                int[] ids = [args[0].GetInt32(), args[1].GetInt32(), args[2].GetInt32()];
                byte tier = args[3].GetByte();
                var found = await products.Where(p => ids.Contains(p.Id) && (p.Tier == tier || p.Active == null))
                    .OrderBy(p => p.Id).Select(p => p.Id).ToListAsync();
                return found.Select(id => new object?[] {id}).ToList();
            case "R12":
                short unit = args[0].GetInt16();
                int n = args[1].GetInt32();
                return await Read(products.Where(p => p.Id <= n).OrderBy(p => p.Id)
                    .Select(p => new {p.Id, Wide = (long)p.Id, Quantity = p.Stock ?? unit,
                        State = p.Active == true ? 1 : 0}));
            case "R13":
                var label = args[0].GetString();
                return await Read(products.Where(p => p.Label == label).OrderBy(p => p.Id)
                    .Select(p => new {p.Id, p.Label}));
            case "R14":
                float max = args[0].GetSingle();
                double lower = args[1].GetDouble();
                return await Read(products.Where(p => p.Weight <= max && p.Ratio >= lower).OrderBy(p => p.Id)
                    .Select(p => new {p.Id, p.Weight, p.Ratio}));
            default: throw new ArgumentException(op);
        }
    }

    public static object Shape(DbCommand command) => new {
        sql = command.CommandText,
        types = command.Parameters.Cast<SqlParameter>().Select(p => new {
            name = p.ParameterName, type = p.SqlDbType.ToString(), size = p.Size,
            precision = p.Precision, scale = p.Scale, nullable = p.IsNullable
        }).ToArray()
    };

    // Use Dapper's parameter extension so the exact SQL Server wire declarations are observable.
    sealed class Parameters(JsonElement[] values, string[] names, Capture capture) : SqlMapper.IDynamicParameters
    {
        public void AddParameters(IDbCommand command, SqlMapper.Identity identity)
        {
            var cmd = (SqlCommand)command;
            foreach (var (name, v) in names.Zip(values))
            {
                var p = name switch {
                    "sku" => new SqlParameter(name,SqlDbType.BigInt) {Value=long.Parse(v.GetString()!,Inv)},
                    "min" => new SqlParameter(name,SqlDbType.Decimal) {Value=decimal.Parse(v.GetString()!,Inv), Precision=12, Scale=2},
                    "flag" => new SqlParameter(name,SqlDbType.Bit) {Value=v.GetBoolean()},
                    "from" => new SqlParameter(name,SqlDbType.Date) {Value=v.GetDateTime()},
                    "before" => new SqlParameter(name,SqlDbType.DateTime2) {Value=v.GetDateTime(), Scale=3},
                    "fallback" => new SqlParameter(name,SqlDbType.VarBinary,16) {Value=Convert.FromHexString(v.GetString()!)},
                    "guid" => new SqlParameter(name,SqlDbType.UniqueIdentifier) {Value=v.GetGuid()},
                    "ids1" or "ids2" or "ids3" or "n" => new SqlParameter(name,SqlDbType.Int) {Value=v.GetInt32()},
                    "tier" => new SqlParameter(name,SqlDbType.TinyInt) {Value=v.GetByte()},
                    "unit" => new SqlParameter(name,SqlDbType.SmallInt) {Value=v.GetInt16()},
                    "label" => new SqlParameter(name,SqlDbType.NVarChar,80) {Value=v.GetString()},
                    "max" => new SqlParameter(name,SqlDbType.Real) {Value=v.GetSingle()},
                    "lower" => new SqlParameter(name,SqlDbType.Float) {Value=v.GetDouble()},
                    _ => throw new ArgumentException(name)
                };
                cmd.Parameters.Add(p);
            }
            capture.Shape = Shape(cmd);
        }
    }

    internal static async Task<List<object?[]>> DapperRead(SqlConnection sql, string op, Query query,
        JsonElement[] args, Capture capture, Action? firstRow = null)
    {
        var (projection, predicate) = op switch {
            "R07" => ("Id,Sku,Tier,Stock,Active", "Sku=@sku"),
            "R08" => ("Id,Price,Active", "Price>=@min AND Active=@flag"),
            "R09" => ("Id,Published,Updated", "Published>=@from AND Updated<@before"),
            "R10" => ("Id,ExternalId,Tag,COALESCE(Tag,@fallback) AS Effective", "ExternalId=@guid"),
            "R11" => ("Id", "Id IN (@ids1,@ids2,@ids3) AND (Tier=@tier OR Active IS NULL)"),
            "R12" => ("Id,CAST(Id AS bigint) AS Wide,COALESCE(Stock,@unit) AS Quantity," +
                "CASE WHEN Active=CAST(1 AS bit) THEN 1 ELSE 0 END AS State", "Id<=@n"),
            "R13" => ("Id,Label", "Label=@label"),
            "R14" => ("Id,Weight,Ratio", "Weight<=@max AND Ratio>=@lower"),
            _ => throw new ArgumentException(op)
        };
        string text = $"SELECT {projection} FROM dbo.Products WHERE {predicate} ORDER BY Id";
        await using var reader = await sql.ExecuteReaderAsync(text, new Parameters(args,query.Params,capture));
        Metadata(reader,query.Columns);
        List<object?[]> rows = [];
        while (await reader.ReadAsync())
        {
            if (rows.Count == 0) firstRow?.Invoke();
            rows.Add(query.Columns.Select((name,i) => Normalize(reader.GetValue(i),name)).ToArray());
        }
        if (await reader.NextResultAsync()) throw new InvalidOperationException("Unexpected additional result");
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
            var op = input.Id[..3];
            var query = json.RootElement.GetProperty("queries").GetProperty(op).Deserialize<Query>(JsonSerializerOptions.Web)!;
            capture.Products = query.Columns;
            capture.Shape = null;
            int before = capture.Verified;
            try
            {
                var rows = mode == "linq" ? await Linq(db,op,input.Args,query.Columns)
                    : await DapperRead(sql,op,query,input.Args,capture);
                if (capture.Shape == null || mode == "linq" && capture.Verified != before + 1)
                    throw new InvalidOperationException("Missing or duplicate command");
                if (!JsonElement.DeepEquals(input.Rows, JsonSerializer.SerializeToElement(rows)))
                    throw new InvalidOperationException($"Unexpected rows {input.Id}");
                Console.WriteLine(JsonSerializer.Serialize(new {
                    id = input.Id, command = capture.Shape, verifiedRows = rows.Count, metadata = true
                }));
            }
            catch (SqlException e) when (baseline && e.Number == 50001)
            {
                Console.WriteLine(JsonSerializer.Serialize(new {id=input.Id, command=capture.Shape, error=e.Number}));
            }
        }
    }
}
