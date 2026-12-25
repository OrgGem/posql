using System.Data;
using System.Data.Common;
using Microsoft.Data.SqlClient;

// Lab-only checks. The caller always opens the loopback connection with retries
// and pooling disabled, and checks for a closed connection after every 50002.
internal static class PageChecks
{
    private const string First = "SELECT TOP (@take) Id, Name FROM dbo.Customers ORDER BY Id";
    private const string Next = "SELECT TOP (@take) Id, Name FROM dbo.Customers WHERE Id > @last ORDER BY Id";

    private static SqlCommand Command(SqlConnection db, string sql, params (string Name, int? Value)[] args)
    {
        var cmd = new SqlCommand(sql, db);
        foreach (var (name, value) in args)
            cmd.Parameters.Add(name, SqlDbType.Int).Value = (object?)value ?? DBNull.Value;
        return cmd;
    }

    private static void Require(bool ok, string message)
    {
        if (!ok) throw new InvalidDataException(message);
    }

    // Return a new checkpoint only after consuming and closing the reader.
    private static int? Page(SqlCommand cmd, int first, int count, int step = 1, Action? observed = null)
    {
        using var owned = cmd;
        using var reader = cmd.ExecuteReader(CommandBehavior.SequentialAccess);
        var columns = reader.GetColumnSchema();
        Require(columns.Count == 2 && columns[0].ColumnName == "Id" && columns[1].ColumnName == "Name"
            && columns[0].DataType == typeof(int) && columns[0].AllowDBNull == false
            && columns[1].DataType == typeof(string) && columns[1].AllowDBNull == true
            && columns[1].DataTypeName == "nvarchar" && columns[1].ColumnSize == 50, "page schema");
        int? last = null;
        int n = 0;
        while (reader.Read())
        {
            int id = first + step * n;
            Require(n < count && reader.GetInt32(0) == id, "unexpected page key or extra row");
            string? name = id switch { 1 => null, 2 => "Huế", 3 => "Đà Nẵng", _ => $"customer-{id}" };
            Require(name == null ? reader.IsDBNull(1) : reader.GetString(1) == name, "unexpected page name");
            last = id;
            n++;
            observed?.Invoke();
        }
        Require(!reader.NextResult() && n == count, "extra result or missing page rows");
        return last;
    }

    public static void Run(SqlConnection db, string mode)
    {
        switch (mode)
        {
            case "page-boundary":
                // L has 2,501 Customers. An unbounded query can be exactly full.
                foreach (int count in new[] { 0, 1, 999, 1000 })
                {
                    foreach (string top in new[] { "", " TOP (2147483647)" })
                    {
                        string sql = $"SELECT{top} Id, Name FROM dbo.Customers WHERE Id > @last ORDER BY Id";
                        Page(Command(db, sql, ("@last", 2501 - count)), 2502 - count, count);
                    }
                }
                Page(Command(db, First, ("@take", 1)), 1, 1);
                break;
            case "page-large-top":
            case "page-implicit":
                int? last = Page(Command(db, First, ("@take", 256)), 1, 256);
                string limit = mode == "page-implicit" ? "" : " TOP (2147483647)";
                var overflow = Command(db,
                    $"SELECT{limit} Id, Name FROM dbo.Customers WHERE Id > @last ORDER BY Id", ("@last", last));
                ExpectLateError(overflow, last, 257, 1001, 1000);
                break;
            case "page-check":
                Page(new("SELECT TOP (0) Id, Name FROM dbo.Customers ORDER BY Id", db), 1, 0);
                Page(new("SELECT TOP (1000) Id, Name FROM dbo.Customers ORDER BY Id", db), 1, 1000);
                Page(Command(db, First, ("@take", 0)), 1, 0);
                Page(Command(db, First, ("@take", 1000)), 1, 1000);
                Page(Command(db, Next, ("@last", 256), ("@take", 256)), 257, 256);
                Page(Command(db, Next, ("@last", 256), ("@take", 16)), 257, 16);
                Page(Command(db, Next, ("@last", null), ("@take", 16)), 1, 0);
                const string range = "SELECT TOP (@take) Id, Name FROM dbo.Customers WHERE Id > @last AND Id < @hi ORDER BY Id";
                Page(Command(db, range, ("@hi", 260), ("@last", 256), ("@take", 16)), 257, 3);
                Page(Command(db, range, ("@hi", null), ("@last", 256), ("@take", 16)), 257, 0);
                const string repeated = "SELECT TOP (@take) Id, Name FROM dbo.Customers WHERE Id > @TAKE ORDER BY Id";
                Page(Command(db, repeated, ("@take", 2)), 3, 2);
                break;
            case "page-reject":
                CheckRejections(db);
                break;
            case "page-fault":
                // Id 4 contains 52 UTF-16 units. The client sees Id 3 before the error.
                int? checkpoint = Page(Command(db, First, ("@take", 2)), 1, 2);
                var next = Command(db, Next, ("@last", checkpoint), ("@take", 2));
                ExpectLateError(next, checkpoint, 3, 2, 1);
                break;
            case "page-overflow":
                ExpectLateError(new("SELECT TOP (1001) Id, Name FROM dbo.Customers ORDER BY Id", db),
                    null, 1, 1001, 1000);
                break;
            case "page-no-top":
                ExpectLateError(new("SELECT Id, Name FROM dbo.Customers ORDER BY Id", db),
                    null, 1, 1001, 1000);
                break;
            default:
                throw new InvalidDataException("unknown page check");
        }
        Console.WriteLine($"PASS {mode}");
    }

