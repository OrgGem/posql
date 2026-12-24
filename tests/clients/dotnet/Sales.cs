using Microsoft.Data.SqlClient;
using System.Data;
using System.Data.Common;
using System.Diagnostics;

// Independent SqlClient oracle for the opt-in sales profile. Only used on loopback.
internal static class Sales
{
    private const string From = " FROM dbo.Customers AS c INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId";
    private const string Fields = " o.Id AS OrderId, c.Id AS CustomerId, c.Name AS Name, " +
        "ISNULL(c.SortKey, 0) AS RankKey, o.Paid AS Paid";
    private const string ById = " ORDER BY o.Id ASC";
    private const string After = " WHERE o.Id > @after";
    internal const string First = "SELECT TOP (@take)" + Fields + From + ById;
    internal const string Next = "SELECT TOP (@take)" + Fields + From + After + ById;
    internal const string CountSql = "SELECT COUNT(*) AS Total" + From;
    private const string Version = "SELECT @@VERSION AS [Version]";
    private const string Database = "SELECT DB_NAME() AS [DatabaseName]";
    private const string On = "SET NOCOUNT ON";
    private const string Off = "SET NOCOUNT OFF";

    internal record Order(int Id, int Customer, string? Name, int Rank, bool? Paid);
    private static readonly Order[] Small = [
        new(10, 1, null, 0, true), new(20, 2, "Huế", 2, false), new(25, 2, "Huế", 2, null),
        new(40, 3, "Đà Nẵng", 1, true), new(60, 1, null, 0, null)
    ];

    internal static Order[] Large(int n, int first = 1) => Enumerable.Range(first, n).Select(i =>
    {
        int customer = (i + 1) / 2;
        return new Order(i, customer,
            customer switch { 1 => null, 2 => "Huế", 3 => "Đà Nẵng", _ => $"customer-{customer}" },
            customer switch { 1 => 0, 2 => 2, 3 => 1, _ => customer },
            (i % 3) switch { 1 => true, 2 => false, _ => null });
    }).ToArray();

    private static void Check(bool valid, string reason)
    {
        if (!valid) throw new InvalidDataException(reason);
    }

    private static SqlCommand Command(SqlConnection db, string sql, params (string Name, int? Value)[] args)
    {
        var cmd = new SqlCommand(sql, db);
        foreach (var (name, value) in args)
            cmd.Parameters.Add(name, SqlDbType.Int).Value = (object?)value ?? DBNull.Value;
        return cmd;
    }

    internal static async Task NoCount(SqlConnection db, bool on)
    {
        await using var cmd = new SqlCommand(on ? On : Off, db);
        await using var r = await cmd.ExecuteReaderAsync();
        Check(r.FieldCount == 0 && !await r.ReadAsync() && !await r.NextResultAsync(), "SET result");
    }

    private static async Task Identity(SqlConnection db, string sql, string name, string value)
    {
        await using var cmd = new SqlCommand(sql, db);
        await using var r = await cmd.ExecuteReaderAsync();
        var columns = r.GetColumnSchema();
        Check(columns.Count == 1 && r.GetName(0) == name && r.GetDataTypeName(0) == "nvarchar" &&
            columns[0].ColumnSize == 50 && columns[0].AllowDBNull == false, "identity metadata");
        Check(await r.ReadAsync() && r.GetString(0) == value && !await r.ReadAsync() &&
            !await r.NextResultAsync(), "identity data");
    }

    private static async Task Count(SqlConnection db, int expected, bool filtered = false, int? after = null)
    {
        await using var cmd = filtered ? Command(db, CountSql + After, ("@after", after)) : Command(db, CountSql);
        await using var r = await cmd.ExecuteReaderAsync();
        var columns = r.GetColumnSchema();
        Check(columns.Count == 1 && r.GetName(0) == "Total" && r.GetFieldType(0) == typeof(int) &&
              columns[0].AllowDBNull == true, "COUNT metadata");
        Check(await r.ReadAsync() && r.GetInt32(0) == expected && !await r.ReadAsync() &&
              !await r.NextResultAsync(), "COUNT data");
    }

