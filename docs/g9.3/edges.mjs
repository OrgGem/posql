// Additional Tedious observations on synthetic data. Run via edges.py from the candidate root.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { resolve } from 'node:path';

const require = createRequire(resolve('tests/clients/orm/tedious/package.json'));
const { Connection, Request, TYPES } = require('tedious');
const zone = process.env.TZ;
assert.ok(['UTC', 'Asia/Ho_Chi_Minh'].includes(zone));
const useUTC = zone === 'UTC';
assert.equal(new Date('2024-01-01T00:00:00Z').getTimezoneOffset(), useUTC ? 0 : -420);
const report = {
  zone, useUTC, tedious: require('tedious/package.json').version,
  driverOnly: [], reads: [], overflow: [], rejections: []
};

async function connect() {
  const session = new Connection({
    server: '127.0.0.1',
    authentication: {
      type: 'default', options: { userName: process.env.POSQL_USER, password: process.env.POSQL_PASSWORD }
    },
    options: {
      useUTC, port: Number(process.env.POSQL_PORT), database: 'Sales', encrypt: true,
      serverName: 'localhost', trustServerCertificate: false, connectTimeout: 8000,
      requestTimeout: 8000, cancelTimeout: 1800,
      cryptoCredentialsDetails: { ca: readFileSync(process.env.SSL_CERT_FILE) }
    }
  });
  const messages = [], transport = [];
  const closed = new Promise(resolve => session.once('end', resolve));
  session.on('errorMessage', e => messages.push(e.number));
  session.on('error', e => {
    assert.deepEqual(messages, [50002]);
    transport.push(e.code);
  });
  await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
  assert.deepEqual(messages, []);
  return {session, messages, transport, closed};
}

function rpc(client, sql, params) {
  const rows = [], metadata = [], done = [];
  return new Promise((resolve, reject) => {
    const req = new Request(sql, (error, count) => {
      if (error && ![50001, 50002].includes(error.number)) return reject(error);
      resolve({error: error?.number, count, rows, metadata, done});
    });
    req.on('columnMetadata', cols => metadata.push(cols.map(c =>
      [c.colName, c.type.name, Boolean(c.flags & 1), c.dataLength, c.precision, c.scale])));
    req.on('row', cols => rows.push(cols.map(c => c.value)));
    req.on('done', (n, more) => done.push(['done', n, more]));
    req.on('doneInProc', (n, more) => done.push(['in', n, more]));
    req.on('doneProc', (n, more, code) => done.push(['proc', n, more, code]));
    for (const [name, type, value, opts] of params) req.addParameter(name, TYPES[type], value, opts);
    client.session.execSql(req);
  });
}

const schema = {
  Id: ['Int', false], Sku: ['BigInt', false], Tier: ['TinyInt', false], Stock: ['IntN', true, 2],
  ShiftedStock: ['IntN', true, 4], ShiftedTier: ['Int', false],
  Published: ['Date', true], Updated: ['DateTime2', false, undefined, undefined, 3],
  ExternalId: ['UniqueIdentifier', true, 16], Tag: ['VarBinary', true, 16],
  Effective: ['VarBinary', true, 16], Label: ['NVarChar', true, 160]
};

async function read(client, name, sql, params, columns, expected) {
  const r = await rpc(client, sql, params);
  assert.equal(r.error, undefined, name);
  assert.deepEqual(client.messages, []);
  assert.deepEqual(client.transport, []);
  const expectedMetadata = columns.map(key => {
    const [type, nullable, width, precision, scale] = schema[key];
    return [key, type, nullable, width, precision, scale];
  });
  assert.deepEqual(r.metadata, [expectedMetadata]);
  assert.equal(r.count, expected.length);
  assert.deepEqual(r.done, [['in', expected.length, true], ['proc', undefined, false, 0]]);
  for (const row of r.rows) {
    columns.forEach((key, i) => {
      if (key === 'ExternalId') row[i] = row[i].toLowerCase();
      if (key === 'Sku') {
        assert.notEqual(typeof row[i], 'number');
        row[i] = String(row[i]);
      }
    });
  }
  assert.deepEqual(r.rows, expected, name);
  report.reads.push({name, rows: r.count, metadata: true, done: true});
}

const limits = [
  {side: 'min', op: '-', id: -2147483648, sku: -9223372036854775808n, stock: -32768,
    tier: 0, shiftedStock: -32769, shiftedTier: -1},
  {side: 'max', op: '+', id: 2147483647, sku: 9223372036854775807n, stock: 32767,
    tier: 255, shiftedStock: 32768, shiftedTier: 256}
];
// Values outside the native width cannot be sent with that TDS token.
// These assertions are driver-only, separate from the checked arithmetic below.
for (const [type, low, high] of [
  ['TinyInt', -1, 256], ['SmallInt', -32769, 32768], ['Int', -2147483649, 2147483648],
  ['BigInt', -9223372036854775809n, 9223372036854775808n]
]) {
  assert.throws(() => TYPES[type].validate(low), TypeError);
  assert.throws(() => TYPES[type].validate(high), TypeError);
  report.driverOnly.push({type, belowMinRejected: true, aboveMaxRejected: true});
}

