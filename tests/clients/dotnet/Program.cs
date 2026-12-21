using System.Data;
using Microsoft.Data.SqlClient;

if (args is ["load", ..]) return await Load.RunAsync(args);

// End-to-end check against an isolated PoSQL instance. Never print a connection string.
string phase = "configuration";
try
{
    int port = int.Parse(Required("POSQL_PORT"));
    var settings = new SqlConnectionStringBuilder
    {
        DataSource = $"tcp:127.0.0.1,{port}",
        InitialCatalog = "Sales",
        UserID = Required("POSQL_USER"),
        Password = Required("POSQL_PASSWORD"),
        Encrypt = SqlConnectionEncryptOption.Mandatory,
        TrustServerCertificate = false,
        MultipleActiveResultSets = false,
        Pooling = false,
        ConnectRetryCount = 0,
        ConnectTimeout = 8,
    };

    phase = "NET-01";
    await using var db = new SqlConnection(settings.ConnectionString);
    await db.OpenAsync();
    Check(db.Database == "Sales", "database");
    Console.WriteLine($"PASS {phase}");

    const string all = "SELECT [Id], [Name] FROM dbo.Customers ORDER BY [Id]";
    if (args is ["probe", "read"])
    {
        phase = "rollback read";
        await Customers(new(all, db), (1, null), (2, "Huế"), (3, "Đà Nẵng"));
        return 0;
    }
    if (args is ["probe", "denied"])
    {
        phase = "rollback denied";
        await RejectQuery(new(all, db), 50002);
        return 0;
    }

    phase = "NET-02 certificate";
    await RejectLogin(new(settings.ConnectionString) { HostNameInCertificate = "wrong-host.invalid" }, tls: true);
    phase = "NET-02 login";
    await RejectLogin(new(settings.ConnectionString) { Password = Guid.NewGuid().ToString() });
    phase = "NET-02 database";
    await RejectLogin(new(settings.ConnectionString) { InitialCatalog = "NotSales" });

    const string top = """
        SELECT TOP (2) [Id], [Name]
        FROM [dbo].[Customers]
        WHERE [Id] > @minId
        ORDER BY [Id] ASC;
        """;
    phase = "SEL-01";
    await Integer(new("SELECT 1 AS [Value]", db), "Value", 1);
    phase = "SEL-02";
    await Customers(new(all, db), (1, null), (2, "Huế"), (3, "Đà Nẵng"));

    phase = "SEL-02 empty";
    await Customers(new("SELECT Id, Name FROM dbo.Customers WHERE 1=0 ORDER BY Id", db));
    phase = "fragmented SQLBatch";
    await Integer(new("SELECT 1 AS [Value] /*" + new string('x', 5000) + "*/", db), "Value", 1);

    SqlCommand Filter(int? minId)
    {
        var command = new SqlCommand(top, db);
        command.Parameters.Add("@minId", SqlDbType.Int).Value = (object?)minId ?? DBNull.Value;
        return command;
    }

    phase = "RPC-01 zero";
    await Customers(Filter(0), (1, null), (2, "Huế"));
    phase = "RPC-01 one";
    await Customers(Filter(1), (2, "Huế"), (3, "Đà Nẵng"));
    phase = "RPC-01 null";
    await Customers(Filter(null));
    phase = "RPC-01 missing parameter";
    var missing = new SqlCommand(top, db);
    missing.Parameters.Add("@other", SqlDbType.Int).Value = 0;
    await RejectQuery(missing);

    phase = "RPC-02";
    var sum = new SqlCommand("SELECT @p + @p AS Total", db);
    sum.Parameters.Add("@p", SqlDbType.Int).Value = 7;
    await Integer(sum, "Total", 14);
    phase = "ORD-01";
    await Integer(new("SELECT TOP (1) [Id] FROM dbo.Customers ORDER BY [SortKey] ASC, [Id] ASC", db), "Id", 1);

    phase = "REJ-01 hint";
    await RejectQuery(new("SELECT [Id] FROM dbo.Customers WITH (NOLOCK)", db));
    phase = "REJ-01 SELECT INTO";
    await RejectQuery(new("SELECT [Id] INTO dbo.Copy FROM dbo.Customers", db));
    phase = "REJ-01 function";
    await RejectQuery(new("SELECT LEN([Name]) FROM dbo.Customers", db));
    phase = "REJ-02";
    await RejectQuery(new("SELECT 1; DELETE FROM dbo.Customers", db));
    phase = "TYPE-01";
    await RejectQuery(new("SELECT COUNT(*) FROM dbo.Customers", db));
    phase = "TYPE-02";
    await RejectQuery(new("SELECT ISNULL(CAST(NULL AS varchar(3)), 'abcdef')", db));

    phase = "SEL-03";
    await Sync("UPDATE");
    await Customers(new(all, db), (1, null), (2, "Hà Nội"), (3, "Đà Nẵng"));
    phase = "multiple sessions";
    await using (var other = new SqlConnection(settings.ConnectionString))
    {
        await other.OpenAsync();
        await Task.WhenAll(
            Integer(new("SELECT 1 AS [Value]", db), "Value", 1),
            Integer(new("SELECT 2 AS [Value]", other), "Value", 2));
    }

    phase = "SES-02 before change";
    await using (var probe = new SqlConnection(settings.ConnectionString))
    {
        await probe.OpenAsync();
        const string order = "SELECT TOP (1) Id FROM dbo.Customers ORDER BY SortKey, Id";
        await Integer(new(order, probe), "Id", 1);
        phase = "SES-02 schema changed";
        await Sync("CHANGE_SCHEMA");
        await RejectQuery(new(order, probe), 50002);
    }
    phase = "SES-02 restored";
    await Sync("RESTORE_SCHEMA");
    await using (var fresh = new SqlConnection(settings.ConnectionString))
    {
        await fresh.OpenAsync();
        await Customers(new(all, fresh), (1, null), (2, "Hà Nội"), (3, "Đà Nẵng"));
    }

    phase = "SES-01 independent session";
    await using (var victim = new SqlConnection(settings.ConnectionString))
    {
        await victim.OpenAsync();
        await using var blocked = new SqlCommand(all, victim);
        await Sync("LOCK");
        var timer = System.Diagnostics.Stopwatch.StartNew();
        var pending = blocked.ExecuteReaderAsync();
        await Sync("BLOCKED");
        await Integer(new("SELECT 3 AS [Value]", db), "Value", 3);
        Check(!pending.IsCompleted, "expected a blocked read");
        phase = "SES-01";
        blocked.Cancel();
        try
        {
            await using var unexpected = await pending.WaitAsync(TimeSpan.FromSeconds(4));
            throw new InvalidDataException("cancelled query succeeded");
        }
        catch (SqlException ex) when (ex.Number == 0 && ex.Class == 11)
        {
            // SqlClient translates a TDS attention acknowledgment into cancellation.
        }
        catch (OperationCanceledException) when (pending.IsCanceled) { }
        Check(timer.Elapsed < TimeSpan.FromSeconds(4), "cancellation reached the PG timeout");
        await CheckClosed(victim);
        await Sync("CANCELLED");
        Check(timer.Elapsed < TimeSpan.FromSeconds(4.5), "backend cleanup reached the PG timeout");
        Console.WriteLine($"PASS {phase} attention and PG cleanup in {timer.ElapsedMilliseconds} ms");
    }
    phase = "SES-01 surviving reader";
    await Customers(new(all, db), (1, null), (2, "Hà Nội"), (3, "Đà Nẵng"));

    phase = "SES-01 statement timeout";
    await using (var timed = new SqlConnection(settings.ConnectionString))
    {
        await timed.OpenAsync();
        await Sync("LOCK");
        var timer = System.Diagnostics.Stopwatch.StartNew();
        var expiry = RejectQuery(new(all, timed), 50002);
        await Sync("BLOCKED");
        await expiry.WaitAsync(TimeSpan.FromSeconds(9));
        Check(timer.Elapsed >= TimeSpan.FromSeconds(4.5), "unexpected early timeout");
        await CheckClosed(timed);
        await Sync("TIMED_OUT");
        Console.WriteLine($"PASS SES-01 timeout and cleanup in {timer.ElapsedMilliseconds} ms");
    }

    phase = "ERR-02";
    await Sync("LARGE");
    await StreamRows(db, false);
    await using (var overflow = new SqlConnection(settings.ConnectionString))
    {
        await overflow.OpenAsync();
        await StreamRows(overflow, true);
        await CheckClosed(overflow);
    }
    await Sync("CLEAN");
    phase = "ERR-02 cleanup";
    await Customers(new(all, db), (1, null), (2, "Hà Nội"), (3, "Đà Nẵng"));

    phase = "ERR-01";
    await Sync("STOP");
    await RejectQuery(new("SELECT 1 AS [Value]", db), 50002);
    return 0;
}
catch (Exception ex)
{
    string detail = ex switch
    {
        SqlException error => $"SqlException {error.Number} (state {error.State}, class {error.Class})",
        InvalidDataException failure => failure.Message,
        _ => ex.GetType().Name
    };
    Console.Error.WriteLine($"FAIL {phase} — {detail}");
    return 1;
}