    internal static void Schema(SqlDataReader r)
    {
        var cols = r.GetColumnSchema();
        Check(cols.Count == 5, "JOIN width");
        for (int i = 0; i < cols.Count; i++)
        {
            string name = i switch { 0 => "OrderId", 1 => "CustomerId", 2 => "Name", 3 => "RankKey", _ => "Paid" };
            Check(r.GetName(i) == name && cols[i].AllowDBNull == (i is 2 or 4) &&
                r.GetFieldType(i) == (i == 2 ? typeof(string) : i == 4 ? typeof(bool) : typeof(int)) &&
                r.GetDataTypeName(i) == (i == 2 ? "nvarchar" : i == 4 ? "bit" : "int"), "JOIN metadata");
        }
        Check(cols[2].ColumnSize == 50, "JOIN Name width");
        Check(cols[0].ColumnSize == 4 && cols[1].ColumnSize == 4 && cols[3].ColumnSize == 4 &&
            cols[4].ColumnSize == 1, "JOIN integer and bit width");
    }

    // Checkpoint only escapes after the entire reader has closed without error.
    private static async Task<int?> Page(SqlConnection db, Order[] expected, int offset, int take,
        int? after = null, bool nullCursor = false, bool literal = false, Samples? samples = null, int index = 0,
        Action? observed = null)
    {
        long start = Stopwatch.GetTimestamp();
        bool next = after.HasValue || nullCursor;
        string sql = next ? Next : First;
        if (literal) sql = sql.Replace("(@take)", "(2)");
        await using var cmd = new SqlCommand(sql, db);
        if (next) cmd.Parameters.Add("@after", SqlDbType.Int).Value = (object?)after ?? DBNull.Value;
        if (!literal) cmd.Parameters.Add("@take", SqlDbType.Int).Value = take;
        int? checkpoint = null;
        await using (var r = await cmd.ExecuteReaderAsync())
        {
            Schema(r);
            int length = Math.Min(take, expected.Length - offset);
            for (int i = 0; i < length; i++)
            {
                Check(await r.ReadAsync(), "short JOIN page");
                if (i == 0 && samples != null) samples.First[index].Add(Micros(start));
                Order row = expected[offset + i];
                Check(r.GetInt32(0) == row.Id && r.GetInt32(1) == row.Customer &&
                      (r.IsDBNull(2) ? null : r.GetString(2)) == row.Name && r.GetInt32(3) == row.Rank &&
                      (r.IsDBNull(4) ? (bool?)null : r.GetBoolean(4)) == row.Paid, "JOIN value or order");
                checkpoint = r.GetInt32(0);
                observed?.Invoke();
            }
            Check(!await r.ReadAsync() && !await r.NextResultAsync(), "extra JOIN row or result");
        }
        samples?.Page[index].Add(Micros(start));
        return checkpoint;
    }

    private static async Task Walk(SqlConnection db, Order[] expected, int size, Samples? samples = null)
    {
        long start = Stopwatch.GetTimestamp();
        await Count(db, expected.Length);
        samples?.Count.Add(Micros(start));
        int? last = null;
        for (int i = 0; ; i++)
        {
            int offset = Math.Min(expected.Length, i * size);
            last = await Page(db, expected, offset, size, last, samples: samples, index: i);
            if (!last.HasValue) break;
        }
        samples?.Walk.Add(Micros(start));
    }

    private static async Task Reject(SqlCommand cmd, int caseId, int number = 50001)
    {
        await using var owned = cmd;
        try
        {
            await using var r = await cmd.ExecuteReaderAsync();
            Check(!await r.ReadAsync(), $"case {caseId} unexpectedly returned data");
            await r.NextResultAsync();
        }
        catch (SqlException ex) when (ex.Number == number) { return; }
        throw new InvalidDataException($"unexpected success in case {caseId}");
    }

    private static async Task Legacy(SqlConnection db)
    {
        int i = 0;
        foreach (string s in new[] { Version, Database, "SELECT @@VERSION", "SELECT DB_NAME()", On, Off,
                                     First.Replace("@take", "2"), CountSql })
            await Reject(Command(db, s), ++i);
        await Reject(Command(db, First, ("@take", 2)), ++i);
        await Reject(Command(db, Next, ("@after", 20), ("@take", 2)), ++i);
        await Reject(Command(db, CountSql + After, ("@after", 20)), ++i);
    }

