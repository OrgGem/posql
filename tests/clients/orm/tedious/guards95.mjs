// SQLBatch and RPC edges independent from the frozen application matrix.
import { session } from './connection92.mjs';
import { Request, TYPES } from 'tedious';
import assert from 'node:assert/strict';

const mode = process.argv[2];
const observed = [], rejected = [];
const errors = [];
session.on('errorMessage', info => errors.push(info.number));
session.on('error', () => {}); // A terminal 50002 may close the transport.
function run(sql, args) {
  return new Promise(resolve => {
    const rows = [], schema = [], done = [];
    const cmd = new Request(sql, (err, count) => resolve({rows, schema, done, count, error:err?.number}));
    cmd.on('columnMetadata', cols => schema.push(cols.map(c => c.colName + (c.flags & 1 ? '?' : ''))));
    cmd.on('row', cols => rows.push(cols.map(({value, metadata}) =>
      value == null ? null : metadata.type.name === 'BigInt' ? String(value) :
      metadata.type.name === 'DecimalN' ? value.toFixed(metadata.scale) : value)));
    cmd.on('done', (n, more) => done.push(['done',n,more]));
    cmd.on('doneInProc', (n, more) => done.push(['in',n,more]));
    cmd.on('doneProc', (n, more, code) => done.push(['proc',n,more,code]));
    if (args) {
      for (const [name,v] of args) cmd.addParameter(name,TYPES.Int,v);
      session.execSql(cmd);
    } else session.execSqlBatch(cmd);
  });
}
async function check(name, sql, fields, expected, args) {
  const r = await run(sql,args);
  assert.deepEqual(errors, [], name);
  assert.equal(r.error,undefined,name);
  assert.deepEqual(r.schema,[fields.split(' ')],name);
  assert.deepEqual(r.rows,expected,name);
  assert.equal(r.count,expected.length,name);
  assert.deepEqual(r.done,args ? [['in',r.count,true],['proc',undefined,false,0]] :
    [['done',r.count,false]],name);
  observed.push({name, rows:r.count, columns:r.schema[0]});
}
async function reject(name,sql,args) {
  const r = await run(sql,args);
  assert.equal(r.error,50001,name);
  assert.deepEqual(errors.splice(0),[50001],name);
  assert.equal(r.rows.length,0);
  assert.equal(r.schema.length,0);
  rejected.push(name);
}

const ids = (...values) => values.map(v => [v]);
const parameter = n => [['n', n]];