async Task Sync(string step)
{
    Console.WriteLine("READY_FOR_" + step);
    string? reply = await Task.Run(Console.ReadLine).WaitAsync(TimeSpan.FromSeconds(30));
    Check(reply == "CONTINUE", "test fixture synchronization");
}

// PoSQL closes a session after cancellation or a partial error. The transport
// may not have reported EOF to SqlClient until the next command is sent.
static async Task CheckClosed(SqlConnection connection)
{
    if (connection.State != ConnectionState.Open) return;
    await using var probe = new SqlCommand("SELECT 1 AS [Value]", connection) { CommandTimeout = 2 };
    try
    {
        await probe.ExecuteScalarAsync();
    }
    catch (SqlException ex) when (ex.Class >= 20 && ex.Number != -2) { return; }
    catch (InvalidOperationException) when (connection.State != ConnectionState.Open) { return; }
    throw new InvalidDataException("failed session still accepted a query");
}

static async Task StreamRows(SqlConnection connection, bool overflow)
{
    // More than 100 KiB, crossing many TDS packets. The 1001st row triggers
    // the gateway's row budget only after preceding rows have been sent.
    var top = overflow ? "" : "TOP (1000)";
    await using var command = new SqlCommand(
        $"SELECT {top} [Id], [Name] FROM dbo.Customers WHERE [Id] > 3 ORDER BY [Id]", connection);
    var count = 0;
    try
    {
        await using var reader = await command.ExecuteReaderAsync(CommandBehavior.SequentialAccess);
        while (await reader.ReadAsync())
        {
            var id = count + 4;
            Check(reader.GetInt32(0) == id && reader.GetString(1) == new string('x', 44) + $"{id:D4}",
                "stream contained a gap, retry, or incorrect value");
            count++;
            if (count % 25 == 1) await Task.Delay(10);
        }
        Check(!await reader.NextResultAsync(), "unexpected extra result");
    }
    catch (SqlException ex) when (overflow && ex.Number == 50002 && count == 1000)
    {
        Console.WriteLine($"PASS ERR-02 late error after {count} ordered rows");
        return;
    }
    Check(!overflow && count == 1000, "stream reported incorrect success");
    Console.WriteLine($"PASS ERR-02 slow reader, {count} ordered rows");
}

