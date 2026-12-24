using System.Data;
using System.Data.Common;
using System.Diagnostics;
using Microsoft.Data.SqlClient;

// G6 local lab. The oracle is generated independently of the server and query text.
internal static class Pages
{
    private record Row(int Id, string? Name);
    private static Row Customer(int id) =>
        new(id, id switch { 1 => null, 2 => "Huế", 3 => "Đà Nẵng", _ => $"customer-{id}" });

    private static void Check(bool valid, string message)
    {
        if (!valid) throw new InvalidDataException(message);
    }

    private sealed class Samples(int pages)
    {
        public readonly List<long> Walk = new();
        public readonly List<long>[] Page = Enumerable.Range(0, pages).Select(_ => new List<long>()).ToArray();
        public readonly List<long>[] First = Enumerable.Range(1, pages - 1).Select(_ => new List<long>()).ToArray();

        public void Write()
        {
            Console.WriteLine("walk " + string.Join(' ', Walk));
            for (int i = 0; i < Page.Length; i++)
            {
                Console.WriteLine($"page{i} " + string.Join(' ', Page[i]));
                if (i < First.Length) Console.WriteLine($"first{i} " + string.Join(' ', First[i]));
            }
        }
    }

    private static async Task<int?> ReadPage(SqlConnection db, int? last, int take, bool descending,
        bool parameter, Row[] expected, int offset, Samples? samples = null, int index = 0)
    {
        long start = Stopwatch.GetTimestamp();
        Check(take is >= 1 and <= 1000, "invalid page size");
        string top = parameter ? "@take" : take switch
        {
            256 => "256", 1000 => "1000", _ => throw new InvalidDataException("unknown baseline size")
        };
        string where = last.HasValue ? (descending ? " WHERE Id < @last" : " WHERE Id > @last") : "";
        string order = descending ? "DESC" : "ASC";
        string sql = $"SELECT TOP ({top}) Id, Name FROM dbo.Customers{where} ORDER BY Id {order}";
        await using var cmd = new SqlCommand(sql, db);
        // Reverse declaration order to exercise first-use binding on every later page.
        if (last is int key) cmd.Parameters.Add("@last", SqlDbType.Int).Value = key;
        if (parameter) cmd.Parameters.Add("@take", SqlDbType.Int).Value = take;
        int? next = null;
        await using (var rows = await cmd.ExecuteReaderAsync())
        {
            Check(rows.FieldCount == 2 && rows.GetName(0) == "Id" && rows.GetName(1) == "Name" &&
                rows.GetFieldType(0) == typeof(int) && rows.GetFieldType(1) == typeof(string), "page schema");
            var columns = rows.GetColumnSchema();
            Check(columns[0].AllowDBNull == false && columns[1].AllowDBNull == true &&
                columns[1].ColumnSize == 50 && rows.GetDataTypeName(1) == "nvarchar", "page metadata");
            int length = Math.Min(take, expected.Length - offset);
            for (int i = 0; i < length; i++)
            {
                Check(await rows.ReadAsync(), "short page");
                if (i == 0 && samples != null)
                    samples.First[index].Add(Stopwatch.GetElapsedTime(start).Ticks / 10);
                var row = expected[offset + i];
                int id = rows.GetInt32(0);
                Check(id == row.Id && (rows.IsDBNull(1) ? null : rows.GetString(1)) == row.Name,
                      "page content or order");
                next = id;
            }
            Check(!await rows.ReadAsync() && !await rows.NextResultAsync(), "extra row or result");
        }
        // No checkpoint escapes until the whole reader has closed successfully.
        samples?.Page[index].Add(Stopwatch.GetElapsedTime(start).Ticks / 10);
        return next;
    }

    private static async Task Walk(SqlConnection db, Row[] expected, int[] sizes, bool descending = false,
        bool parameter = true, Samples? samples = null, string? reconnect = null)
    {
        long start = Stopwatch.GetTimestamp();
        int offset = 0;
        int? last = null;
        for (int page = 0; page <= expected.Length; page++)
        {
            int take = sizes[Math.Min(page, sizes.Length - 1)];
            int? next = await ReadPage(db, last, take, descending, parameter, expected, offset, samples, page);
            if (!next.HasValue)
            {
                Check(offset == expected.Length, "premature end");
                samples?.Walk.Add(Stopwatch.GetElapsedTime(start).Ticks / 10);
                return;
            }
            last = next;
            offset += Math.Min(take, expected.Length - offset);
            if (page == 0 && reconnect != null)
            {
                await db.CloseAsync();
                db.ConnectionString = reconnect;
                await db.OpenAsync();
            }
        }
        throw new InvalidDataException("missing terminal page");
    }

