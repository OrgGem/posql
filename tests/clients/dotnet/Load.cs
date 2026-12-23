using System.Diagnostics;
using Microsoft.Data.SqlClient;

// Driven by tests/load.py, using the same fixture and alternating query pair as pg_load.
internal static class Load
{
    private sealed record Fixture(int Rows, string Shape)
    {
        public string?[] Names { get; } = Enumerable.Range(1, Rows).Select(id => id switch
        {
            1 => null,
            2 => "Huế",
            3 => "Đà Nẵng",
            _ => Shape == "unicode" ? string.Concat(Enumerable.Repeat("😀", 25)) : $"customer-{id}"
        }).ToArray();
    }

    private sealed record Samples(List<long> Small, List<long> Large, List<long> First, List<long> Tail);

    public static async Task<int> RunAsync(string[] args)
    {
        try
        {
            int count = int.Parse(args[1]);
            var warmup = TimeSpan.FromSeconds(int.Parse(args[2]));
            var duration = TimeSpan.FromSeconds(int.Parse(args[3]));
            bool detailed = args.Length == 6;
            int rows = detailed ? int.Parse(args[4]) : 256;
            string shape = detailed ? args[5] : "names";
            if (rows is < 0 or > 1000 || shape is not ("names" or "id" or "unicode")) return 1;
            var fixture = new Fixture(rows, shape);
            var settings = new SqlConnectionStringBuilder
            {
                DataSource = $"tcp:127.0.0.1,{int.Parse(Environment.GetEnvironmentVariable("POSQL_PORT")!)}",
                InitialCatalog = "Sales",
                UserID = Environment.GetEnvironmentVariable("POSQL_USER"),
                Password = Environment.GetEnvironmentVariable("POSQL_PASSWORD"),
                Encrypt = SqlConnectionEncryptOption.Mandatory,
                TrustServerCertificate = false,
                MultipleActiveResultSets = false,
                Pooling = false,
                ConnectRetryCount = 0,
                ConnectTimeout = 8,
            };

            var clients = Enumerable.Range(0, count)
                .Select(_ => new SqlConnection(settings.ConnectionString)).ToArray();
            try
            {
                await Task.WhenAll(clients.Select(client => client.OpenAsync()));
                Console.WriteLine("READY");
                if (Console.ReadLine() != "GO") return 1;
                await Task.WhenAll(clients.Select(client => Measure(client, fixture, warmup, false)));
                // Separate synchronization points keep warmup and report serialization
                // outside the CPU measurement window on both gateway versions.
                if (detailed)
                {
                    Console.WriteLine("WARMED");
                    if (Console.ReadLine() != "MEASURE") return 1;
                }
                long start = Stopwatch.GetTimestamp();
                var results = await Task.WhenAll(clients.Select(client => Measure(client, fixture, duration, true)));
                if (detailed)
                {
                    Console.WriteLine($"FINISHED {Stopwatch.GetElapsedTime(start).Ticks / 10}");
                    if (Console.ReadLine() != "DUMP") return 1;
                }
                foreach (var result in results)
                {
                    Console.WriteLine("small " + string.Join(' ', result.Small));
                    Console.WriteLine("large " + string.Join(' ', result.Large));
                    if (detailed && rows != 0)
                    {
                        Console.WriteLine("first " + string.Join(' ', result.First));
                        Console.WriteLine("tail " + string.Join(' ', result.Tail));
                    }
                }
            }
            finally
            {
                foreach (var client in clients) await client.DisposeAsync();
            }

            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"Load client failed ({error.GetType().Name})");
            return 1;
        }
    }

    private static async Task<Samples> Measure(SqlConnection db, Fixture fixture, TimeSpan duration, bool record)
    {
        var samples = new Samples(new(), new(), new(), new());
        var clock = Stopwatch.StartNew();
        while (clock.Elapsed < duration)
        {
            long start = Stopwatch.GetTimestamp();
            await Query(db, fixture, false, start);
            if (record) samples.Small.Add(Stopwatch.GetElapsedTime(start).Ticks / 10);
            start = Stopwatch.GetTimestamp();
            long first = await Query(db, fixture, true, start);
            if (!record) continue;
            long elapsed = Stopwatch.GetElapsedTime(start).Ticks / 10;
            samples.Large.Add(elapsed);
            if (fixture.Rows > 0)
            {
                samples.First.Add(first);
                samples.Tail.Add(elapsed - first);
            }
        }
        return samples;
    }

    private static async Task<long> Query(SqlConnection db, Fixture fixture, bool large, long start)
    {
        bool names = large && fixture.Shape != "id";
        string sql = !large ? "SELECT 1 AS [Value]" : names
            ? "SELECT [Id], [Name] FROM dbo.Customers ORDER BY [Id]"
            : "SELECT [Id] FROM dbo.Customers ORDER BY [Id]";
        await using var command = new SqlCommand(sql, db);
        await using var reader = await command.ExecuteReaderAsync();
        if (reader.FieldCount != (names ? 2 : 1) || reader.GetName(0) != (large ? "Id" : "Value")
            || reader.GetFieldType(0) != typeof(int)
            || (names && (reader.GetName(1) != "Name" || reader.GetFieldType(1) != typeof(string))))
            throw new InvalidDataException("Unexpected schema");
        long first = 0;
        for (int id = 1; id <= (large ? fixture.Rows : 1); id++)
        {
            if (!await reader.ReadAsync()) throw new InvalidDataException("Missing row");
            if (id == 1 && large) first = Stopwatch.GetElapsedTime(start).Ticks / 10;
            if (reader.GetInt32(0) != id) throw new InvalidDataException("Unexpected integer");
            if (names && (reader.IsDBNull(1) ? null : reader.GetString(1)) != fixture.Names[id - 1])
                throw new InvalidDataException("Unexpected name");
        }
        if (await reader.ReadAsync() || await reader.NextResultAsync())
            throw new InvalidDataException("Unexpected extra result");
        return first;
    }
}
