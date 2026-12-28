// Independent TDS client with an explicit metadata and completion contract.
import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { performance } from 'node:perf_hooks';
import { Request, TYPES } from 'tedious';
import { session } from './connection92.mjs';

const [file, mode, code, warm, measure, threads] = process.argv.slice(2);
const input = JSON.parse(readFileSync(file, 'utf8'));
const set = op => 'SELECT o.PreviousOrderId FROM dbo.Orders AS o WHERE o.Id <= @n ' +
  op + ' SELECT p.OrderId AS PreviousOrderId FROM dbo.Payments AS p WHERE p.Id <= @n';
const lines = ' FROM dbo.Orders AS o INNER JOIN dbo.Customers AS c ON c.Id=o.CustomerId' +
  ' INNER JOIN dbo.OrderLines AS l ON o.Id=l.OrderId INNER JOIN dbo.Products AS p ON p.Id=l.ProductId';
const pageArgs = {
  W40: ['p','p1'], R35: ['n','take'], R36: ['n','skip','take'], R37: ['skip','take'],
  R38: ['skip','take'], R39: ['n','skip','take'], R40: ['skip','take'],
  R41: ['n','skip','take'], R42: ['afterId','afterLine','take'], O42: ['skip','take']
};
const page = ' OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY';
const orderLines = ' FROM dbo.Orders o INNER JOIN dbo.OrderLines l ON o.Id=l.OrderId';
const sql = {
  W40: 'SELECT [o0].[PreviousOrderId] FROM (SELECT DISTINCT [o].[PreviousOrderId] FROM [dbo].[Orders] AS [o]) AS [o0]' +
    ' ORDER BY [o0].[PreviousOrderId] OFFSET @p ROWS FETCH NEXT @p1 ROWS ONLY',
  R35: 'SELECT TOP (@take) o.Id AS OrderId,l.LineNo,l.Quantity' + orderLines +
    ' WHERE o.Id<=@n ORDER BY l.Quantity DESC,o.Id,l.LineNo',
  R36: 'SELECT c.Id AS CustomerId,o.Id AS OrderId FROM dbo.Customers c LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId WHERE c.Id<=@n ORDER BY o.Id,c.Id' + page,
  R37: 'SELECT o.Id AS OrderId,b.Id AS PriorId FROM dbo.Orders o LEFT JOIN dbo.Orders b ON o.PreviousOrderId=b.Id ORDER BY b.Id DESC,o.Id' + page,
  R38: 'SELECT o.Id AS OrderId,l.LineNo,a.Id AS PaymentId' + orderLines +
    ' LEFT JOIN dbo.Payments a ON o.Id=a.OrderId ORDER BY o.Id,l.LineNo,a.Id' + page,
  R39: 'SELECT o.CustomerId,COUNT(*) AS Orders FROM dbo.Orders o GROUP BY o.CustomerId HAVING COUNT(*)>=@n ORDER BY o.CustomerId' + page,
  R40: 'SELECT DISTINCT o.PreviousOrderId FROM dbo.Orders o ORDER BY o.PreviousOrderId' + page,
  R41: 'SELECT o.Id AS OrderId FROM dbo.Orders o WHERE EXISTS (SELECT 1 FROM dbo.Shipments s WHERE s.OrderId=o.Id AND s.DeliveredDay<=@n) ORDER BY o.Id' + page,
  R42: 'SELECT TOP (@take) o.Id AS OrderId,l.LineNo,l.Quantity' + orderLines +
    ' WHERE o.Id>@afterId OR (o.Id=@afterId AND l.LineNo>@afterLine) ORDER BY o.Id,l.LineNo',
  O42: 'SELECT o.Id AS OrderId,l.LineNo,l.Quantity' + orderLines + ' ORDER BY o.Id,l.LineNo' + page,
  R27: 'SELECT c.Id AS CustomerId FROM dbo.Customers c WHERE c.Id<=@n AND EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId=c.Id) ORDER BY c.Id',
  R28: 'SELECT o.Id AS OrderId FROM dbo.Orders o WHERE o.Id<=@n AND NOT EXISTS (SELECT 1 FROM dbo.OrderLines l WHERE l.OrderId=o.Id) ORDER BY o.Id',
  R29: 'SELECT p.Id AS ProductId FROM dbo.Products p WHERE p.Id<=@n AND p.Id IN (SELECT l.ProductId FROM dbo.OrderLines l) ORDER BY p.Id',
  R30: 'SELECT c.Id AS CustomerId FROM dbo.Customers c WHERE EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId=c.Id AND EXISTS (SELECT 1 FROM dbo.OrderLines l WHERE l.OrderId=o.Id AND l.Quantity>=@n)) ORDER BY c.Id',
  R31: 'SELECT o.Id AS OrderId,(SELECT COUNT(*) FROM dbo.OrderLines l WHERE l.OrderId=o.Id) AS LineCount FROM dbo.Orders o WHERE o.Id<=@n ORDER BY o.Id',
  R32: 'SELECT o.Id AS OrderId FROM dbo.Orders o WHERE (SELECT MAX(l.Quantity) FROM dbo.OrderLines l WHERE l.OrderId=o.Id)>=@n ORDER BY o.Id',
  R33: 'SELECT o.Id AS OrderId FROM dbo.Orders o WHERE EXISTS (SELECT 1 FROM dbo.Shipments s WHERE s.OrderId=o.Id AND s.DeliveredDay<=@n) ORDER BY o.Id',
  R34: 'SELECT o.Id AS OrderId,(SELECT MAX(s.DeliveredDay) FROM dbo.Shipments s WHERE s.OrderId=o.Id) AS LastDay FROM dbo.Orders o WHERE o.Id<=@n ORDER BY o.Id',
  T1: 'WITH [Latest] AS ( SELECT [s].[OrderId], MAX([s].[DeliveredDay]) AS [LastDay] FROM [dbo].[Shipments] AS [s] GROUP BY [s].[OrderId] ) SELECT [l].[OrderId], [l].[LastDay] FROM [Latest] AS [l] WHERE [l].[OrderId] <= @n ORDER BY [l].[OrderId]',
  T2: 'WITH [Delivered] AS ( SELECT [s].[OrderId], [s].[DeliveredDay] FROM [dbo].[Shipments] AS [s] WHERE [s].[DeliveredDay] IS NOT NULL ), [Totals] AS ( SELECT [d].[OrderId], COUNT(*) AS [DeliveredCount] FROM [Delivered] AS [d] GROUP BY [d].[OrderId] ) SELECT [t].[OrderId], [t].[DeliveredCount] FROM [Totals] AS [t] WHERE [t].[OrderId] <= @n ORDER BY [t].[OrderId]',

  R06: 'SELECT c.Id, r.Id AS RegionId, r.Code, r.Active FROM dbo.Customers AS c LEFT JOIN dbo.Regions AS r ON c.RegionId=r.Id WHERE c.Id <= @n ORDER BY c.Id',
  R12: 'SELECT Id, CAST(Id AS bigint) AS Wide, COALESCE(Stock,@unit) AS Quantity, CASE WHEN Active=CAST(1 AS bit) THEN 1 ELSE 0 END AS State FROM dbo.Products WHERE Id<=@n ORDER BY Id',
  R15: 'SELECT o.Id AS OrderId, l.LineNo,c.Id AS CustomerId,p.Id AS ProductId,p.Sku,l.LineTotal' + lines +
    ' WHERE o.Id<=@n ORDER BY o.Id,l.LineNo',
  R16: 'SELECT c.Id AS CustomerId,o.Id AS OrderId FROM dbo.Customers AS c LEFT JOIN dbo.Orders AS o ON c.Id=o.CustomerId WHERE c.Id<=@n ORDER BY c.Id,o.Id',
  R17: 'SELECT o.Id AS OrderId,l.LineNo,p.Id AS ProductId,r.Id AS RegionId,a.Id AS PaymentId,a.Amount' + lines +
    ' LEFT JOIN dbo.Regions AS r ON c.RegionId=r.Id LEFT JOIN dbo.Payments AS a ON o.Id=a.OrderId WHERE o.Id<=@n ORDER BY o.Id,l.LineNo,a.Id',
  R18: 'SELECT o.Id AS OrderId,b.Id AS PriorId FROM dbo.Orders AS o LEFT JOIN dbo.Orders AS b ON o.PreviousOrderId=b.Id WHERE o.Id<=@n ORDER BY o.Id',
  R19: 'SELECT OrderId,COALESCE(SUM(Quantity),0) AS Units,COALESCE(SUM(LineTotal),0.0) AS Total,MIN(Quantity) AS Low,MAX(Quantity) AS High FROM dbo.OrderLines WHERE OrderId<=@n GROUP BY OrderId ORDER BY OrderId',
  R20: 'SELECT CustomerId,COUNT(*) AS Orders FROM dbo.Orders GROUP BY CustomerId HAVING COUNT(*)>=@n ORDER BY CustomerId',
  R21: 'SELECT OrderId,AVG(Amount) AS Mean FROM dbo.Payments WHERE Id<=@n GROUP BY OrderId ORDER BY OrderId',
  R22: 'SELECT DISTINCT RegionId FROM dbo.Customers WHERE Id<=@n',
  R23: set('UNION'), R24: set('UNION ALL'), R25: set('EXCEPT'), R26: set('INTERSECT')
};
const shapes = {
  W40: 'PreviousOrderId?', R35: 'OrderId LineNo Quantity', R36: 'CustomerId OrderId?', R37: 'OrderId PriorId?',
  R38: 'OrderId LineNo PaymentId?', R39: 'CustomerId Orders?', R40: 'PreviousOrderId?',
  R41: 'OrderId', R42: 'OrderId LineNo Quantity', O42: 'OrderId LineNo Quantity',
  R27: 'CustomerId',
  R28: 'OrderId',
  R29: 'ProductId',
  R30: 'CustomerId',
  R31: 'OrderId LineCount?',
  R32: 'OrderId',
  R33: 'OrderId',
  R34: 'OrderId LastDay?',
  T1: 'OrderId LastDay?',
  T2: 'OrderId DeliveredCount?',

  R06: 'Id RegionId? Code? Active?', R12: 'Id Wide Quantity? State',
  R15: 'OrderId LineNo CustomerId ProductId Sku LineTotal', R16: 'CustomerId OrderId?',
  R17: 'OrderId LineNo ProductId RegionId? PaymentId? Amount?', R18: 'OrderId PriorId?',
  R19: 'OrderId Units Total Low? High?', R20: 'CustomerId Orders?', R21: 'OrderId? Mean?',
  R22: 'RegionId?'
};
function expected(op) {
  return (shapes[op] ?? 'PreviousOrderId?').split(' ').map(token => {
    const opt = token.endsWith('?'), name = token.replace('?', '');
    const [type, len, precision, scale] = {
      Total: ['DecimalN',17,38,2], Mean: ['DecimalN',17,38,6],
      LineTotal: ['DecimalN',9,12,2], Amount: ['DecimalN',9,12,2],
      Wide: ['BigInt'], Sku: ['BigInt'], Quantity: op === 'R12' ? ['IntN',2] : ['Int'],
      Code: ['NVarChar',100], Active: ['BitN',1]
    }[name] ?? (opt ? ['IntN',4] : ['Int']);
    return [name, type, opt, len, precision, scale];
  });
}
const errors = [];
session.on('errorMessage', info => errors.push(info.number));
session.on('error', err => errors.push(err.code));
function value({metadata, value}) {
  if (value === null) return null;
  if (metadata.type.name === 'BigInt') {
    assert.notEqual(typeof value, 'number');
    return String(value);
  }
  return metadata.type.name === 'DecimalN' ? value.toFixed(metadata.scale) : value;
}
const sorted = rows => rows.sort(([a],[b]) => (a ?? -Infinity) - (b ?? -Infinity));
async function read(item, connection=session) {
  const op = item.id.split('.')[0], meta = [], rows = [], done = [];
  const names = pageArgs[op];
  const binds = names?.map((name,i) => ['@'+name,item.args[i]]);
  const command = names && {sql:sql[op], types:binds.map(([name]) => ({name,type:'Int'}))};
  let first;
  const start = performance.now();
  const result = await new Promise(resolve => {
    const cmd = new Request(sql[op], (err,n) => resolve({error:err?.number,n}));
    cmd.on('columnMetadata', cols => meta.push(cols.map(c =>
      [c.colName,c.type.name,Boolean(c.flags & 1),c.dataLength,c.precision,c.scale])));
    cmd.on('row', cols => {
      first ??= Math.max(1,Math.round((performance.now()-start)*1000));
      rows.push(cols.map(value));
    });
    cmd.on('done', (n,m) => done.push(['plain', n,m]));
    cmd.on('doneInProc', (n,m) => done.push(['in',n,m]));
    cmd.on('doneProc', (n,m,s) => done.push(['proc',n,m,s]));
    if (names) {
      assert.equal(names.length,item.args.length);
      names.forEach((name,i) => cmd.addParameter(name,TYPES.Int,item.args[i]));
    } else cmd.addParameter('n', TYPES.Int, item.args.at(-1));
    if (op === 'R12') cmd.addParameter('unit',TYPES.SmallInt,item.args[0]);
    connection.execSql(cmd);
  });
  const micros = Math.max(1,Math.round((performance.now()-start)*1000));
  if (mode === 'baseline') {
    assert.equal(result.error,50001);
    assert.deepEqual(errors.splice(0),[50001]);
    assert.equal(rows.length,0);
    return {id:item.id,error:result.error,binds,command};
  }
  assert.deepEqual(errors,[],item.id);
  assert.equal(result.error,undefined);
  assert.deepEqual(meta,[expected(op)],item.id);
  assert.deepEqual(['R22','R23','R24','R25','R26'].includes(op) ? sorted(rows) : rows,item.rows,item.id);
  assert.equal(result.n,rows.length);
  assert.deepEqual(done,[['in',rows.length,true],['proc',undefined,false,0]]);
  if (mode === 'bench') return {micros,first};
  const digest = names && createHash('sha256').update(JSON.stringify(rows)).digest('hex');
  return {id:item.id,verifiedRows:rows.length,metadata:true,done,binds,command,digest};
}

