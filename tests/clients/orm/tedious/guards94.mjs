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

async function joins() {
  const pair = 'SELECT o.Id AS O,p.Id AS P FROM dbo.Orders o ';
  const payments = ' JOIN dbo.Payments p ON o.Id=p.OrderId';
  const matches = [[101,101],[101,102],[102,103],[104,105],[104,106],[104,107],[null,104],[null,108]];
  await check('right-prefix','SELECT c.Id AS C,o.Id AS O,p.Id AS P FROM dbo.Customers c JOIN dbo.Orders o ON c.Id=o.CustomerId RIGHT'+payments+' ORDER BY p.Id',
    'C? O? P',[[1,101,101],[1,101,102],[2,102,103],[null,null,104],[3,104,105],[3,104,106],[3,104,107],[null,null,108]]);
  await check('full',pair+'FULL'+payments+' ORDER BY p.Id,o.Id','O? P?',
    [[103,null],[105,null],[106,null],...matches.sort((a,b)=>a[1]-b[1])]);
  for (const [key,word] of [['on','AND'],['where','WHERE']]) {
    const rows=[[101,101],[101,102]];
    if (key==='on') rows.push(...[102,103,104,105,106].map(x=>[x,null]));
    await check(key,pair+'LEFT'+payments+' '+word+' p.Id<=@n ORDER BY o.Id,p.Id','O P?',rows,[['n',102]]);
  }
  await reject('missing-fk',pair+'JOIN dbo.Payments p ON o.Id=p.Id');
  await reject('optional-fk',pair+'LEFT'+payments+' OR p.Id=102');
  await reject('ambiguous','SELECT Id FROM dbo.Orders o JOIN dbo.Customers c ON o.CustomerId=c.Id');
  await reject('seventh','SELECT Id FROM dbo.ExternalOrders');
  await reject('missing-bind','SELECT Id FROM dbo.Orders WHERE Id<@n',[['other',101]]);
  await reject('duplicate-bind','SELECT Id FROM dbo.Orders WHERE Id<@n',[['n',101],['n',102]]);
  await check('recovered','SELECT Id FROM dbo.Orders WHERE Id=@n','Id',[[101]],[['n',101]]);
}
async function aggregates() {
  await check('join-count','SELECT o.CustomerId,COUNT(*) AS K,SUM(l.Quantity) AS Q FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId GROUP BY o.CustomerId HAVING MAX(l.LineNo)>1 ORDER BY o.CustomerId',
    'CustomerId K? Q?',[[1,3,4],[2,3,5]]);
  await check('empty-reduce','SELECT COUNT(OrderId) AS K, SUM(Amount) AS S, MIN(Amount) AS Low,MAX(Amount) AS High FROM dbo.Payments WHERE Id<0',
    'K? S? Low? High?',[[0,null,null,null]]);
  await check('count-null','SELECT COUNT(*) AS K, COUNT(Amount) AS V FROM dbo.Payments','K? V?',[[8,6]]);
  await check('empty-group','SELECT CustomerId, COUNT(*) AS K FROM dbo.Orders WHERE Id<0 GROUP BY CustomerId','CustomerId K?',[]);
  await reject('non-group-column','SELECT Id,CustomerId FROM dbo.Orders GROUP BY Id');
  await reject('hidden-in-case','SELECT CASE WHEN CustomerId>0 THEN 1 ELSE 0 END AS V FROM dbo.Orders GROUP BY Id');
  await reject('hidden-order','SELECT Id FROM dbo.Orders GROUP BY Id ORDER BY CustomerId');
  await reject('literal-overflow','SELECT Sku FROM dbo.Products WHERE Sku=-2147483649');
}
async function sets() {
  const l='SELECT PreviousOrderId AS X FROM dbo.Orders WHERE Id<=@n ';
  const r=' SELECT OrderId AS Y FROM dbo.Payments WHERE Id<=@n';
  await check('left-name',l+'INTERSECT'+r+' ORDER BY X','X?',[[null],[101],[102]],[['n',108]]);
  await check('both-empty',l+'UNION ALL'+r+' ORDER BY X','X?',[],[['n',0]]);
  await check('reverse','SELECT OrderId AS X FROM dbo.Payments EXCEPT SELECT PreviousOrderId FROM dbo.Orders ORDER BY X','X?',[[104]]);
  await check('widen','SELECT Id AS X FROM dbo.Orders WHERE Id=101 UNION ALL SELECT Sku FROM dbo.Products WHERE Id=3 ORDER BY X','X',[['0'],['101']]);
  await reject('right-alias',l+'UNION'+r+' ORDER BY Y',[['n',1]]);
  await reject('local-order','SELECT Id FROM dbo.Orders ORDER BY Id UNION SELECT Id FROM dbo.Payments');
  await reject('mixed','SELECT Id FROM dbo.Orders UNION SELECT Id FROM dbo.Payments INTERSECT SELECT Id FROM dbo.Customers');
  await reject('two-widths','SELECT Id FROM dbo.Orders UNION SELECT Id,OrderId FROM dbo.Payments');
  await reject('cross-scope','SELECT o.Id FROM dbo.Orders o UNION SELECT o.Id FROM dbo.Payments p');
  await reject('slot-conflict','SELECT Id FROM dbo.Orders WHERE Id=@n UNION SELECT Id FROM dbo.Products WHERE Active=@n',[['n',1]]);
  await check('after-rejection',l+'EXCEPT'+r+' ORDER BY X','X?',[[105]],[['n',108]]);
}
async function edges() {
  await check('negative-int','SELECT AVG(Quantity) AS A FROM dbo.OrderLines WHERE OrderId=101','A?',[[-1]]);
  await check('half-away','SELECT OrderId,AVG(Amount) AS A FROM dbo.Payments WHERE Id>108 GROUP BY OrderId ORDER BY OrderId',
              'OrderId? A?',[[105,'0.000001'],[106,'-0.000001']]);
  await check('uncapped-group','SELECT COUNT(*) AS K FROM dbo.Payments WHERE Id>108','K?',[[40000]]);
  await check('uncapped-set','SELECT OrderId AS K FROM dbo.Payments WHERE Id>108 UNION SELECT OrderId FROM dbo.Payments WHERE Id>108 ORDER BY K','K?',[[105],[106]]);
  await check('same-label','SELECT p.Id AS P,l.OrderId FROM dbo.Products p JOIN dbo.OrderLines l ON p.Id=l.ProductId WHERE p.Id<=2 ORDER BY p.Id,l.OrderId',
      'P OrderId',[[1,101],[2,103]]);
}
try {
  await new Promise((resolve,reject)=>session.connect(err=>err?reject(err):resolve()));
  if(mode==='standard') {await joins();await aggregates();await sets();}
  else if(mode==='edges') await edges();
  else {
    assert.ok(['SUM','AVG'].includes(mode));
    const r=await run('SELECT '+mode+'(Quantity) AS A FROM dbo.OrderLines WHERE OrderId=101');
    assert.deepEqual(errors,[50002]);
    assert.equal(r.error,50002);
    assert.equal(r.rows.length,0);
  }
  console.log(JSON.stringify({mode,observed,rejected}));
} finally {session.close();}
