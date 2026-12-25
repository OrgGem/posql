// Deliberately retain the driver's normal session initialization.
import { readFileSync } from 'node:fs';
import { Connection, Request, TYPES } from 'tedious';

const options = {
  server: '127.0.0.1',
  authentication: {
    type: 'default',
    options: { userName: process.env.POSQL_USER, password: process.env.POSQL_PASSWORD }
  },
  options: {
    port: Number(process.env.POSQL_PORT), database: 'Sales', encrypt: true, serverName: 'localhost',
    trustServerCertificate: false, connectTimeout: 8000, requestTimeout: 8000,
    cryptoCredentialsDetails: { ca: readFileSync(process.env.SSL_CERT_FILE) }
  }
};

const config = [
  ['tedious-page', 'SELECT TOP (3) Id AS [Value] FROM dbo.Customers ORDER BY Id', [1, 2, 3]],
  ['tedious-id', 'SELECT Id AS [Value] FROM dbo.Customers WHERE Id = @id', [2]]
];

function check([label, sql, expected]) {
  return new Promise(resolve => {
    const session = new Connection(options);
    let finished = false;
    let phase = 'connect';
    const startupErrors = [];
    let serverError;
    let matches = true;
    let rows = 0;
    const finish = err => {
      if (finished) return;
      finished = true;
      const queryMatched = phase === 'query' && !err && !serverError && matches && rows === expected.length;
      const result = {
        label, client: 'Tedious', phase,
        startupErrors, queryMatched, matched: queryMatched && startupErrors.length === 0,
        error: serverError ?? err?.number ?? err?.code ?? (err ? 'client' : null)
      };
      session.close();
      resolve(result);
    };
    session.on('errorMessage', info => {
      if (phase === 'connect') startupErrors.push(info.number);
      else serverError = info.number;
    });
    session.on('error', finish);
    session.once('end', () => finish(new Error('ended')));
    session.connect(error => {
      if (error) return finish(error);
      phase = 'query';
      const request = new Request(sql, finish);
      request.on('row', cols => {
        matches &&= cols.length === 1 && cols[0].value === expected[rows];
        rows++;
      });
      if (label === 'tedious-id') {
        request.addParameter('id', TYPES.Int, 2);
        session.execSql(request);
      } else {
        session.execSqlBatch(request);
      }
    });
  });
}

for (const item of config) console.log(JSON.stringify(await check(item)));