async function bench() {
  const ids = {R06v3:'R06',R12v3:'R12',R12v4:'R12',R12v5:'R12',
               R16v4:'R16',R16v5:'R16',R16v6:'R16',R17v4:'R17',R17v5:'R17'};
  assert.equal(input.id,ids[code] ?? code);
  const lines = createInterface({input:process.stdin})[Symbol.asyncIterator]();
  async function barrier(signal, response) {
    console.log(signal);
    assert.equal((await lines.next()).value,response);
  }
  const pool = [session];
  while (pool.length < Number(threads)) {
    const {session: worker} = await import('./connection92.mjs?worker=' + pool.length);
    worker.on('errorMessage', info => errors.push(info.number));
    worker.on('error', err => errors.push(err.code));
    await new Promise((resolve, reject) => worker.connect(err=>err ? reject(err) : resolve()));
    pool.push(worker);
  }
  const samples = pool.map(() => []), first = pool.map(() => []);
  async function loop(seconds, timed) {
    const start = performance.now();
    await Promise.all(pool.map(async (connection,i) => {
      do {
        const us = await read(input,connection);
        if (timed) { samples[i].push(us.micros); first[i].push(us.first); }
      } while (performance.now()-start < seconds*1000);
    }));
    return Math.round((performance.now()-start)*1000);
  }
  const cold = await Promise.all(pool.map(worker => read(input,worker)));
  await barrier('READY','GO');
  await loop(+warm,false);
  await barrier('WARMED','MEASURE');
  const elapsed_us = await loop(+measure,true);
  await barrier('FINISHED','DUMP');
  console.log(JSON.stringify({elapsed_us,cold_us:cold.map(x=>x.micros),first_us:first.flat(),samples_us:samples.flat(),workers:samples.map(a=>a.length)}));
  for (const c of pool.slice(1)) c.close();
  await lines.return();
}
try {
  await new Promise((resolve,reject) => session.connect(e=> e ? reject(e) : resolve()));
  if (mode === 'bench') await bench();
  else for (const item of input.cases) console.log(JSON.stringify(await read(item)));
} finally {
  session.close();
}