async Task RejectLogin(SqlConnectionStringBuilder settings, bool tls = false)
{
    await using var connection = new SqlConnection(settings.ConnectionString);
    try
    {
        await connection.OpenAsync();
    }
    catch (SqlException ex) when (tls
        ? ex.GetBaseException() is System.Security.Authentication.AuthenticationException
        : ex.Number == 18456)
    {
        Console.WriteLine($"PASS {phase}");
        return;
    }
    throw new InvalidDataException("accepted invalid connection");
}

async Task RejectQuery(SqlCommand command, int number = 50001)
{
    await using var owned = command;
    try
    {
        await using var unexpected = await command.ExecuteReaderAsync();
    }
    catch (SqlException ex) when (ex.Number == number)
    {
        Console.WriteLine($"PASS {phase}");
        return;
    }
    throw new InvalidDataException("expected rejection before first result");
}

async Task Integer(SqlCommand command, string label, int expected)
{
    await using var owned = command;
    await using var rows = await command.ExecuteReaderAsync();
    Check(rows.FieldCount == 1 && rows.GetName(0) == label && rows.GetFieldType(0) == typeof(int), "int schema");
    Check(await rows.ReadAsync() && rows.GetInt32(0) == expected, "int value");
    await EndResult(rows);
}

async Task Customers(SqlCommand command, params (int Id, string? Name)[] expected)
{
    await using var owned = command;
    await using var rows = await command.ExecuteReaderAsync();
    Check(rows.FieldCount == 2 && rows.GetName(0) == "Id" && rows.GetName(1) == "Name", "column names");
    Check(rows.GetFieldType(0) == typeof(int) && rows.GetFieldType(1) == typeof(string), "column types");
    foreach (var (id, name) in expected)
    {
        Check(await rows.ReadAsync() && rows.GetInt32(0) == id, "customer ID");
        Check(name is null ? rows.IsDBNull(1) : rows.GetString(1) == name, "customer name");
    }
    await EndResult(rows);
}

async Task EndResult(SqlDataReader rows)
{
    Check(!await rows.ReadAsync() && !await rows.NextResultAsync(), "unexpected rows or extra result");
    Console.WriteLine($"PASS {phase}");
}

static void Check(bool ok, string reason)
{
    if (!ok) throw new InvalidDataException(reason);
}

static string Required(string name) => Environment.GetEnvironmentVariable(name)
    ?? throw new InvalidDataException($"missing {name}");