    private static async Task RejectMatrix(SqlConnection db)
    {
        await NoCount(db, true);
        await Barrier("NOCOUNT_ON");
        await Page(db, Small, 0, 2);
        int n = 0;
        foreach (string sql in new[] { "SET NOCOUNT MAYBE", On + "; SELECT 1", "SELECT DB_NAME(1)",
            Version + " FROM dbo.Customers", "SELECT SERVERPROPERTY('Edition')",
            "SET TRANSACTION ISOLATION LEVEL READ COMMITTED" })
            await Reject(Command(db, sql), ++n);
        await Reject(Command(db, Version, ("@extra", 1)), ++n);
        await Reject(Command(db, "SET /*unsupported*/ NOCOUNT ON"), ++n);
        foreach (string sql in new[] {
            First.Replace("INNER JOIN", "LEFT JOIN"), First.Replace("INNER JOIN", "CROSS JOIN").Replace(" ON c.Id = o.CustomerId", ""),
            First.Replace("c.Id = o.CustomerId", "c.Id = o.Id"), First.Replace(ById, " JOIN dbo.Orders AS b ON b.Id = o.Id" + ById),
            First.Replace("o.Id AS", "Id AS"), First.Replace("dbo.Orders", "dbo.Other"), First.Replace(ById, " ORDER BY c.Id ASC"),
            First.Replace("ISNULL(c.SortKey, 0)", "ISNULL(c.Name, N'')") })
            await Reject(Command(db, sql, ("@take", 2)), ++n);
        await Reject(Command(db, Next, ("@after", 20), ("@take", null)), ++n);
        await Reject(Command(db, Next, ("@after", 20), ("@take", 1001)), ++n);
        await Reject(Command(db, Next, ("@take", 2)), ++n);
        await Reject(Command(db, Next, ("@after", 20), ("@take", 2), ("@extra", 1)), ++n);
        foreach (string sql in new[] { CountSql.Replace("COUNT(*)", "COUNT(DISTINCT o.Id)"),
            CountSql.Replace("COUNT(*)", "COUNT(o.Id)"), CountSql + " GROUP BY c.Id",
            CountSql.Replace("COUNT(*)", "COUNT(*) OVER ()") })
            await Reject(Command(db, sql), ++n);
        Check(n == 24, "rejection corpus");
        await Page(db, Small, 0, 2);
    }

    private static async Task Sessions(SqlConnection x, string connection)
    {
        await using var y = new SqlConnection(connection);
        await y.OpenAsync();
        await Identity(x, Version, "Version", "PoSQL TDS 7.4");
        await Identity(x, Database, "DatabaseName", "Sales");
        await Identity(x, "select @@version;", "", "PoSQL TDS 7.4");
        await Identity(x, "select DB_NAME()", "", "Sales");
        await NoCount(x, true);
        await NoCount(x, true);
        await Task.WhenAll(Page(x, Small, 0, 2), Page(y, Small, 0, 2));
        await Reject(Command(x, "SET NOCOUNT MAYBE"), 1);
        await Count(x, 5);
        await NoCount(x, false);
        await Page(x, Small, 0, 2);
        await NoCount(x, true);
        await x.CloseAsync();
        await using var z = new SqlConnection(connection);
        await z.OpenAsync();
        await Page(z, Small, 0, 2);
    }

    private static async Task Barrier(string step)
    {
        Console.WriteLine(step);
        Check(await Console.In.ReadLineAsync().WaitAsync(TimeSpan.FromSeconds(20)) == "CONTINUE", step);
    }

