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
        public readonly List<long> First = [];
        public long Cold { get; private set; }
        long firstRead;

        // Dapper uses a live reader. EF's ToListAsync has no first-row signal.
        void FirstRow() => firstRead = Stopwatch.GetTimestamp();
        static long Microseconds(TimeSpan time) => Math.Max(1, time.Ticks / TimeSpan.TicksPerMicrosecond);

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

            Action onFirst = FirstRow;
            switch (op)
            {
                case "R06":
                    var left = new RelationalReads.Input("R06.02", "left", args, default);
                    capture.Operation = left.Op;
                    execute = linq
                        ? () => RelationalReads.Linq(db!, left)
                        : () => RelationalReads.DapperRead(sql, left, onFirst);
                    break;
                case "R12":
                    var product = new ProductReads.Query(["Id","Wide","Quantity","State"], ["unit","n"]);
                    capture.Products = product.Columns;
                    execute = linq
                        ? () => ProductReads.Linq(db!, op, args, product.Columns)
                        : () => ProductReads.DapperRead(sql, op, product, args, capture, onFirst);
                    break;
                case var _ when OrderReads.IsPage(op):
                    var values = args.Select(x => x.GetInt32()).ToArray();
                    capture.OrderQuery = op;
                    execute = linq
                        ? () => OrderReads.PageLinq(db!, op, values)
                        : () => OrderReads.PageDapper(sql, op, values, capture, onFirst);
                    break;
                default:
                    int n = args.Single().GetInt32();
                    capture.ExpectedN = n;
                    capture.OrderQuery = op;
                    bag = OrderReads.Bag(op);
                    execute = linq
                        ? () => OrderReads.Linq(db!, op, n)
                        : () => OrderReads.DapperRead(sql, op, n, capture, onFirst);
                    break;
            }
        }

        public async Task Read(object?[][] expected, bool measure)
        {
            firstRead = 0;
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
            if ((firstRead != 0) != (mode == "dapper" && rows.Count > 0))
                throw new InvalidOperationException("Unexpected first row signal");
            if (Cold == 0) Cold = Microseconds(elapsed);
            if (measure)
            {
                Samples.Add(Microseconds(elapsed));
                if (firstRead != 0) First.Add(Microseconds(Stopwatch.GetElapsedTime(start, firstRead)));
            }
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
            !int.TryParse(measure, out int seconds) || (seconds is < 1 or > 15 &&
             !(seconds == 30 && mode == "dapper" && sessions == 10 && warmSeconds == 5 &&
               code is "R12v4" or "R16v4" or "R16v5" or "R17v4")))
            throw new ArgumentException("Invalid benchmark settings");
        using var json = JsonDocument.Parse(await File.ReadAllTextAsync(file));
        var item = json.RootElement;
        var op = code switch {
            "R06v3" => "R06",
            "R12v3" or "R12v4" or "R12v5" => "R12",
            "R16v4" or "R16v5" or "R16v6" => "R16",
            "R17v4" or "R17v5" => "R17",
            _ => code
        };
        if (item.GetProperty("id").GetString() != op) throw new InvalidOperationException("Mismatched case");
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
            var result = new Dictionary<string, object> {
                ["elapsed_us"] = elapsed, ["samples_us"] = workers.SelectMany(w => w.Samples),
                ["workers"] = workers.Select(w => w.Samples.Count),
                ["cold_us"] = workers.Select(w => w.Cold)
            };
            if (mode == "dapper" && expected.Length != 0)
                result["first_us"] = workers.SelectMany(w => w.First);
            Console.WriteLine(JsonSerializer.Serialize(result));
        }
        finally
        {
            await Task.WhenAll(workers.Select(w => w.DisposeAsync().AsTask()));
        }
    }
}
