// Supplemental checks on the mounted catalog, outside the fixed R01–R03 matrix.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Connection, Request, TYPES } from 'tedious';

const session = new Connection({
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
});

function read(id) {
  return new Promise((resolve, reject) => {
    const values = [];
    const query = 'SELECT c.Id FROM dbo.Customers AS c WHERE c.Id = @id';
    const request = new Request(query, err => err ? reject(err) : resolve(values));
    request.on('row', cols => values.push(cols[0].value));
    request.addParameter('id', TYPES.Int, id);
    session.execSql(request);
  });
}

// 1,001 rows, with the two extreme int values bracketing 1..999.
function stream(sql) {
  return new Promise(resolve => {
    const ids = [];
    const request = new Request(sql, err => resolve({ ids, error: err?.number }));
    request.on('row', cols => ids.push(cols[0].value));
    session.execSqlBatch(request);
  });
}

const errors = [];
session.on('errorMessage', info => errors.push(info.number));
session.on('error', err => errors.push(err.code));
try {
  await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
  assert.deepEqual(errors, []);
  assert.deepEqual(await read(null), []);
  for (const id of [-2147483648, 2147483647]) assert.deepEqual(await read(id), [id]);
  // The exact initialization batch is allowed once, before the first read.
  const error = await new Promise(resolve => {
    session.execSqlBatch(new Request(session.getInitialSql(), err => resolve(err?.number)));
  });
  assert.equal(error, 50001);
  assert.deepEqual(await read(1), [1]);
  assert.deepEqual(errors, [50001]);
  const expected = [-2147483648, ...Array.from({ length: 999 }, (_, i) => i + 1)];
  const top = await stream('SELECT TOP (1000) Id FROM dbo.Customers ORDER BY Id');
  assert.deepEqual(top, { ids: expected, error: undefined });
  const closed = new Promise(resolve => session.once('end', resolve));
  const excess = await stream('SELECT Id FROM dbo.Customers ORDER BY Id');
  assert.deepEqual(excess, { ids: expected, error: 50002 });
  assert.ok(errors.includes(50002));
  await closed;
  console.log(JSON.stringify({
    nullInt: true, extremes: true, duplicateInit: error, recovered: true,
    top: top.ids.length, partial: excess.ids.length, overflow: excess.error, closed: true
  }));
} finally {
  session.close();
}