    internal static async Task Run(string connection, string[] args, Func<SqlConnection, Task> closed)
    {
        if (args is ["sales", "load", _, _, _, _])
        {
            await Load(connection, int.Parse(args[2]), int.Parse(args[3]), int.Parse(args[4]), int.Parse(args[5]));
            return;
        }
        await using var db = new SqlConnection(connection);
        await db.OpenAsync();
        switch (args)
        {
            case ["sales", "sessions"]: await Sessions(db, connection); break;
            case ["sales", "reject"]: await RejectMatrix(db); break;
            case ["sales", "legacy"]: await Legacy(db); break;
            case ["sales", "small"]:
                await Walk(db, Small, 2);
                await Page(db, Small, 0, 2, literal: true);
                await Page(db, Small, 2, 2, 20, literal: true);
                await Page(db, Small, 0, 0);
                await Page(db, [], 0, 2, nullCursor: true);
                await Count(db, 3, true, 20);
                await Count(db, 0, true, 60);
                await Count(db, 0, true, null);
                break;
            case ["sales", "first256"]: await Page(db, Large(2501), 0, 256); break;
            case ["sales", "restore"]: await Walk(db, Large(2501), 256); break;
            case ["sales", "large"]:
                foreach (int take in new[] { 256, 1000 }) await Walk(db, Large(2501), take);
                break;
            case ["sales", "boundary", "0" or "256" or "1001"]:
                await Walk(db, Large(int.Parse(args[2])), 256);
                break;
            case ["sales", "sparse"]:
                await Walk(db, [new(int.MinValue, 1, null, -7, null), new(-9, 1, null, -7, true),
                    new(0, 1, null, -7, false), new(int.MaxValue, 2, "Huế", 0, true)], 2);
                break;
            case ["sales", "change"]:
                var last = await Page(db, Small, 0, 2);
                await Barrier("CHANGE");
                await Page(db, [new(21, 2, "Đã đổi", 2, true), new(25, 2, "Đã đổi", 2, null)], 0, 2, last);
                await Count(db, 5);
                break;
            case ["sales", "denied"]:
                await Page(db, Small, 0, 2);
                await Barrier("REVOKE");
                await Reject(Command(db, First, ("@take", 0)), 1, 50002);
                await closed(db);
                break;
            case ["sales", "unicode"]:
                await Page(db, [Small[0], Small[1] with { Name = string.Concat(Enumerable.Repeat("🌊", 25)) }], 0, 2);
                break;
            case ["sales", "partial"]:
                int? checkpoint = null;
                int observed = 0;
                try
                {
                    checkpoint = await Page(db, Small, 0, 2, observed: () => observed++);
                    throw new InvalidDataException("expected failed second row");
                }
                catch (SqlException ex) when (ex.Number == 50002) { }
                Check(observed == 1 && checkpoint == null, "partial page advanced checkpoint");
                await closed(db);
                break;
            default: throw new InvalidDataException("unknown sales command");
        }
        Console.WriteLine($"PASS sales {args[1]}");
    }

    private static long Micros(long start) => Stopwatch.GetElapsedTime(start).Ticks / 10;

    private sealed class Samples(int pages)
    {
        public readonly List<long> Walk = new();
        public readonly List<long> Count = new();
        public readonly List<long>[] Page = Enumerable.Range(0, pages).Select(_ => new List<long>()).ToArray();
        public readonly List<long>[] First = Enumerable.Range(1, pages - 1).Select(_ => new List<long>()).ToArray();

        public void Write()
        {
            Console.WriteLine("walk " + string.Join(' ', Walk));
            Console.WriteLine("count " + string.Join(' ', Count));
            for (int i = 0; i < Page.Length; i++) Console.WriteLine($"page{i} " + string.Join(' ', Page[i]));
            for (int i = 0; i < First.Length; i++) Console.WriteLine($"first{i} " + string.Join(' ', First[i]));
        }
    }

    private static async Task Load(string connection, int count, int warm, int duration, int size)
    {
        Check(count is 1 or 10 && size is 256 or 1000 && warm > 0 && duration > 0, "load settings");
        var orders = Large(2501);
        var clients = Enumerable.Range(0, count).Select(_ => new SqlConnection(connection)).ToArray();
        async Task<Samples?> Measure(SqlConnection db, int seconds, bool record)
        {
            Samples? samples = record ? new(2500 / size + 2) : null;
            var timer = Stopwatch.StartNew();
            while (timer.Elapsed.TotalSeconds < seconds) await Walk(db, orders, size, samples);
            return samples;
        }
        try
        {
            await Task.WhenAll(clients.Select(db => db.OpenAsync()));
            Console.WriteLine("READY");
            Check(Console.ReadLine() == "GO", "warmup barrier");
            await Task.WhenAll(clients.Select(db => Measure(db, warm, false)));
            Console.WriteLine("WARMED");
            Check(Console.ReadLine() == "MEASURE", "measurement barrier");
            long start = Stopwatch.GetTimestamp();
            var results = await Task.WhenAll(clients.Select(db => Measure(db, duration, true)));
            Console.WriteLine($"FINISHED {Micros(start)}");
            Check(Console.ReadLine() == "DUMP", "report barrier");
            foreach (var samples in results) samples!.Write();
        }
        finally
        {
            foreach (var db in clients) await db.DisposeAsync();
        }
    }
}
