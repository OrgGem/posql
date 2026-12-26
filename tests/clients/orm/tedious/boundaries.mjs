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

const errors = [];
session.on('errorMessage', info => errors.push(info.number));
session.on('error', err => errors.push(err.code));
try {
  await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
  assert.deepEqual(errors, []);
  for (const id of [null, -2147483648, 2147483647]) assert.deepEqual(await read(id), []);
  // The exact initialization batch is allowed once, before the first read.
  const error = await new Promise(resolve => {
    session.execSqlBatch(new Request(session.getInitialSql(), err => resolve(err?.number)));
  });
  assert.equal(error, 50001);
  assert.deepEqual(await read(1), [1]);
  assert.deepEqual(errors, [50001]);
  console.log(JSON.stringify({ nullInt: true, extremes: true, duplicateInit: error, recovered: true }));
} finally {
  session.close();
}
