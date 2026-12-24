using System.Data;
using System.Data.Common;
using System.Diagnostics;
using System.Security.Cryptography;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Unicode;
using Microsoft.Data.SqlClient;

// Loopback only. M reads exactly one full page per RPC, without a count or an empty page.
internal static class G8
{
    private sealed record Page(string Label, int? After, int Take, int Bytes, string Sha256);
    private static readonly Page[] Million = [
        new("first256", null, 256, 8009, "e0fe73106609e17a59c923b5d2a314c9966d541d3f8e00c53e998d0c1ad72e48"),
        new("first1000", null, 1000, 33554, "6371a8b9d715d52ce942e4f54639794d2484d29e66df337a02b40e76efdbd9f4"),
        new("middle256", 500000, 256, 11861, "81123456935b2de7b1347c4e98ecb3d5cd8aa9581c49b243067e60e7b95d54d5"),
        new("middle1000", 500000, 1000, 46333, "498e1dc23a75dfa0bdab068b5d9aa868049204ada1e4be01e0d8a292c7407d33")
    ];
    private static readonly JsonSerializerOptions Json = new() { Encoder = JavaScriptEncoder.Create(UnicodeRanges.All) };

    private static void Check(bool condition, string reason)
    {
        if (!condition) throw new InvalidDataException(reason);
    }

    internal static async Task Run(string connection, string[] args)
    {
        if (args is ["g8", "load", var count, var warm, var duration, var label])
        {
            var page = Million.SingleOrDefault(p => p.Label == label)
                ?? throw new InvalidDataException("unknown M page");
            await Load(connection, int.Parse(count), int.Parse(warm), int.Parse(duration), page);
            return;
        }
        Check(args is ["g8", "sort" or "million"], "unknown G8 command");
        await using var db = new SqlConnection(connection);
        await db.OpenAsync();
        if (args[1] == "sort")
        {
            await Sort(db, "SortKey ASC, Id DESC", [5, 1, 4, 6, 3, 2]);
            await Sort(db, "SortKey DESC, Id ASC", [2, 3, 6, 4, 1, 5]);
        }
        else
        {
            foreach (var page in Million)
            {
                using var data = new MemoryStream(page.Bytes);
                await Read(db, page, Expected(page), data: data);
                string hash = Convert.ToHexStringLower(SHA256.HashData(data.ToArray()));
                Check(data.Length == page.Bytes && hash == page.Sha256, "M page digest");
                Console.WriteLine($"HASH {page.Label} {data.Length} {hash}");
            }
        }
        Console.WriteLine($"PASS g8 {args[1]}");
    }

    private static async Task Sort(SqlConnection db, string order, int[] expected)
    {
        int?[] keys = [null, 2, 2, -1, null, 0];
        foreach (int take in new[] { 6, 3 })
        {
            string top = take == 3 ? " TOP (3)" : "";
            await using var cmd = new SqlCommand($"SELECT{top} Id, SortKey FROM dbo.Customers ORDER BY {order}", db);
            await using var reader = await cmd.ExecuteReaderAsync();
            var columns = reader.GetColumnSchema();
            Check(columns.Count == 2 && reader.GetName(0) == "Id" && reader.GetName(1) == "SortKey" &&
                columns[0].AllowDBNull == false && columns[1].AllowDBNull == true &&
                columns.All(c => c.ColumnSize == 4 && c.DataType == typeof(int) && c.DataTypeName == "int"),
                "SortKey metadata");
            for (int i = 0; i < take; i++)
            {
                Check(await reader.ReadAsync(), "short SortKey page");
                int? key = reader.IsDBNull(1) ? null : reader.GetInt32(1);
                Check(reader.GetInt32(0) == expected[i] && key == keys[expected[i] - 1], "SortKey value or order");
            }
            Check(!await reader.ReadAsync() && !await reader.NextResultAsync(), "extra SortKey row or result");
        }
    }

    private static Sales.Order[] Expected(Page page) => Sales.Large(page.Take, (page.After ?? 0) + 1);
    private static long Micros(long start) => Stopwatch.GetElapsedTime(start).Ticks / 10;

    private sealed class Samples
    {
        public readonly List<long> Page = new();
        public readonly List<long> First = new();

        public void Write()
        {
            string pages = string.Join(' ', Page);
            Console.WriteLine("walk " + pages);
            Console.WriteLine("page0 " + pages);
            Console.WriteLine("first0 " + string.Join(' ', First));
        }
    }

    private static async Task Read(SqlConnection db, Page page, Sales.Order[] expected,
        Samples? samples = null, MemoryStream? data = null)
    {
        long start = Stopwatch.GetTimestamp();
        await using var cmd = new SqlCommand(page.After.HasValue ? Sales.Next : Sales.First, db);
        if (page.After is int after) cmd.Parameters.Add("@after", SqlDbType.Int).Value = after;
        cmd.Parameters.Add("@take", SqlDbType.Int).Value = page.Take;
        await using (var reader = await cmd.ExecuteReaderAsync())
        {
            Sales.Schema(reader);
            for (int i = 0; i < page.Take; i++)
            {
                Check(await reader.ReadAsync(), "short M page");
                if (i == 0) samples?.First.Add(Micros(start));
                int id = reader.GetInt32(0), customer = reader.GetInt32(1), rank = reader.GetInt32(3);
                string? name = reader.IsDBNull(2) ? null : reader.GetString(2);
                bool? paid = reader.IsDBNull(4) ? null : reader.GetBoolean(4);
                var row = expected[i];
                Check(id == row.Id && customer == row.Customer && name == row.Name && rank == row.Rank &&
                    paid == row.Paid, "M value or order");
                // Hash the actual decoded values only in the separate functional run.
                if (data != null)
                {
                    JsonSerializer.Serialize(data, new object?[] { id, customer, name, rank, paid }, Json);
                    data.WriteByte((byte)'\n');
                }
            }
            Check(!await reader.ReadAsync() && !await reader.NextResultAsync(), "extra M row or result");
        }
        samples?.Page.Add(Micros(start));
    }

    private static async Task Load(string connection, int count, int warm, int duration, Page page)
    {
        Check(count is 1 or 10 && warm > 0 && duration > 0, "M load settings");
        var expected = Expected(page);
        var clients = Enumerable.Range(0, count).Select(_ => new SqlConnection(connection)).ToArray();
        async Task<Samples?> Measure(SqlConnection db, int seconds, bool record)
        {
            Samples? samples = record ? new() : null;
            var timer = Stopwatch.StartNew();
            while (timer.Elapsed.TotalSeconds < seconds) await Read(db, page, expected, samples);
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
