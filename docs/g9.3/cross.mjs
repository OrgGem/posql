// Black-box SQLBatch checks against the release binaries. Synthetic rows only.
import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';

const dir = resolve('tests/clients/orm/tedious');
const {Request} = createRequire(resolve(dir, 'package.json'))('tedious');
const {session} = await import(pathToFileURL(resolve(dir, 'connection92.mjs')));
const mode = process.argv[2];
const errors = [];
session.on('errorMessage', msg => errors.push(msg.number));
session.on('error', err => errors.push(err.code));
const cases = {};

// SQLBatch avoids any dependence on the old RPC decoder's set of types.
async function check(id, sql, expected, schema) {
  assert(!Object.hasOwn(cases, id));
  const metadata = [], rows = [], done = [];
  const result = await new Promise((resolve, reject) => {
    const request = new Request(sql, (error, n) => {
      if (error && !error.number) return reject(error);
      resolve({number: error?.number, n});
    });
    request.on('columnMetadata', cols => metadata.push(cols.map(c =>
      [c.colName, c.type.name, Boolean(c.flags & 1)])));
    request.on('row', cols => rows.push(cols.map(c => {
      if (c.metadata.type.name !== 'BigInt') return c.value;
      assert.notEqual(typeof c.value, 'number');
      return String(c.value);
    })));
    request.on('done', (n, more) => done.push([n, more]));
    session.execSqlBatch(request);
  });
  if (typeof expected === 'number') {
    assert.equal(result.number, expected, id);
    assert.deepEqual(errors.splice(0), [expected], id);
    assert.deepEqual(rows, [], id);
    cases[id] = {error: result.number, verifiedRows: 0};
    return;
  }
  assert.equal(result.number, undefined, id);
  assert.deepEqual(errors, [], id);
  assert.deepEqual(metadata, [schema], id);
  assert.deepEqual(rows, expected, id);
  assert.equal(result.n, expected.length, id);
  assert.deepEqual(done, [[expected.length, false]], id);
  cases[id] = {verifiedRows: result.n, metadata: true, done: true};
}

const ints = (...names) => names.map(name => [name, 'Int', false]);
const ids = ints('Id');
const wide = [['N', 'BigInt', false]];
const customers = 'SELECT Id FROM dbo.Customers';
const products = 'SELECT Id FROM dbo.Products';
const first = customers + ' WHERE Id=1';
async function baseline(current) {
  const all = customers + ' ORDER BY Id';
  await check('before', all, [[1],[2],[3]], ids);
  for (const [id, where, matches] of [
    ['or', 'Id=1 OR Id=3', [1,3]],
    ['not', 'NOT (Id=2)', [1,3]],
    ['in', 'Id IN (1,3)', [1,3]],
    ['between', 'Id BETWEEN 1 AND 2', [1,2]]
  ]) {
    await check(id, customers + ' WHERE ' + where + ' ORDER BY Id',
      current ? matches.map(n => [n]) : 50001, ids);
  }
  for (const [id, expr, value] of [
    ['cast', 'CAST(Id AS bigint)', '1'],
    ['convert', 'CONVERT(bigint, Id)', '1'],
    ['case', 'CASE WHEN Id=1 THEN 1 ELSE 0 END', 1],
    ['coalesce', 'COALESCE(RegionId, 7)', 7],
    ['isnull', 'ISNULL(RegionId, 9)', 9],
    ['add', 'Id+1', 2],
    ['subtract', 'Id-1', 0]
  ]) {
    await check(id, 'SELECT ' + expr + ' AS N FROM dbo.Customers WHERE Id=1',
      current ? [[value]] : 50001, typeof value === 'string' ? wide : ints('N'));
  }
  // A separate control for a table absent from the old catalog.
  await check('products', products + ' WHERE Id=1', current ? [[1]] : 50001, ids);
  await check('after', all, [[1],[2],[3]], ids);
}