async function predicates() {
  const pay = 'SELECT p.OrderId FROM dbo.Payments AS p';
  const inQuery = (negative, filter = '') =>
    'SELECT o.Id FROM dbo.Orders o WHERE o.Id ' + (negative ? 'NOT ' : '') +
    'IN (' + pay + filter + ') ORDER BY o.Id';
  for (const [name, filter, yes, no] of [
    ['mixed', '', [101,102,104], []],
    ['no-null', ' WHERE p.OrderId IS NOT NULL', [101,102,104], [103,105,106]],
    ['all-null', ' WHERE p.OrderId IS NULL', [], []],
    ['duplicates', ' WHERE p.Id <= 102', [101], [102,103,104,105,106]],
    ['empty', ' WHERE p.Id < 0', [], [101,102,103,104,105,106]],
  ]) {
    await check(name+'-in', inQuery(false,filter), 'Id', ids(...yes));
    await check(name+'-not-in', inQuery(true,filter), 'Id', ids(...no));
  }
  const repeated = 'SELECT o.Id FROM dbo.Orders o WHERE o.Id <= @n AND o.Id IN (' +
    pay + ' WHERE p.Id <= @N) ORDER BY o.Id';
  for (const [n, values] of [[101,[101]], [107,[101,102,104]], [null,[]], [102,[101]]]) {
    await check('reuse-'+n, repeated, 'Id', ids(...values), parameter(n));
  }
  const prefix = 'SELECT c.Id FROM dbo.Customers c WHERE ';
  const exists = 'EXISTS (SELECT 1 FROM dbo.Orders o WHERE c.Id = o.CustomerId)';
  await check('reverse-equality',prefix+exists+' ORDER BY c.Id','Id',ids(1,2,3,4));
  await check('sibling-alias',prefix+exists+' AND '+exists+' ORDER BY c.Id','Id',ids(1,2,3,4));
  await check('self-edge','SELECT x.Id FROM dbo.Orders x WHERE EXISTS (SELECT 1 FROM dbo.Orders y '+
    'WHERE x.PreviousOrderId=y.Id) ORDER BY x.Id','Id',ids(102,103,104,106));
  for (const [id, expr] of [
    ['sibling',exists+' AND '+exists.replace('Orders o','Orders j')],
    ['shadow',exists.replace('Orders o','Orders c').replace('o.CustomerId','c.CustomerId')],
    ['fk-under-or',exists.replace('o.CustomerId','o.CustomerId OR o.Id=102')],
    ['missing-column',exists.replace('o.CustomerId','o.Missing')],
    ['outer-fallback',exists.replace('o.CustomerId','o.CustomerId AND RegionId IS NULL')],
    ['missing-edge',exists.replace('o.CustomerId','o.Id')],
    ['literal-two',exists.replace('SELECT 1','SELECT 2')],
    ['skip-parent',exists.replace('o.CustomerId','o.CustomerId AND EXISTS ('+
       'SELECT 1 FROM dbo.Orders x WHERE x.CustomerId=c.Id)')],
    ['reverse-in','c.Id IN (SELECT o.Id FROM dbo.Orders o)'],
  ]) await reject(id,prefix+expr);
  await reject('missing-param', repeated, [['x',101]]);
  await reject('extra-param', repeated, [['n',101],['x',1]]);
  await reject('duplicate-param', repeated, [['n',101],['n',102]]);
  await check('recovered',repeated,'Id',ids(101),parameter(101));
}

const scalar = 'SELECT o.Id,(SELECT l.Quantity FROM dbo.OrderLines l '+
  'WHERE l.OrderId=o.Id) AS Qty FROM dbo.Orders o WHERE o.Id=@n ORDER BY o.Id';
async function cardinality() {
  await check('zero',scalar,'Id Qty?',[[104,null]],parameter(104));
  await check('one',scalar,'Id Qty?',[[102,1]],parameter(102));
  const r = await run(scalar, parameter(101));
  assert.deepEqual(errors,[50002]);
  assert.equal(r.error,50002);
  assert.equal(r.rows.length,0);
  assert.ok(!r.done.some(([kind,,more,code])=>kind==='proc'&&!more&&code===0));
}

async function definitions() {
  const first = 'SELECT o.Id AS Key1 FROM dbo.Orders o';
  const second = 'SELECT a.Key1 FROM MyRows a';
  const tail = ' SELECT r.Key1 FROM MyRows r';
  const simple = 'WITH MyRows AS ('+first+')';
  for (const [name, sql] of [
    ['self', 'WITH MyRows AS ('+second+')'+tail],
    ['forward', 'WITH MyRows AS (SELECT a.Key1 FROM Later a), Later AS ('+first+')'+tail],
    ['duplicate-cte', simple+', MYROWS AS ('+first+')'+tail],
    ['duplicate-output', 'WITH MyRows AS (SELECT o.Id AS Key1, o.Id AS key1 FROM dbo.Orders o)'+tail],
    ['not-exported', simple+tail.replace('r.Key1','r.Id')],
    ['unused', simple+' '+first],
    ['multiple', simple+tail+' JOIN MyRows y ON y.Key1=r.Key1'],
    ['write', 'WITH MyRows AS (DELETE FROM dbo.Orders)'+tail],
  ]) await reject(name,sql);
  await check('after-reject', simple+tail+' ORDER BY r.Key1','Key1',ids(101,102,103,104,105,106));
}

try {
  await new Promise((resolve,reject)=>session.connect(err=>err?reject(err):resolve()));
  if (mode==='predicates') await predicates();
  else if (mode==='cardinality') await cardinality();
  else if (mode==='cte') await definitions();
  else assert.fail('unknown group');
  console.log(JSON.stringify({mode,observed,rejected,errors}));
} finally {session.close();}
