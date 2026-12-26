// Independent TDS driver. Verify result metadata, every field and final completion tokens.
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { Request, TYPES } from 'tedious';
import { session } from './connection92.mjs';

const { cases, queries, fixture } = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const mode = process.argv[3];
const sql = {
  R07: ['Id, Sku, Tier, Stock, Active', 'Sku=@sku'],
  R08: ['Id, Price, Active', 'Price >= @min AND Active = @flag'],
  R09: ['Id, Published, Updated', 'Published >= @from AND Updated < @before'],
  R10: ['Id, ExternalId, Tag, COALESCE(Tag,@fallback) AS Effective', 'ExternalId = @guid'],
  R11: ['Id', 'Id IN (@ids1, @ids2, @ids3) AND (Tier = @tier OR Active IS NULL)'],
  R12: ['Id, CAST(Id AS bigint) AS Wide, COALESCE(Stock,@unit) AS Quantity,' +
        ' CASE WHEN Active = CAST(1 AS bit) THEN 1 ELSE 0 END AS State', 'Id <= @n'],
  R13: ['Id, Label', 'Label = @label'],
  R14: ['Id, Weight, Ratio', 'Weight <= @max AND Ratio >= @lower']
};
const schema = {
  Id: ['Int', false], Sku: ['BigInt', false], Tier: ['TinyInt', false],
  Stock: ['IntN', true, 2], Active: ['BitN', true, 1], Price: ['DecimalN', false, 9, 12, 2],
  Published: ['Date', true], Updated: ['DateTime2', false, undefined, undefined, 3],
  ExternalId: ['UniqueIdentifier', true, 16], Tag: ['VarBinary', true, 16],
  Effective: ['VarBinary', true, 16], Label: ['NVarChar', true, 160],
  Weight: ['FloatN', true, 4], Ratio: ['Float', false], State: ['Int', false],
  Wide: ['BigInt', false], Quantity: ['IntN', true, 2]
};
// Tedious 18.6.1 Request.validateParameters omits the UTC option when checking
// year bounds. A UTC Date at 9999-12-31T23:59:59.999 maps to local year 10000
// under UTC+7. Use local dates end to end for the separate civil-clock run.
const local = process.env.POSQL_LAB_CIVIL_CLOCK === '1';
const date = text => new Date(text + (local ? '' : 'Z'));
function civil(v) {
  if (!local) return v.toISOString().slice(0, -1);
  const pad = (n, width = 2) => String(n).padStart(width, '0');
  return pad(v.getFullYear(), 4) + '-' + pad(v.getMonth() + 1) + '-' + pad(v.getDate()) +
    'T' + pad(v.getHours()) + ':' + pad(v.getMinutes()) + ':' + pad(v.getSeconds()) + '.' +
    pad(v.getMilliseconds(), 3);
}

const params = {
  sku: ['BigInt', BigInt], min: ['Decimal', Number, {precision: 12, scale: 2}], flag: ['Bit'],
  from: ['Date', v => date(v + 'T00:00:00')],
  before: ['DateTime2', date, {scale: 3}],
  fallback: ['VarBinary', v => Buffer.from(v, 'hex'), {length: 16}], guid: ['UniqueIdentifier'],
  ids1: ['Int'], ids2: ['Int'], ids3: ['Int'], n: ['Int'], tier: ['TinyInt'], unit: ['SmallInt'],
  label: ['NVarChar', null, {length: 80}], max: ['Real'], lower: ['Float']
};
function bind(name, value) {
  const [type, convert, options] = params[name];
  return [name, TYPES[type], convert && value !== null ? convert(value) : value, options];
}

function normalize({metadata, value}) {
  if (value === null) return null;
  switch (metadata.colName) {
    case 'Sku': case 'Wide': assert.notEqual(typeof value, 'number'); return String(value);
    case 'Price': return value.toFixed(2);
    case 'Published': return civil(value).slice(0, 10);
    case 'Updated': return civil(value);
    case 'Tag': case 'Effective': return value.toString('hex');
    case 'ExternalId': return value.toLowerCase();
    case 'Weight': assert.equal(Math.fround(value), value); return value;
    default: return value;
  }
}

const errors = [];
session.on('errorMessage', info => errors.push(info.number));
session.on('error', err => errors.push(err.code));
function query(text, binds = []) {
  return new Promise((resolve, reject) => {
    const metadata = [], rows = [], done = [];
    const r = new Request(text, (err, n) => {
      if (err && err.number !== 50001) return reject(err);
      resolve({error: err?.number, n, rows, metadata, done});
    });
    r.on('columnMetadata', cols => metadata.push(cols.map(c => [
      c.colName, c.type.name, Boolean(c.flags & 1), c.dataLength, c.precision, c.scale
    ])));
    r.on('row', cols => rows.push(cols.map(normalize)));
    r.on('done', (n, more) => done.push(['done', n, more]));
    r.on('doneInProc', (n, more) => done.push(['in', n, more]));
    r.on('doneProc', (n, more, status) => done.push(['proc', n, more, status]));
    for (const p of binds) r.addParameter(...p);
    if (binds.length) session.execSql(r);
    else session.execSqlBatch(r);
  });
}

