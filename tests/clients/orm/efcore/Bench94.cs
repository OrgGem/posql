using System.Diagnostics;
using System.Text.Json;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;

// Only invoked by the Rust lab runner. One persistent, unpooled connection per worker.
// Warmup, barrier waits and JSON output are outside the measured interval.
static class Bench94
{
    sealed class Worker(string connectionString, string mode) : IAsyncDisposable
    {
        readonly Capture capture = new();
        readonly SqlConnection sql = new(connectionString);
        Lab? db;
        bool bag;
        Func<Task<List<object?[]>>> execute = null!;
        public readonly List<long> Samples = [];

        public async Task Open(string op, JsonElement[] args)
        {
            bool linq = mode == "linq";
            if (linq)
            {
                var options = new DbContextOptionsBuilder<Lab>().UseSqlServer(connectionString)
                    .AddInterceptors(capture).Options;
                db = new Lab(options);
                await db.Database.OpenConnectionAsync();
            }
            else await sql.OpenAsync();

            switch (op)
            {
                case "R06":
                    var left = new RelationalReads.Input("R06.02", "left", args, default);
                    capture.Operation = left.Op;
                    execute = linq
                        ? () => RelationalReads.Linq(db!, left)
                        : () => RelationalReads.DapperRead(sql, left);
                    break;
                case "R12":
                    var product = new ProductReads.Query(["Id","Wide","Quantity","State"], ["unit","n"]);
                    capture.Products = product.Columns;
                    execute = linq
                        ? () => ProductReads.Linq(db!, op, args, product.Columns)
                        : () => ProductReads.DapperRead(sql, op, product, args, capture);
                    break;
                default:
                    int n = args.Single().GetInt32();
                    capture.ExpectedN = n;
                    capture.OrderQuery = op;
                    bag = OrderReads.Bag(op);
                    execute = linq
                        ? () => OrderReads.Linq(db!, op, n)
                        : () => OrderReads.DapperRead(sql, op, n, capture);
                    break;
            }
        }

        public async Task Read(object?[][] expected, bool measure)
        {
            var verified = capture.Verified;
            var start = Stopwatch.GetTimestamp();
            var rows = await execute();
            var elapsed = Stopwatch.GetElapsedTime(start);
            if (db != null && capture.Verified != verified + 1)
                throw new InvalidOperationException("Expected one LINQ command per iteration");
            if (rows.Count != expected.Length) throw new InvalidOperationException("Wrong result size");
            if (bag) rows.Sort(OrderReads.Compare);
            for (int i = 0; i < rows.Count; i++)
            {
                var row = rows[i];
                if (row.Length != expected[i].Length) throw new InvalidOperationException("Wrong column count");
                for (int j = 0; j < row.Length; j++)
                {
                    object? value = row[j] is short quantity ? (int)quantity : row[j];
                    if (!Equals(value, expected[i][j])) throw new InvalidOperationException("Wrong result value");
                }
            }
            if (measure) Samples.Add(Math.Max(1, elapsed.Ticks / TimeSpan.TicksPerMicrosecond));
        }

        public async ValueTask DisposeAsync()
        {
            if (db != null) await db.DisposeAsync();
            await sql.DisposeAsync();
        }
    }

    static object? Value(JsonElement field) => field.ValueKind switch {
        JsonValueKind.String => field.GetString(),
        JsonValueKind.Number => field.GetInt32(),
        JsonValueKind.True or JsonValueKind.False => field.GetBoolean(),
        JsonValueKind.Null => null,
        _ => throw new InvalidOperationException("Unsupported benchmark value")
    };

    static async Task WaitFor(string signal, string command)
    {
        Console.WriteLine(signal);
        if (await Console.In.ReadLineAsync() != command) throw new InvalidOperationException(command);
    }

    public static async Task Run(string[] argv, string connectionString)
    {
        if (argv is not [var mode, var code, var count, var warm, var measure, var file] ||
            mode is not ("linq" or "dapper") ||
            !int.TryParse(count, out int sessions) || sessions is not (1 or 10) ||
            !int.TryParse(warm, out int warmSeconds) || warmSeconds is < 1 or > 5 ||
            !int.TryParse(measure, out int seconds) || seconds is < 1 or > 15)
            throw new ArgumentException("Invalid benchmark settings");
        using var json = JsonDocument.Parse(await File.ReadAllTextAsync(file));
        var item = json.RootElement;
        var op = code[..3];
        if (item.GetProperty("id").GetString()![..3] != op) throw new InvalidOperationException("Mismatched case");
        var args = item.GetProperty("args").Deserialize<JsonElement[]>()!;
        var expected = item.GetProperty("rows").EnumerateArray()
            .Select(row => row.EnumerateArray().Select(Value).ToArray()).ToArray();
        if (OrderReads.Bag(op)) Array.Sort(expected, OrderReads.Compare);
        var workers = Enumerable.Range(0, sessions).Select(_ => new Worker(connectionString,mode)).ToArray();

        async Task<long> Phase(int duration, bool timed)
        {
            var ready = new TaskCompletionSource<long>(TaskCreationOptions.RunContinuationsAsynchronously);
            var limit = TimeSpan.FromSeconds(duration);
            var tasks = workers.Select(async worker =>
            {
                long start = await ready.Task;
                do { await worker.Read(expected, timed); }
                while (Stopwatch.GetElapsedTime(start) < limit);
            }).ToArray();
            var start = Stopwatch.GetTimestamp();
            ready.SetResult(start);
            await Task.WhenAll(tasks);
            return Stopwatch.GetElapsedTime(start).Ticks / TimeSpan.TicksPerMicrosecond;
        }
        try
        {
            await Task.WhenAll(workers.Select(async worker =>
            {
                await worker.Open(op, args);
                await worker.Read(expected, false);
            }));
            await WaitFor("READY", "GO");
            await Phase(warmSeconds, false);
            await WaitFor("WARMED", "MEASURE");
            var elapsed = await Phase(seconds, true);
            await WaitFor("FINISHED", "DUMP");
            Console.WriteLine(JsonSerializer.Serialize(new {
                elapsed_us = elapsed, samples_us = workers.SelectMany(w => w.Samples),
                workers = workers.Select(w => w.Samples.Count)
            }));
        }
        finally
        {
            await Task.WhenAll(workers.Select(w => w.DisposeAsync().AsTask()));
        }
    }
}