for (const {side, op, id} of limits) {
  for (const column of ['Id', 'Sku']) {
    const c = await connect();
    try {
      const r = await rpc(c, 'SELECT ' + column + op + '1 AS Shifted FROM dbo.Products WHERE Id=@id',
        [['id', 'Int', id]]);
      assert.equal(r.error, 50002, column + side);
      assert.deepEqual(c.messages, [50002]);
      assert.deepEqual(r.rows, []);
      assert.deepEqual(r.metadata, []);
      assert.deepEqual(r.done, [['proc', undefined, false, undefined]]);
      const timer = setTimeout(() => assert.fail('session survived arithmetic overflow'), 3000);
      try { await c.closed; } finally { clearTimeout(timer); }
      assert.ok(c.transport.length <= 1 && c.transport.every(x => ['ECONNRESET', 'ESOCKET'].includes(x)));
      report.overflow.push({column, side, error: r.error, rows: 0, noMetadata: true, closed: true});
    } finally {
      c.session.close();
    }
  }
}

const c = await connect();
try {
  for (const item of limits) {
    const {side, op, id, sku, stock, tier, shiftedStock, shiftedTier} = item;
    await read(c, 'integer-' + side,
      'SELECT Id, Sku, Tier, Stock, Stock' + op + '1 AS ShiftedStock, Tier' + op +
        '1 AS ShiftedTier FROM dbo.Products WHERE Id=@id AND Sku=@sku AND Stock=@stock AND Tier=@tier',
      [['id', 'Int', id], ['tier', 'TinyInt', tier], ['stock', 'SmallInt', stock], ['sku', 'BigInt', sku]],
      ['Id', 'Sku', 'Tier', 'Stock', 'ShiftedStock', 'ShiftedTier'],
      [[id, String(sku), tier, stock, shiftedStock, shiftedTier]]);
  }
  const date = s => new Date(s + (useUTC ? 'Z' : ''));
  for (const [id, text] of [
    [limits[0].id, '1900-02-28T23:59:59.999'], [limits[1].id, '1900-03-01T00:00:00.000'],
    [101, '2000-02-29T23:59:59.999'], [102, '2000-03-01T00:00:00.000']
  ]) {
    const d = date(text.slice(0, 10) + 'T00:00:00.000'), t = date(text);
    await read(c, 'civil-' + text, 'SELECT Id, Published, Updated FROM dbo.Products ' +
      'WHERE Published=@d AND Updated=@t',
      [['d', 'Date', d], ['t', 'DateTime2', t, {scale: 3}]], ['Id', 'Published', 'Updated'], [[id, d, t]]);
  }

  const guid = '00112233-4455-6677-8899-aabbccddeeff';
  const zero = '00000000-0000-0000-0000-000000000000';
  const fallback = Buffer.from('00ff02130415061708190a1b0c1d0e1f', 'hex');
  const r10 = 'SELECT Id, ExternalId, Tag, COALESCE(Tag,@fallback) AS Effective ' +
    'FROM dbo.Products WHERE ExternalId=@guid ORDER BY Id';
  const args = (g, bytes) => [['guid', 'UniqueIdentifier', g],
    ['fallback', 'VarBinary', bytes, {length: bytes.length}]];
  const rejected = await rpc(c, r10, args(guid, Buffer.concat([fallback, Buffer.from([1])])));
  assert.equal(rejected.error, 50001);
  assert.deepEqual(c.messages.splice(0), [50001]);
  assert.deepEqual(rejected.metadata, []);
  assert.deepEqual(rejected.rows, []);
  assert.deepEqual(rejected.done, [['proc', undefined, false, undefined]]);
  for (const [name, g, id, tag] of [
    ['lower', guid, 1, null], ['upper', guid.toUpperCase(), 1, null],
    ['zero', zero, limits[0].id, Buffer.from([0])]
  ]) {
    await read(c, 'guid-' + name + '-fallback16', r10, args(g, fallback),
      ['Id', 'ExternalId', 'Tag', 'Effective'], [[id, g.toLowerCase(), tag, tag ?? fallback]]);
  }
  report.rejections.push({name: 'fallback17', error: rejected.error, sameSessionRecovered: true});

  const nfc = 'é'.repeat(40), nfd = 'e\u0301'.repeat(40), emoji = '😀'.repeat(40);
  assert.equal(nfd.normalize('NFC'), nfc);
  for (const [name, length, value, expected] of [
    ['nfc', 50, nfc, [[limits[1].id, nfc]]],
    ['nfd', 80, nfd, [[limits[0].id, nfd]]],
    ['nfd-padded', 4000, nfd.padEnd(4000, ' '), [[limits[0].id, nfd]]],
    ['nfd-distinct-tail', 4000, nfd.padEnd(3999, ' ') + 'Z', []],
    ['emoji', 80, emoji, [[5, emoji]]]
  ]) {
    await read(c, 'label-' + name + '-' + length, 'SELECT Id, Label FROM dbo.Products WHERE Label=@label',
      [['label', 'NVarChar', value, {length}]], ['Id', 'Label'], expected);
  }
  console.log(JSON.stringify(report));
} finally {
  c.session.close();
}