async function verify(id, text, binds, columns, rows) {
  const result = await query(text, binds);
  if (mode === 'baseline') {
    assert.equal(result.error, 50001, id);
    assert.deepEqual(errors.splice(0), [50001]);
    assert.deepEqual(result.rows, []);
    return {id, error: result.error};
  }
  assert.deepEqual(errors, [], id);
  assert.equal(result.error, undefined, id);
  const expected = columns.map(name => {
    const [type, nullable, len, precision, scale] = schema[name];
    return [name, type, nullable, len, precision, scale];
  });
  assert.deepEqual(result.metadata, [expected]);
  assert.deepEqual(result.rows, rows);
  assert.equal(result.n, rows.length);
  assert.deepEqual(result.done, binds.length
    ? [['in', rows.length, true], ['proc', undefined, false, 0]] : [['done', rows.length, false]]);
  return {id, verifiedRows: result.n, metadata: true, done: result.done};
}

async function guards() {
  const all = 'SELECT ' + fixture.columns.join(', ') + ' FROM dbo.Products';
  const full = await verify('full', all + ' ORDER BY Id', [], fixture.columns, fixture.rows);
  const empty = await verify('empty', all + ' WHERE Id < 0 ORDER BY Id', [], fixture.columns, []);
  const negative = [
    'SELECT Id FROM dbo.Products WHERE Sku = @label',
    'SELECT Id FROM dbo.Products WHERE Ratio = @max',
    'SELECT Id FROM dbo.Products WHERE Tag = @fallback',
    'SELECT Id FROM dbo.Products WHERE Label LIKE @label',
    'SELECT Id FROM dbo.Products WHERE Active > @flag',
    'SELECT Id FROM dbo.Products WHERE ExternalId < @guid',
    'SELECT Id FROM dbo.Products WHERE Price = @lower',
    'SELECT Id FROM dbo.Products WHERE Id IN (1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17)',
    'SELECT CAST(Sku AS int) AS Narrow FROM dbo.Products',
    'SELECT Id FROM dbo.Products WHERE Id IN (SELECT Id FROM dbo.Products)',
    'SELECT Id FROM dbo.Products ORDER BY ExternalId'
  ];
  for (const text of negative) {
    const names = [...text.matchAll(/@(\w+)/g)].map(m => m[1]);
    const r = await query(text, names.map(k => bind(k, null)));
    assert.equal(r.error, 50001, text);
    assert.deepEqual(errors.splice(0), [50001]);
    assert.deepEqual(r.rows, []);
  }
  const base = 'SELECT Id FROM dbo.Products WHERE ';
  await verify('unknown', base + 'Id NOT IN (1,NULL) ORDER BY Id', [], ['Id'], []);
  await verify('between', base + 'NOT (Id BETWEEN 2 AND 5) ORDER BY Id', [], ['Id'], [[1],[6]]);
  await verify('recovery', base + 'Id IN (1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16) ORDER BY Id',
    [], ['Id'], fixture.rows.map(r => [r[0]]));
  // A custom PG plan can fold an overflowing constant in an unselected arm.
  await verify('case', 'SELECT CASE WHEN Id > 0 THEN 1 ELSE 2147483647+1 END AS State ' +
    'FROM dbo.Products WHERE Id=1', [], ['State'], [[1]]);
  const nulls = {
    sku: 'Sku', tier: 'Tier', unit: 'Stock', n: 'Id', flag: 'Active', min: 'Price',
    from: 'Published', before: 'Updated', guid: 'ExternalId', label: 'Label',
    max: 'Weight', lower: 'Ratio'
  };
  for (const [name, column] of Object.entries(nulls)) {
    await verify(name, base + column + ' = @' + name, [bind(name, null)], ['Id'], []);
  }
  await verify('binary-null', 'SELECT COALESCE(Tag, @fallback) AS Effective FROM dbo.Products WHERE Id=1',
    [bind('fallback', null)], ['Effective'], [[null]]);
  console.log(JSON.stringify({full, empty, rejected: negative.length, recovered: true,
    skippedOverflow: true, typedNulls: Object.keys(nulls).length + 1}));
}

try {
  await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
  assert.deepEqual(errors, []);
  if (mode === 'guards') await guards();
  else for (const {id, args, rows} of cases) {
    const op = id.slice(0, 3);
    const [projection, predicate] = sql[op];
    const text = 'SELECT ' + projection + ' FROM dbo.Products WHERE ' + predicate + ' ORDER BY Id';
    const {columns, params} = queries[op];
    const bindings = params.map((name, i) => bind(name, args[i]));
    // RPC order is independent of the order of references in the query.
    const result = await verify(id, text, bindings.reverse(), columns, rows);
    console.log(JSON.stringify(result));
  }
} finally {
  session.close();
}
