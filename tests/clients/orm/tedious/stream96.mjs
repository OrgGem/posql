// Observe page boundaries and distinguish an unpaged late row failure.
import assert from 'node:assert/strict';
import { Request, TYPES } from 'tedious';
import { session } from './connection92.mjs';

const reports = [], errors = [], transport = [];
const closed = new Promise(resolve => session.once('end', resolve));
session.on('errorMessage', e => errors.push(e.number));
session.on('error', e => transport.push(e.code));
const source = 'o.Id AS OrderId, l.LineNo, l.Quantity FROM dbo.Orders AS o ' +
  'INNER JOIN dbo.OrderLines AS l ON o.Id=l.OrderId ORDER BY o.Id, l.LineNo';

async function page(skip, take, expected, slow = false) {
  const fails = take === undefined;
  const top = skip === undefined && !fails;
  const sql = (top ? 'SELECT TOP (@take) ' : 'SELECT ') + source +
    (skip === undefined ? '' : ' OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY');
  const done = [], schema = [];
  let rows = 0, paused = false, resumed = false;
  const error = await new Promise(resolve => {
    const cmd = new Request(sql, err => resolve(err?.number ?? null));
    if (skip !== undefined) cmd.addParameter('skip', TYPES.Int, skip);
    if (!fails) cmd.addParameter('take', TYPES.Int, take);
    cmd.on('columnMetadata', cols => schema.push(cols.map(c => [c.colName, c.type.name, c.flags & 1])));
    cmd.on('row', cols => {
      const id = (skip ?? 0) + ++rows;
      assert.deepEqual(cols.map(c => c.value), [id, 1, id]);
      if (slow && rows === 1) {
        paused = true;
        cmd.pause();
        setTimeout(() => { resumed = true; cmd.resume(); }, 120);
      }
    });
    cmd.on('done', (n, more) => done.push(['done', n, more]));
    cmd.on('doneInProc', (n, more) => done.push(['in', n, more]));
    cmd.on('doneProc', (n, more, status) => done.push(['proc', n, more, status]));
    if (fails) session.execSqlBatch(cmd);
    else session.execSql(cmd);
  });
  assert.deepEqual(schema, [[['OrderId', 'Int', 0], ['LineNo', 'Int', 0], ['Quantity', 'Int', 0]]]);
  assert.equal(rows, expected);
  assert.equal(paused && resumed, slow);
  assert.equal(error, fails ? 50002 : null);
  assert.deepEqual(errors, fails ? [50002] : []);
  assert.deepEqual(done, fails ? [['done', undefined, false]] :
    [['in', rows, true], ['proc', undefined, false, 0]]);
  if (fails) {
    const timer = setTimeout(() => assert.fail('failed session still open'), 3000);
    try { await closed; } finally { clearTimeout(timer); }
  }
  reports.push({skip, take, rows, rowBytes: 13 * rows, done, error, slow, closedAfterError: fails});
}

try {
  await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
  await page(undefined, 0, 0);
  await page(undefined, 1000, 1000);
  await page(0, 1000, 1000, true);
  await page(1000, 1000, 1);
  await page(1001, 1, 0);
  await page(undefined, undefined, 1000);
  assert.ok(transport.length <= 1 && transport.every(code => ['ESOCKET', 'ECONNRESET'].includes(code)));
  console.log(JSON.stringify({mode: 'page', reports, transport}));
} finally {
  session.close();
}
