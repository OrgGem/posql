using System.Diagnostics;
using Microsoft.Data.SqlClient;

// Driven by tests/load.py, using the same fixture and alternating query pair as pg_load.
internal static class Load
{
    private static readonly string?[] Names = Enumerable.Range(1, 256).Select(id => id switch
    {
        1 => null,
        2 => "Huế",
        3 => "Đà Nẵng",
        _ => $"customer-{id}"
    }).ToArray();

    public static async Task<int> RunAsync(string[] args)
    {
        try
        {
            int count = int.Parse(args[1]);
            var warmup = TimeSpan.FromSeconds(int.Parse(args[2]));
            var duration = TimeSpan.FromSeconds(int.Parse(args[3]));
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
                await Task.WhenAll(clients.Select(client => Measure(client, warmup, false)));
                var results = await Task.WhenAll(clients.Select(client => Measure(client, duration, true)));
                foreach (var result in results)
                {
                    Console.WriteLine("small " + string.Join(' ', result.Small));
                    Console.WriteLine("large " + string.Join(' ', result.Large));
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

    private static async Task<(List<long> Small, List<long> Large)> Measure(
        SqlConnection db, TimeSpan duration, bool record)
    {
        var small = new List<long>();
        var large = new List<long>();
        var clock = Stopwatch.StartNew();
        while (clock.Elapsed < duration)
        {
            long start = Stopwatch.GetTimestamp();
            await Query(db, false);
            if (record) small.Add(Stopwatch.GetElapsedTime(start).Ticks / 10);
            start = Stopwatch.GetTimestamp();
            await Query(db, true);
            if (record) large.Add(Stopwatch.GetElapsedTime(start).Ticks / 10);
        }
        return (small, large);
    }

    private static async Task Query(SqlConnection db, bool large)
    {
        string sql = large
            ? "SELECT [Id], [Name] FROM dbo.Customers ORDER BY [Id]"
            : "SELECT 1 AS [Value]";
        await using var command = new SqlCommand(sql, db);
        await using var reader = await command.ExecuteReaderAsync();
        if (reader.FieldCount != (large ? 2 : 1) || reader.GetName(0) != (large ? "Id" : "Value")
            || reader.GetFieldType(0) != typeof(int)
            || (large && (reader.GetName(1) != "Name" || reader.GetFieldType(1) != typeof(string))))
            throw new InvalidDataException("Unexpected schema");
        for (int id = 1; id <= (large ? Names.Length : 1); id++)
        {
            if (!await reader.ReadAsync() || reader.GetInt32(0) != id)
                throw new InvalidDataException("Unexpected integer");
            if (large && (reader.IsDBNull(1) ? null : reader.GetString(1)) != Names[id - 1])
                throw new InvalidDataException("Unexpected name");
        }
        if (await reader.ReadAsync() || await reader.NextResultAsync())
            throw new InvalidDataException("Unexpected extra result");
    }
}
