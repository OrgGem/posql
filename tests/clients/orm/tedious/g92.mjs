// Independent TDS 7.4 observations on the disposable G9.2 fixture.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { session } from './connection92.mjs';
import { Request, TYPES } from 'tedious';

const { cases } = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const baseline = process.argv[3] === 'baseline';
const names = 'SELECT c.Id FROM dbo.Customers AS c WHERE c.Name ';
const count = 'SELECT COUNT(*) FROM dbo.Customers AS c';
const join = 'SELECT c.Id, r.Id AS RegionId, r.Code, r.Active FROM dbo.Customers AS c ';
const on = ' JOIN dbo.Regions AS r ON c.RegionId = r.Id WHERE c.Id <= @n ORDER BY c.Id';
const queries = {
  name_eq: names + '= @name ORDER BY c.Id',
  name_null: names + 'IS NULL ORDER BY c.Id',
  name_not_null: names + 'IS NOT NULL ORDER BY c.Id',
  count_all: count,
  count_region: count + ' WHERE c.RegionId = @n',
  inner: join + 'INNER' + on,
  left: join + 'LEFT' + on
};
const errors = [];
session.on('errorMessage', info => errors.push(info.number));
session.on('error', err => errors.push(err.code));

function schema(op) {
  const id = ['Id', 'Int', false, undefined];
  if (op.startsWith('count')) return [['', 'IntN', true, 4]];
  if (op.startsWith('name')) return [id];
  const left = op === 'left';
  return [id, ['RegionId', left ? 'IntN' : 'Int', left, left ? 4 : undefined],
    ['Code', 'NVarChar', left, 100], ['Active', left ? 'BitN' : 'Bit', left, left ? 1 : undefined]];
}

function query(sql, params = []) {
  const metadata = [], rows = [], done = [];
  return new Promise(resolve => {
    const request = new Request(sql, (err, n) => resolve({ error: err?.number, n, metadata, rows, done }));
    request.on('columnMetadata', cols => metadata.push(cols.map(col => [
      col.colName, col.type.name, Boolean(col.flags & 1), col.dataLength
    ])));
    request.on('row', cols => rows.push(cols.map(col => col.value)));
    request.on('done', (n, more) => done.push(['done', n, more]));
    request.on('doneInProc', (n, more) => done.push(['in', n, more]));
    request.on('doneProc', (n, more, status) => done.push(['proc', n, more, status]));
    for (const param of params) request.addParameter(...param);
    if (params.length) session.execSql(request);
    else session.execSqlBatch(request);
  });
}

async function check({ id, op, args, rows }) {
  const binds = !args.length ? [] : op === 'name_eq'
    ? [['name', TYPES.NVarChar, args[0], { length: 50 }]] : [['n', TYPES.Int, args[0]]];
  const result = await query(queries[op], binds);
  if (baseline && result.error === 50001) {
    assert.deepEqual(errors.splice(0), [50001]);
    console.log(JSON.stringify({ id, error: result.error }));
    return;
  }
  assert.deepEqual(errors, [], id);
  assert.equal(result.error, undefined, id);
  assert.deepEqual(result.metadata, [schema(op)]);
  assert.deepEqual(result.rows, rows);
  assert.equal(result.n, rows.length);
  assert.deepEqual(result.done, binds.length
    ? [['in', rows.length, true], ['proc', undefined, false, 0]]
    : [['done', rows.length, false]]);
  console.log(JSON.stringify({ id, verifiedRows: result.n, metadata: true }));
}

async function guards() {
  for (const [n, name, expected] of [
    [50, null, []], [50, 'Huế\t', []], [4000, 'X'.repeat(4000), []], [1, '', [[7]]],
    [50, 'Huế', [[2], [4]]], [51, '😀'.repeat(25) + 'a', []]
  ]) {
    const r = await query(queries.name_eq, [['name', TYPES.NVarChar, name, { length: n }]]);
    assert.deepEqual(r.rows, expected);
    assert.deepEqual(r.metadata, [schema('name_eq')]);
  }
  const mixed = await query(names + '= @name AND c.Id <= @n ORDER BY c.Id',
    [['n', TYPES.Int, 2], ['name', TYPES.NVarChar, 'Huế', { length: 50 }]]);
  assert.deepEqual(mixed.rows, [[2]]);
  assert.deepEqual(errors, []);
  const blocked = [
    count.replace('COUNT(*)', 'COUNT(c.Id)'), count.replace('COUNT(*)', 'COUNT_BIG(*)'),
    count.replace('COUNT(*)', 'COUNT(DISTINCT c.Id)'), count + ' GROUP BY c.Id',
    'SELECT x.Id FROM dbo.Customers AS x INNER JOIN dbo.Regions AS r ON x.Id = r.Id',
    'SELECT Id FROM dbo.Customers AS x LEFT JOIN dbo.Regions AS r ON x.RegionId = r.Id',
    'SELECT x.Id FROM dbo.Customers AS x LEFT JOIN dbo.Regions AS r ON x.sort_key = r.Id',
    'SELECT x.Id FROM dbo.Customers AS x LEFT JOIN dbo.Customers AS r ON x.RegionId = r.Id',
    'SELECT r.Id FROM dbo.Regions AS r WHERE r.Code IS NULL',
    names + 'LIKE @name', names + '= @name', names + '= @name'
  ];
  for (const [i, sql] of blocked.entries()) {
    const result = await query(sql, i < 9 ? [] : i === 10 ? [['name', TYPES.Int, 10]]
      : [['name', TYPES.NVarChar, i === 11 ? 'a\u0000b' : 'H%', { length: 50 }]]);
    assert.equal(result.error, 50001, sql);
    assert.deepEqual(result.rows, []);
    assert.deepEqual(errors.splice(0), [50001]);
  }
  assert.deepEqual((await query(count)).rows, [[9]]);
  assert.deepEqual(errors, []);
  console.log(JSON.stringify({ guarded: blocked.length, text: 6, mixed: true, recovered: true }));
}

try {
  await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
  assert.deepEqual(errors, []);
  if (process.argv[3] === 'guards') await guards();
  else for (const c of cases) await check(c);
} finally {
  session.close();
}
