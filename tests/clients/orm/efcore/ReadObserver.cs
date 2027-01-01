using System.Data;
using System.Data.Common;
using System.Globalization;
using System.Text.Json;
using Dapper;
using Microsoft.Data.SqlClient;
using Microsoft.EntityFrameworkCore;
using Microsoft.EntityFrameworkCore.Diagnostics;

abstract class ReadObserver : DbCommandInterceptor
{
    protected object? command, metadata;

    protected void Observe(DbCommand cmd)
    {
        if (command != null) throw new InvalidOperationException("More than one statement");
        var binds = cmd.Parameters.Cast<SqlParameter>().Select(p => new {
            name = "@" + p.ParameterName.TrimStart('@'), type = p.SqlDbType.ToString(),
            size = p.Size, precision = p.Precision, scale = p.Scale,
            value = p.Value is decimal n ? n.ToString("F2", CultureInfo.InvariantCulture) : p.Value
        }).ToArray();
        command = new { sql = cmd.CommandText.ReplaceLineEndings("\n"), binds };
    }

    protected virtual void Schema(DbDataReader reader)
    {
        var rows = reader.GetSchemaTable()?.Rows ?? throw new InvalidOperationException("Missing metadata");
        metadata = Enumerable.Range(0,reader.FieldCount).Select(i => new object[] {
            reader.GetName(i), reader.GetDataTypeName(i), (bool)rows[i]["AllowDBNull"],
            reader.GetDataTypeName(i) == "nvarchar" ? (int)rows[i]["ColumnSize"] : 0
        }).ToArray();
    }

    public override ValueTask<InterceptionResult<DbDataReader>> ReaderExecutingAsync(
        DbCommand cmd, CommandEventData data, InterceptionResult<DbDataReader> result,
        CancellationToken token = default)
    {
        Observe(cmd);
        return ValueTask.FromResult(result);
    }

    public override ValueTask<DbDataReader> ReaderExecutedAsync(
        DbCommand cmd, CommandExecutedEventData data, DbDataReader result, CancellationToken token = default)
    {
        Schema(result);
        return ValueTask.FromResult(result);
    }
}