async function expressions() {
  // Both indicators must be zero for UNKNOWN. A single CASE would merge F and U.
  const tests = ['Id=1', 'Id=0', 'Stock=0'];
  const values = 'TFU';
  const andTable = ['TFU', 'FFF', 'UFU'];
  const orTable = ['TTT', 'TFU', 'TUU'];
  const flags = {T: [1,0], F: [0,1], U: [0,0]};
  const pair = (expr, col) => 'CASE WHEN (' + expr + ') THEN 1 ELSE 0 END AS ' + col + 'T,' +
      'CASE WHEN NOT (' + expr + ') THEN 1 ELSE 0 END AS ' + col + 'F';
  for (const [i, x] of tests.entries()) {
    for (const [j, y] of tests.entries()) {
      const id = 'truth_' + values[i] + values[j];
      const projection = pair(x + ' AND ' + y, 'A') + ',' + pair(x + ' OR ' + y, 'O');
      const a = andTable[i][j], o = orTable[i][j];
      await check(id, 'SELECT ' + projection + ' FROM dbo.Products WHERE Id=1',
        [[...flags[a], ...flags[o]]], ints('AT', 'AF', 'OT', 'OF'));
      Object.assign(cases[id], {and: a, or: o});
    }
  }
  for (const [id, predicate, rows] of [
    ['group_left', '(Id BETWEEN 2 AND 4 AND Tier=1) OR Active IS NULL', [[2],[3],[6]]],
    ['group_right', 'Id BETWEEN 2 AND 4 AND (Tier=1 OR Active IS NULL)', [[2],[3]]],
    ['not_in_null', 'Id NOT IN (1,NULL)', []],
    ['inclusive', 'Id BETWEEN 2 AND 4', [[2],[3],[4]]]
  ]) {
    await check(id, products + ' WHERE ' + predicate + ' ORDER BY Id', rows, ids);
  }
  await check('typed_nulls', 'SELECT CASE WHEN Id=1 THEN CAST(NULL AS int) ELSE Id END AS A,' +
    'COALESCE(Stock,CAST(NULL AS smallint)) AS B,ISNULL(Stock,CAST(NULL AS smallint)) AS C ' +
    'FROM dbo.Products WHERE Id BETWEEN 1 AND 2 ORDER BY Id', [[null,null,null],[2,-32768,-32768]],
    ['A','B','C'].map(n => [n, 'IntN', true]));
  await check('near_min', 'SELECT Sku+1 AS N FROM dbo.Products WHERE Id=1', [['-9223372036854775807']], wide);
  await check('near_max', 'SELECT Sku-1 AS N FROM dbo.Products WHERE Id=5', [['9223372036854775806']], wide);
  for (const [id, expr] of [
    ['narrow', 'CAST(Id AS smallint)'], ['divide', 'Id/2'], ['function', 'ABS(Id)'],
    ['hidden_case', 'CASE WHEN Id=1 THEN SortKey ELSE Id END']
  ]) {
    await check(id, 'SELECT ' + expr + ' AS N FROM dbo.Customers', 50001);
  }
  await check('different_domains', products + ' WHERE Weight=Ratio', 50001);
  await check('hidden_where', customers + ' WHERE SortKey IS NULL', 50001);
  await check('openjson', products + " WHERE Id IN (SELECT value FROM OPENJSON('[]'))", 50001);
  await check('join', 'SELECT c.Id FROM dbo.Customers c JOIN dbo.Products p ON c.Id=p.Id', 50001);
  await check('after', first, [[1]], ids);
}

async function limits() {
  const cols = Array.from({length: 32}, (_, i) => 'C' + i);
  const many = 'SELECT ' + cols.map(c => 'p.Id AS ' + c).join(',');
  // 192 tokens through the projection, 5 FROM, 54 WHERE, 5 ORDER BY.
  const exact = many + ' FROM dbo.Customers p WHERE ' +
    Array(9).fill('p.Id=1').join(' AND ') + ' ORDER BY p.Id';
  const names = ints(...cols);
  await check('tokens_256', exact, [Array(32).fill(1)], names);
  await check('tokens_257', exact + ';', 50001);
  await check('bytes_8192', first.padEnd(8192), [[1]], ids);
  await check('bytes_8193', first.padEnd(8193), 50001);
  const list = n => 'Id IN (' + Array(n).fill(1).join(',') + ')';
  const where = products + ' WHERE ';
  await check('in_16', where + list(16), [[1]], ids);
  await check('in_17', where + list(17), 50001);
  const binds = where + list(16) + ' OR ' + list(16);
  await check('binds_32', binds, [[1]], ids);
  await check('binds_33', binds + ' OR Id=1', 50001);
  const from = ' FROM dbo.Customers p WHERE p.Id=1';
  await check('columns_32', many + from, [Array(32).fill(1)], names);
  await check('columns_33', many + ',p.Id AS LastId' + from, 50001);
  const sum = n => Array(n).fill('Id').join('+');
  await check('depth_16', 'SELECT ' + sum(16) + ' AS N' + from, [[16]], ints('N'));
  await check('depth_17', 'SELECT ' + sum(17) + ' AS N' + from, 50001);
  // Four 31-node trees, one direct column and the 3-node comparison.
  const trees = cols.slice(0,4).map(c => sum(16) + ' AS ' + c);
  const nodes = 'SELECT ' + trees.join(',') + ',Id' + from;
  await check('nodes_128', nodes, [[16,16,16,16,1]], ints(...cols.slice(0,4), 'Id'));
  await check('nodes_129', nodes + ' ORDER BY Id', 50001);
  await check('after', first, [[1]], ids);
}

try {
  await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
  assert.deepEqual(errors, []);
  switch (mode) {
    case 'old': case 'current': await baseline(mode === 'current'); break;
    case 'expressions': await expressions(); break;
    case 'limits': await limits(); break;
    case 'underflow': await check(mode, 'SELECT Sku-1 AS N FROM dbo.Products WHERE Id=1', 50002); break;
    case 'overflow': await check(mode, 'SELECT Sku+1 AS N FROM dbo.Products WHERE Id=5', 50002); break;
    default: throw new Error('Unrecognized mode');
  }
  console.log(JSON.stringify(cases));
} finally {
  session.close();
}
