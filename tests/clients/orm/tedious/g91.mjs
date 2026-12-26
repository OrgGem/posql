// Independent client for G9.1. Only the read-only lab fixture is used here.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Connection, Request, TYPES } from 'tedious';

const cases = JSON.parse(readFileSync(new URL('../cases.json', import.meta.url), 'utf8'));
const queries = {
  R01: ['SELECT c.Id, c.Name FROM dbo.Customers AS c WHERE c.Id = @id', ['id']],
  R02: ['SELECT TOP (@n) c.Id, c.Name FROM dbo.Customers AS c ORDER BY c.Id', ['n']],
  R03: ['SELECT c.Id, c.Name FROM dbo.Customers AS c ORDER BY c.Id OFFSET @k ROWS FETCH NEXT @n ROWS ONLY', ['k', 'n']],
  Regions: ['SELECT z.Id AS AreaId, z.Code, z.Active FROM dbo.Regions AS z ORDER BY z.Id', []]
};
// Name, TDS type, nullable flag, type-specific length in bytes.
const customers = [['Id', 'Int', false, undefined], ['Name', 'NVarChar', true, 100]];
const regions = [
  ['AreaId', 'Int', false, undefined],
  ['Code', 'NVarChar', false, 100],
  process.argv[2] === 'baseline91' ? ['Active', 'BitN', false, 1] : ['Active', 'Bit', false, undefined]
];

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

// Tedious can report a failed initialization SET even when connect succeeds.
const errors = [];
session.on('errorMessage', info => errors.push(info.number));
session.on('error', err => errors.push(err.code));

async function check({ code, args, rows }) {
  const [sql, names] = queries[code];
  const rpc = code !== 'Regions';
  assert.equal(args.length, names.length);
  const schemas = [];
  const actual = [];
  const done = [];
  const count = await new Promise((resolve, reject) => {
    const request = new Request(sql, (err, n) => err ? reject(err) : resolve(n));
    request.on('columnMetadata', cols => schemas.push(cols.map(col => [
      col.colName, col.type.name, Boolean(col.flags & 1), col.dataLength
    ])));
    request.on('row', cols => actual.push(cols.map(col => col.value)));
    request.on('done', (n, more) => done.push(['done', n, more]));
    request.on('doneInProc', (n, more) => done.push(['doneInProc', n, more]));
    request.on('doneProc', (n, more, status) => done.push(['doneProc', n, more, status]));
    names.forEach((name, i) => request.addParameter(name, TYPES.Int, args[i]));
    if (rpc) session.execSql(request);
    else session.execSqlBatch(request);
  });
  assert.deepEqual(errors, []);
  assert.deepEqual(schemas, [rpc ? customers : regions]);
  assert.deepEqual(actual, rows);
  assert.equal(count, rows.length);
  assert.deepEqual(done, rpc
    ? [['doneInProc', rows.length, true], ['doneProc', undefined, false, 0]]
    : [['done', rows.length, false]]);
  console.log(JSON.stringify({ code, args, verifiedRows: rows.length, metadata: true }));
}

try {
  await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
  assert.deepEqual(errors, []);
  assert.deepEqual([...new Set(cases.map(c => c.code))].sort(), ['R01', 'R02', 'R03']);
  for (const item of cases) await check(item);
  await check({ code: 'Regions', args: [], rows: [[10, 'North', true], [20, 'South', false]] });
} finally {
  session.close();
}
