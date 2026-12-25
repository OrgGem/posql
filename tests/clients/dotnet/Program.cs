using System.Data;
using Microsoft.Data.SqlClient;

if (args is ["load", ..]) return await Load.RunAsync(args);

// End-to-end check against an isolated PoSQL instance. Never print a connection string.
string phase = "configuration";
try
{
    // Only the explicit replay command accepts an external hostname. It never runs
    // negative queries or asks for test-fixture changes, even on unexpected input.
    bool replay = args is ["replay", "customers-v1"];
    string host = replay ? Required("POSQL_HOST") : "127.0.0.1";
    Check(Uri.CheckHostName(host) is UriHostNameType.Dns or UriHostNameType.IPv4, "invalid hostname");
    int port = int.Parse(Required("POSQL_PORT"));
    Check(port is > 0 and <= 65535, "invalid port");
    var settings = new SqlConnectionStringBuilder
    {
        DataSource = $"tcp:{host},{port}",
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

    if (args is ["g8", ..])
    {
        phase = "G8";
        await G8.Run(settings.ConnectionString, args);
        return 0;
    }

    if (args is ["sales", _, ..])
    {
        phase = "G7 sales " + args[1];
        await Sales.Run(settings.ConnectionString, args, CheckClosed);
        return 0;
    }

    if (args is ["pages", ..])
    {
        phase = "G6 pages";
        await Pages.Run(settings.ConnectionString, args);
        return 0;
    }

    const string all = "SELECT [Id], [Name] FROM dbo.Customers ORDER BY [Id]";
    if (args is ["probe", "login-fail" or "cert-fail" or "capacity" or "session-full" or "auth"])
    {
        phase = args[1];
        await RejectLogin(settings, args[1]);
        return 0;
    }

    phase = "NET-01";
    await using var db = new SqlConnection(settings.ConnectionString);
    await db.OpenAsync();
    Check(db.Database == "Sales", "database");

    if (args.Length > 0)
    {
        switch (args)
        {
            case ["replay", "customers-v1"]:
            case ["probe", "replay"]:
                await Customers(new(all, db), (1, null), (2, "Huế"), (3, "Đà Nẵng"));
                await CustomerRanges(db);
                break;
            case ["probe", "page-boundary" or "page-large-top" or "page-implicit"]:
            case ["probe", "page-check" or "page-reject" or "page-fault" or "page-overflow" or "page-no-top"]:
                phase = args[1];
                PageChecks.Run(db, phase);
                if (phase is "page-fault" or "page-overflow" or "page-no-top" or "page-large-top" or "page-implicit")
                    await CheckClosed(db);
                break;
            case ["probe", "read"]:
                phase = "rollback read";
                await Customers(new(all, db), (1, null), (2, "Huế"), (3, "Đà Nẵng"));
                break;
            case ["probe", "read256"]:
                phase = "BACK-05 read 256";
                await Customers(new(all, db), Enumerable.Range(1, 256)
                    .Select(id => (id, FixtureName(id))).ToArray());
                break;
            case ["probe", "denied"]:
                phase = "rollback denied";
                await RejectQuery(new(all, db), 50002);
                break;
            case ["probe", "hold-pages"]:
                phase = args[1];
                PageChecks.Hold(db);
                break;
            case ["probe", "hold"]:
                phase = "hold";
                Console.WriteLine("HELD");
                while (true)
                {
                    string? step = await Task.Run(Console.ReadLine).WaitAsync(TimeSpan.FromSeconds(60));
                    if (step == "QUIT") break;
                    Check(step == "READ", "expected READ or QUIT");
                    await using var cmd = new SqlCommand("SELECT 1 AS [Value]", db);
                    Check(await cmd.ExecuteScalarAsync() is 1, "held query");
                    Console.WriteLine("READ");
                }
                break;
            case ["probe", "sales-cancel" or "sales-cancel-on" or "sales-cancel-fail"]:
                phase = args[1];
                if (phase == "sales-cancel-on")
                    await Sales.NoCount(db, true);
                await CancelBlocked(db, Sales.CountSql, null, phase == "sales-cancel-fail");
                break;
            case ["probe", "cancel" or "cancel-fail"]:
                phase = args[1];
                await CancelBlocked(db, all, null, args[1] == "cancel-fail");
                break;
            default:
                throw new InvalidDataException("unknown command");
        }
        return 0;
    }
    Console.WriteLine($"PASS {phase}");

    phase = "NET-02 certificate";
    await RejectLogin(new(settings.ConnectionString) { HostNameInCertificate = "wrong-host.invalid" }, "cert-fail");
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

    await CustomerRanges(db);

    await Sync("BEFORE_REJECT");
    phase = "SQL-04 OR";
    await RejectQuery(new("SELECT Id FROM dbo.Customers WHERE Id > 1 OR SortKey IS NULL", db));
    phase = "SQL-04 write";
    await RejectQuery(new("UPDATE dbo.Customers SET Name = N'forbidden' WHERE Id = 0", db));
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

    await Sync("AFTER_REJECT");
    phase = "SEL-03";
    await Customers(new(all, db), (1, null), (2, "Huế"), (3, "Đà Nẵng"));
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
        phase = "SES-02 MAP-04 schema changed";
        await Sync("CHANGE_SCHEMA");
        await RejectQuery(new(order, probe), 50002);
    }
    phase = "SES-02 MAP-04 restored";
    await Sync("RESTORE_SCHEMA");
    await using (var fresh = new SqlConnection(settings.ConnectionString))
    {
        await fresh.OpenAsync();
        await Customers(new(all, fresh), (1, null), (2, "Hà Nội"), (3, "Đà Nẵng"));
    }

    // Prepare the same SELECT on the affected session before changing the
    // catalog. The independent session must see the restored relation.
    async Task WarmFailure(string change, string restore, string failure, string restored)
    {
        phase = $"PLAN-05 warm before {change}";
        await using (var probe = new SqlConnection(settings.ConnectionString))
        {
            await probe.OpenAsync();
            await Customers(new(all, probe), (1, null), (2, "Hà Nội"), (3, "Đà Nẵng"));
            phase = failure;
            await Sync(change);
            await RejectQuery(new(all, probe), 50002);
            await CheckClosed(probe);
        }
        phase = restored;
        await Sync(restore);
        await Customers(new(all, db), (1, null), (2, "Hà Nội"), (3, "Đà Nẵng"));
    }
    await WarmFailure("DROP_KEY", "RESTORE_KEY", "MAP-04 missing primary key", "MAP-04 restored primary key");
    await WarmFailure("REVOKE", "GRANT", "PLAN-05 revoked SELECT", "PLAN-05 restored SELECT");
    await WarmFailure("REPLACE", "RESTORE_TABLE", "PLAN-05 wrong empty replacement", "PLAN-05 restored table");

    // PostgreSQL counts code points, while nvarchar(50) counts UTF-16 units.
    const string fourth = "SELECT Id, Name FROM dbo.Customers WHERE Id > 3 ORDER BY Id";
    phase = "SQL-04 UTF-16 boundary";
    await Sync("UTF16_LIMIT");
    await Customers(new(fourth, db), (4, string.Concat(Enumerable.Repeat("🌊", 25))));
    phase = "SQL-04 UTF-16 overflow";
    await using (var probe = new SqlConnection(settings.ConnectionString))
    {
        await probe.OpenAsync();
        await Sync("UTF16_OVER");
        await RejectQuery(new(fourth, probe), 50002);
        await CheckClosed(probe);
    }
    await Sync("UTF16_CLEAN");

    phase = "SES-01 independent session";
    await using (var victim = new SqlConnection(settings.ConnectionString))
    {
        await victim.OpenAsync();
        await CancelBlocked(victim, all, db, false);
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

    foreach (bool wide in new[] { false, true })
    {
        phase = wide ? "ERR-02" : "ROW-05";
        await Sync(wide ? "WIDE" : "LARGE");
        await StreamRows(db, overflow: false, wide);
        await using var overflow = new SqlConnection(settings.ConnectionString);
        await overflow.OpenAsync();
        await StreamRows(overflow, overflow: true, wide);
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

async Task CustomerRanges(SqlConnection db)
{
    const string range = "SELECT Id, Name FROM dbo.Customers WHERE @lo <= Id AND Id < @hi";
    SqlCommand Filter(int? upper, string predicate = "")
    {
        var command = new SqlCommand(range + predicate + " ORDER BY Id", db);
        command.Parameters.Add("@lo", SqlDbType.Int).Value = 1;
        command.Parameters.Add("@hi", SqlDbType.Int).Value = (object?)upper ?? DBNull.Value;
        return command;
    }

    phase = "APP-04 range";
    await Customers(Filter(3), (1, null), (2, "Huế"));
    phase = "APP-04 NULL bound";
    await Customers(Filter(null));
    phase = "APP-04 IS NULL";
    await Customers(Filter(3, " AND SortKey IS NULL"), (1, null));
    phase = "APP-04 IS NOT NULL";
    await Customers(Filter(3, " AND SortKey IS NOT NULL"), (2, "Huế"));
}

async Task CancelBlocked(SqlConnection victim, string sql, SqlConnection? survivor, bool failedChannel)
{
    await using var blocked = new SqlCommand(sql, victim);
    await Sync("LOCK");
    var timer = System.Diagnostics.Stopwatch.StartNew();
    var pending = blocked.ExecuteReaderAsync();
    await Sync("BLOCKED");
    if (survivor != null)
    {
        await Integer(new("SELECT 3 AS [Value]", survivor), "Value", 3);
        phase = "SES-01";
    }
    Check(!pending.IsCompleted, "expected a blocked read");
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
    catch (SqlException ex) when (failedChannel && ex.Class >= 20 && ex.Number != -2) { }
    catch (OperationCanceledException) when (pending.IsCanceled) { }
    Check(timer.Elapsed < TimeSpan.FromSeconds(4), "cancellation reached the PG timeout");
    await CheckClosed(victim);
    await Sync("CANCELLED");
    if (!failedChannel)
        Check(timer.Elapsed < TimeSpan.FromSeconds(4.5), "backend cleanup reached the PG timeout");
    Console.WriteLine($"PASS {phase} client cancellation and PG cleanup in {timer.ElapsedMilliseconds} ms");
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

static string? FixtureName(int id) => id switch
{
    1 => null,
    2 => "Huế",
    3 => "Đà Nẵng",
    _ => $"customer-{id}"
};

async Task StreamRows(SqlConnection connection, bool overflow, bool wide)
{
    // Both statements see exactly 1,001 rows. The wide variant also crosses
    // many TDS packets while a deliberately slow client consumes the stream.
    var sql = overflow ? "SELECT [Id], [Name] FROM dbo.Customers ORDER BY [Id]"
        : "SELECT TOP (1000) [Id], [Name] FROM dbo.Customers ORDER BY [Id]";
    await using var command = new SqlCommand(sql, connection);
    var count = 0;
    try
    {
        await using var reader = await command.ExecuteReaderAsync(CommandBehavior.SequentialAccess);
        CustomerSchema(reader);
        while (await reader.ReadAsync())
        {
            var id = count + 1;
            var name = wide && id > 3 ? new string('x', 44) + $"{id:D4}" : FixtureName(id);
            Check(reader.GetInt32(0) == id, "stream contained a gap or retry");
            Check(name is null ? reader.IsDBNull(1) : reader.GetString(1) == name, "stream contained incorrect name");
            count++;
            if (wide && count % 25 == 1) await Task.Delay(10);
        }
        Check(!await reader.NextResultAsync(), "unexpected extra result");
    }
    catch (SqlException ex) when (overflow && ex.Number == 50002 && count == 1000)
    {
        Console.WriteLine($"PASS {phase} late error after {count} ordered rows");
        return;
    }
    Check(!overflow && count == 1000, "stream reported incorrect success");
    Console.WriteLine(wide ? $"PASS ERR-02 slow reader, {count} ordered rows"
        : $"PASS ROW-05 TOP (1000), {count} ordered rows");
}

async Task RejectLogin(SqlConnectionStringBuilder settings, string mode = "auth")
{
    await using var connection = new SqlConnection(settings.ConnectionString);
    try
    {
        await connection.OpenAsync();
    }
    catch (SqlException ex) when (mode switch
    {
        "cert-fail" => ex.GetBaseException() is System.Security.Authentication.AuthenticationException,
        "login-fail" or "session-full" => ex.Number == 50002,
        "capacity" => ex.Number == 50002 || (ex.Class >= 20 && ex.Number != -2 &&
            ex.GetBaseException() is not System.Security.Authentication.AuthenticationException),
        _ => ex.Number == 18456
    })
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

static void CustomerSchema(SqlDataReader rows)
{
    Check(rows.FieldCount == 2 && rows.GetName(0) == "Id" && rows.GetName(1) == "Name", "column names");
    Check(rows.GetFieldType(0) == typeof(int) && rows.GetFieldType(1) == typeof(string), "column types");
}

async Task Customers(SqlCommand command, params (int Id, string? Name)[] expected)
{
    await using var owned = command;
    await using var rows = await command.ExecuteReaderAsync();
    CustomerSchema(rows);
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