    internal static async Task Run(string connection, string[] args)
    {
        if (args is ["pages", "load", "g5" or "g6", _, _, _, _])
        {
            await LoadPages(connection, args[2] == "g6", int.Parse(args[3]), int.Parse(args[4]),
                            int.Parse(args[5]), int.Parse(args[6]));
            return;
        }
        await using var db = new SqlConnection(connection);
        await db.OpenAsync();
        var customers = Enumerable.Range(1, 2501).Select(Customer).ToArray();
        switch (args)
        {
            case ["pages", "matrix"]:
                var reverse = customers.Reverse().ToArray();
                foreach (int size in new[] { 1, 16, 255, 256, 257, 1000 })
                {
                    await Walk(db, customers, [size]);
                    await Walk(db, reverse, [size], descending: true);
                    Console.WriteLine($"PASS PAGE-06 {size} both directions, {2500 / size + 2} requests each");
                }
                await Walk(db, customers, [16, 256, 1000], reconnect: connection);
                await using (var other = new SqlConnection(connection))
                {
                    await other.OpenAsync();
                    await Task.WhenAll(Walk(db, customers, [256]), Walk(other, reverse, [256], descending: true));
                }
                break;
            case ["pages", "first256"]:
                Check(await ReadPage(db, null, 256, false, true, customers, 0) == 256, "restored page");
                break;
            case ["pages", "restore"]:
                await Walk(db, customers, [256]);
                break;
            case ["pages", "literal"]:
                await Walk(db, customers, [256], parameter: false);
                break;
            case ["pages", "boundary", "0" or "256" or "512" or "1001"]:
                await Walk(db, customers[..int.Parse(args[2])], [256]);
                break;
            case ["pages", "sparse"]:
                var sparse = new[] { int.MinValue, -7, 0, 4, 9, int.MaxValue }.Select(Customer).ToArray();
                await Walk(db, sparse, [2]);
                Array.Reverse(sparse);
                await Walk(db, sparse, [2], descending: true);
                break;
            case ["pages", "live"]:
                int? last = await ReadPage(db, null, 2, false, true, [Customer(1), Customer(3)], 0);
                Console.WriteLine("CHANGE");
                Check(await Console.In.ReadLineAsync().WaitAsync(TimeSpan.FromSeconds(15)) == "CONTINUE", "live sync");
                last = await ReadPage(db, last, 2, false, true, [Customer(4), new(5, "Đã đổi")], 0);
                await ReadPage(db, last, 2, false, true, [], 0);
                break;
            case ["pages", "baseline"]:
                try
                {
                    await ReadPage(db, null, 2, false, true, customers, 0);
                    throw new InvalidDataException("baseline accepted TOP parameter");
                }
                catch (SqlException ex) when (ex.Number == 50001) { }
                await Walk(db, customers, [256], parameter: false);
                break;
            default:
                throw new InvalidDataException("unknown page check");
        }
        Console.WriteLine($"PASS pages {args[1]}");
    }

    private static async Task LoadPages(string connection, bool parameter, int count, int warm, int duration, int size)
    {
        Check(count is 1 or 10 && size is 256 or 1000 && warm > 0 && duration > 0, "load settings");
        var customers = Enumerable.Range(1, 2501).Select(Customer).ToArray();
        int[] sizes = [size];
        var clients = Enumerable.Range(0, count).Select(_ => new SqlConnection(connection)).ToArray();
        async Task<Samples?> Measure(SqlConnection db, int seconds, bool record)
        {
            Samples? samples = record ? new(2500 / size + 2) : null;
            var watch = Stopwatch.StartNew();
            while (watch.Elapsed.TotalSeconds < seconds)
                await Walk(db, customers, sizes, parameter: parameter, samples: samples);
            return samples;
        }

        try
        {
            await Task.WhenAll(clients.Select(db => db.OpenAsync()));
            Console.WriteLine("READY");
            Check(Console.ReadLine() == "GO", "barrier");
            await Task.WhenAll(clients.Select(db => Measure(db, warm, false)));
            Console.WriteLine("WARMED");
            Check(Console.ReadLine() == "MEASURE", "barrier");
            long start = Stopwatch.GetTimestamp();
            var results = await Task.WhenAll(clients.Select(db => Measure(db, duration, true)));
            Console.WriteLine($"FINISHED {Stopwatch.GetElapsedTime(start).Ticks / 10}");
            Check(Console.ReadLine() == "DUMP", "barrier");
            foreach (var samples in results) samples!.Write();
        }
        finally
        {
            foreach (var db in clients) await db.DisposeAsync();
        }
    }
}