    private static void ExpectLateError(SqlCommand cmd, int? checkpoint, int first, int count, int beforeFailure)
    {
        int seen = 0;
        int? previous = checkpoint;
        try
        {
            checkpoint = Page(cmd, first, count, observed: () => seen++);
        }
        catch (SqlException error) when (error.Number == 50002)
        {
            Require(seen == beforeFailure && checkpoint == previous, "incorrect partial result or advanced checkpoint");
            return;
        }
        throw new InvalidDataException("missing 50002 after partial page");
    }

    private static void CheckRejections(SqlConnection db)
    {
        int rejected = 0;
        void Reject(SqlCommand cmd)
        {
            using var owned = cmd;
            try
            {
                using var unexpected = cmd.ExecuteReader();
            }
            catch (SqlException error) when (error.Number == 50001 && error.Class == 16)
            {
                rejected++;
                return;
            }
            throw new InvalidDataException($"expected page rejection at case {rejected + 1}");
        }

        // The test harness must observe exactly two backend executions across this entire block.
        Page(Command(db, First, ("@take", 2)), 1, 2);
        foreach (int? take in new int?[] { null, -1, 1001, int.MaxValue })
            Reject(Command(db, First, ("@take", take)));
        var wrongType = new SqlCommand(First, db);
        wrongType.Parameters.Add("@take", SqlDbType.BigInt).Value = 1L;
        Reject(wrongType);
        Reject(Command(db, First)); // SQLBatch has no bindings.
        Reject(Command(db, Next, ("@last", 2)));
        Reject(Command(db, First, ("@take", 1), ("@unused", 2)));
        Reject(Command(db, First, ("@take", 1), ("@TAKE", 2)));
        foreach (string sql in new[]
        {
            "SELECT TOP (@take+1) Id FROM dbo.Customers ORDER BY Id",
            "SELECT TOP (CAST(@take AS int)) Id FROM dbo.Customers ORDER BY Id",
            "SELECT TOP ([@take]) Id FROM dbo.Customers ORDER BY Id",
            "SELECT TOP (@take) PERCENT Id FROM dbo.Customers ORDER BY Id",
            "SELECT TOP (@take) WITH TIES Id FROM dbo.Customers ORDER BY Id",
            "SELECT TOP (@take) Id FROM dbo.Customers",
            "SELECT TOP (@take) Name FROM dbo.Customers ORDER BY Name",
            "SELECT TOP (@take) Id FROM dbo.Customers ORDER BY SortKey",
            "SELECT TOP (@take) Id FROM dbo.Customers ORDER BY SortKey, Id",
            "SELECT TOP (@take) SortKey AS Id FROM dbo.Customers ORDER BY Id",
            First + " OFFSET 0 ROWS FETCH NEXT 1 ROWS ONLY",
            First + " LIMIT ALL",
            First + "; SELECT 1"
        })
            Reject(Command(db, sql, ("@take", 1)));
        Page(Command(db, First, ("@take", 1)), 1, 1);
        Console.WriteLine($"PASS REJ-06 {rejected} rejected, same session usable");
    }

    // The independent SqlClient session stays live throughout a second session's
    // blocked write. Its descending range deliberately excludes the locked Id.
    public static void Hold(SqlConnection db)
    {
        const string reverse = "SELECT TOP (@take) Id, Name FROM dbo.Customers WHERE Id < @last ORDER BY Id DESC";
        Console.WriteLine("HELD");
        while (true)
        {
            string? step = Console.ReadLine();
            if (step == "QUIT") return;
            Require(step == "READ", "expected READ or QUIT");
            Page(Command(db, reverse, ("@last", 4), ("@take", 2)), 3, 2, -1);
            Console.WriteLine("READ");
        }
    }
}
