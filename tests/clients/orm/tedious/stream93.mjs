// A real TLS client. Never count a partial result as successful after ERROR.
import assert from 'node:assert/strict';
import { Request, TYPES } from 'tedious';
import { session } from './connection92.mjs';

const mode = process.argv[2];
assert.ok(['bytes', 'rows', 'early', 'recover', 'join', 'union'].includes(mode));
const messages = [], transport = [], reports = [];
const closed = new Promise(resolve => session.once('end', resolve));
let receivedFailure = false;
session.on('errorMessage', e => {
  messages.push(e.number);
  if (e.number === 50002) receivedFailure = true;
});
session.on('error', e => {
  // A premature disconnect must never stand in for the required TDS ERROR.
  assert.ok(receivedFailure);
  transport.push(e.code);
});
const labels = Array.from({length: 30}, (_, i) => 'L' + i);
const wide = ['Id', 'Tag', ...labels.map(l => 'Label AS ' + l)].join(', ');

function execute(sql, parameter, inspect) {
  const done = [], metadata = [];
  let rows = 0;
  return new Promise(resolve => {
    const req = new Request(sql, (err, n) => resolve({error: err?.number, n, rows, metadata, done}));
    req.on('columnMetadata', cols => metadata.push(cols.map(c => [c.colName, c.type.name])));
    req.on('row', cols => inspect(cols.map(c => c.value), ++rows, req));
    req.on('done', (n, more) => done.push(['done', n, more]));
    req.on('doneInProc', (n, more) => done.push(['in', n, more]));
    req.on('doneProc', (n, more, status) => done.push(['proc', n, more, status]));
    if (parameter !== undefined) {
      req.addParameter('last', TYPES.Int, parameter);
      session.execSql(req);
    } else session.execSqlBatch(req);
  });
}

async function setNoCount(enabled) {
  const r = await execute('SET NOCOUNT ' + (enabled ? 'ON' : 'OFF'));
  assert.equal(r.error, undefined);
  assert.equal(r.rows, 0);
  assert.deepEqual(r.metadata, []);
  assert.deepEqual(r.done, [['done', undefined, false]]);
  assert.deepEqual(messages, []);
}

