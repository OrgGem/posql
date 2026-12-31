using System.Data;
using System.Diagnostics.CodeAnalysis;
using Microsoft.Data.SqlClient;

// Observe Dapper's actual command and reader without consuming a row or replacing
// its multi-mapper. The caller owns the already open connection for the session.
sealed class GraphConnection(SqlConnection source, Action<SqlCommand> capture,
                             Action<SqlDataReader> schema) : IDbConnection
{
    [AllowNull] public string ConnectionString { get => source.ConnectionString; set => throw new NotSupportedException(); }
    public int ConnectionTimeout => source.ConnectionTimeout;
    public string Database => source.Database;
    public ConnectionState State => source.State;
    public IDbCommand CreateCommand() => new Command(source.CreateCommand(), capture, schema);
    public void Dispose() { }
    public void Close() => source.Close();
    public void Open() => source.Open();
    public void ChangeDatabase(string name) => throw new NotSupportedException();
    public IDbTransaction BeginTransaction() => throw new NotSupportedException();
    public IDbTransaction BeginTransaction(IsolationLevel level) => throw new NotSupportedException();

    sealed class Command(SqlCommand cmd, Action<SqlCommand> before, Action<SqlDataReader> after) : IDbCommand
    {
        public IDataReader ExecuteReader(CommandBehavior behavior)
        {
            before(cmd);
            var reader = cmd.ExecuteReader(behavior);
            after(reader);
            return reader;
        }
        public IDataReader ExecuteReader() => ExecuteReader(CommandBehavior.Default);
        public void Dispose() => cmd.Dispose();
        public void Cancel() => cmd.Cancel();
        public void Prepare() => cmd.Prepare();
        public IDbDataParameter CreateParameter() => cmd.CreateParameter();
        public IDataParameterCollection Parameters => cmd.Parameters;
        [AllowNull] public string CommandText { get => cmd.CommandText; set => cmd.CommandText = value; }
        public int CommandTimeout { get => cmd.CommandTimeout; set => cmd.CommandTimeout = value; }
        public CommandType CommandType { get => cmd.CommandType; set => cmd.CommandType = value; }
        public UpdateRowSource UpdatedRowSource { get => cmd.UpdatedRowSource; set => cmd.UpdatedRowSource = value; }
        public IDbConnection? Connection { get => cmd.Connection; set => throw new NotSupportedException(); }
        public IDbTransaction? Transaction { get => cmd.Transaction; set => throw new NotSupportedException(); }
        public int ExecuteNonQuery() => throw new NotSupportedException();
        public object ExecuteScalar() => throw new NotSupportedException();
    }
}