async function verify(last, rpc, noCount, expectedRows, expectedBytes, fails, slow = false) {
  const cap = rpc ? '@last' : String(last);
  // Formats 3 and 4 share the same assertions for the actual token stream.
  const sql = {
    bytes: 'SELECT ' + wide + ' FROM dbo.Products WHERE (Id > 10000 AND Id <= 10214) OR Id = ' + cap + ' ORDER BY Id',
    early: 'SELECT CAST(Price AS decimal(3,2)) AS TooBig FROM dbo.Products WHERE Id = ' + cap,
    join: 'SELECT o.Id AS OrderId, l.LineNo, l.Quantity FROM dbo.Orders AS o INNER JOIN dbo.OrderLines AS l ' +
          'ON o.Id = l.OrderId WHERE o.Id <= ' + cap + ' ORDER BY o.Id',
    union: 'SELECT o.PreviousOrderId FROM dbo.Orders AS o WHERE o.Id <= ' + cap + ' AND o.Id <= 500 ' +
           'UNION ALL SELECT p.OrderId AS PreviousOrderId FROM dbo.Payments AS p WHERE p.Id <= ' + cap +
           ' ORDER BY PreviousOrderId'
  }[mode] ?? ('SELECT Id, Sku, Tier, Price FROM dbo.Products WHERE Id > 10000 AND Id <= ' + cap + ' ORDER BY Id');
  let bytes = 0, paused = false, resumed = false;
  const result = await execute(sql, rpc ? last : undefined, (values, row, req) => {
    if (slow && row === 1) {
      paused = true;
      req.pause();
      setTimeout(() => { resumed = true; req.resume(); }, 120);
    }
    if (mode === 'bytes') {
      const [id, tag, ...names] = values;
      const tail = row === 215;
      assert.equal(id, tail ? last : row + 10000);
      assert.deepEqual(tag, Buffer.alloc(tail ? last - 10209 : 16, 0xab));
      const label = tail ? 'x'.repeat(59) : '😀'.repeat(40);
      assert.equal(names.length, 30);
      assert.ok(names.every(name => name === label));
      // ROW, fixed INT4, binary length+data, 30 NVARCHAR lengths+UTF-16LE data.
      bytes += 1 + 4 + 2 + tag.length + names.reduce((n, text) => n + 2 + Buffer.byteLength(text, 'utf16le'), 0);
    } else if (mode === 'join') {
      assert.deepEqual(values, [row, 1, row]);
      bytes += 1 + 3 * 4;
    } else if (mode === 'union') {
      // NULL once, 1..499 twice, 500 once. Never emit the extra 501.
      assert.deepEqual(values, [row === 1 ? null : Math.floor(row / 2)]);
      bytes += row === 1 ? 2 : 6; // ROW plus nullable INTN length and optional INT4
    } else {
      assert.deepEqual(values, [row + 10000, String(9007199254740992n + BigInt(row)), row % 256, 12.34]);
      bytes += 1 + 4 + 8 + 1 + 1 + 9; // ROW, INT4, INT8, INT1, DECIMALN.
    }
  });
  assert.equal(result.error, fails ? 50002 : undefined);
  assert.deepEqual(messages.splice(0), fails ? [50002] : []);
  assert.equal(result.rows, expectedRows);
  assert.equal(bytes, expectedBytes);
  assert.equal(paused && resumed, slow);
  const schema = {
    bytes: [['Id','Int'], ['Tag','VarBinary'], ...labels.map(l => [l,'NVarChar'])],
    join: [['OrderId','Int'], ['LineNo','Int'], ['Quantity','Int']],
    union: [['PreviousOrderId','IntN']]
  }[mode] ?? [['Id','Int'], ['Sku','BigInt'], ['Tier','TinyInt'], ['Price','DecimalN']];
  assert.deepEqual(result.metadata, mode === 'early' ? [] : [schema]);
  const count = noCount || fails ? undefined : expectedRows;
  if (rpc) {
    assert.deepEqual(result.done, fails
      ? [['proc', undefined, false, undefined]]
      : [['in', count, true], ['proc', undefined, false, 0]]);
  } else assert.deepEqual(result.done, [['done', count, false]]);
  if (fails) {
    // The server must close the failed session. Do not call session.close()
    // before observing that event. A subsequent process tests recovery.
    const timer = setTimeout(() => assert.fail('session survived an execution error'), 3000);
    try { await closed; } finally { clearTimeout(timer); }
  }
  reports.push({last, rpc, noCount, rows: result.rows, rowBytes: bytes, slow, done: result.done,
                error: result.error ?? null, closedAfterError: fails});
}

try {
  await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
  assert.deepEqual(messages, []);
  if (mode === 'bytes') {
    await verify(10215, false, false, 215, 1048575, false);
    await setNoCount(true);
    await verify(10216, true, true, 215, 1048576, false, true);
    await setNoCount(false);
    await verify(10216, false, false, 215, 1048576, false);
    await verify(10217, true, false, 214, 1044962, true);
  } else if (mode === 'rows') {
    await verify(11000, true, false, 1000, 24000, false);
    await setNoCount(true);
    await verify(11000, false, true, 1000, 24000, false);
    await verify(11001, false, true, 1000, 24000, true);
  } else if (mode === 'join' || mode === 'union') {
    const cap = mode === 'join' ? 1000 : 500;
    const bytes = mode === 'join' ? 13000 : 5996;
    await verify(null, true, false, 0, 0, false);
    await verify(cap, false, false, 1000, bytes, false);
    await setNoCount(true);
    await verify(cap, true, true, 1000, bytes, false, true);
    await verify(cap + 1, true, true, 1000, bytes, true);
  } else if (mode === 'early') {
    await verify(10001, true, false, 0, 0, true);
  } else {
    // A new session must still have count reporting enabled.
    await verify(10001, false, false, 1, 24, false);
  }
  assert.ok(transport.length <= 1);
  assert.ok(transport.every(code => code === 'ESOCKET' || code === 'ECONNRESET'));
  if (mode === 'recover') assert.deepEqual(transport, []);
  console.log(JSON.stringify({mode, reports, transport}));
} finally {
  session.close();
}
