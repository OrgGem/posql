// One connection per matrix or workflow. Independent typed requests, no SQL from EF.
import assert from 'node:assert/strict';
import {createInterface} from 'node:readline';
import {Request, TYPES} from 'tedious';
import {session} from './connection92.mjs';

const prefix = " WHERE c.Name IS NOT NULL AND c.Name LIKE @prefix ESCAPE N'\\'";
const page = ' OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY';
const lines = ' FROM dbo.Orders AS o JOIN dbo.OrderLines AS l ON l.OrderId=o.Id';
const sql = {
  R44:'SELECT c.Id,c.Name FROM dbo.Customers AS c'+prefix+' ORDER BY c.Id',
  R45:'SELECT c.Id,c.RegionId FROM dbo.Customers AS c WHERE (c.RegionId<>@region OR c.RegionId IS NULL) ORDER BY c.Id',
  R46:'SELECT CASE WHEN EXISTS (SELECT 1 FROM dbo.Orders AS o WHERE o.CustomerId=@cid) THEN CAST(1 AS bit) ELSE CAST(0 AS bit) END',
  R47:'SELECT COUNT(*)'+lines+' WHERE o.CustomerId=@cid',
  R48:'SELECT o.Id, CASE WHEN o.PreviousOrderId IS NULL THEN 0 WHEN o.PreviousOrderId<@pivot THEN 1 ELSE 2 END AS Band FROM dbo.Orders AS o WHERE o.Id<=@n ORDER BY o.Id',
  R49:'SELECT o.CustomerId,COUNT(*) AS Lines'+lines+' GROUP BY o.CustomerId HAVING COUNT(*)>=@minimum ORDER BY o.CustomerId'+page,
  R50:'SELECT c.Id AS CustomerId, COUNT(o.Id) AS Orders FROM dbo.Customers c LEFT JOIN dbo.Orders o ON o.CustomerId=c.Id WHERE c.Id<=@n GROUP BY c.Id ORDER BY c.Id',
  R51:'SELECT c.Id AS CustomerId,o.Id AS OrderId FROM dbo.Customers c INNER JOIN dbo.Orders o ON o.CustomerId=c.Id'+prefix+' ORDER BY c.Id,o.Id'+page,
  R52:'SELECT l.OrderId,l.LineNo,l.ProductId FROM dbo.OrderLines AS l JOIN dbo.Products AS p ON p.Id=l.ProductId WHERE l.OrderId=@orderId AND p.Price>=@price ORDER BY l.LineNo',
  R53:'SELECT TOP (1) o.Id AS OrderId,o.PreviousOrderId FROM dbo.Orders o WHERE o.CustomerId=@cid ORDER BY o.Id DESC',
  R54:'SELECT TOP (2) c.Id,c.Name,c.RegionId FROM dbo.Customers AS c WHERE c.Id=@cid'
};
const roles = {
  R44:['prefix'], R45:['region'], R46:['cid'], R47:['cid'], R48:['pivot','n'],
  R49:['minimum','skip','take'], R50:['n'], R51:['prefix','skip','take'],
  R52:['orderId','price'], R53:['cid'], R54:['cid']
};

async function execute({id,args,countCase}) {
  const code = id.slice(0,3), binds = [], rows = [], done = [], meta = [];
  let text = sql[code], names = roles[code];
  if (countCase) {
    assert.equal(code,'R50');
    text = text.replace('COUNT(o.Id)','COUNT(CASE WHEN o.Id IS NOT NULL THEN 1 END)');
  }
  if (code === 'R43') {
    args = args[0];
    names = args.map((_,i) => 'ids'+(i+1));
    const test = args.length ? 'c.Id IN ('+names.map(n => '@'+n).join(',')+')' : '0=1';
    text = 'SELECT c.Id,c.RegionId FROM dbo.Customers AS c WHERE '+test+' ORDER BY c.Id';
  }
  if (code === 'R48') args = [args[1], args[0]];
  assert.equal(args.length,names.length);
  const error = await new Promise(resolve => {
    const request = new Request(text, err => resolve(err));
    names.forEach((name,i) => {
      let type = 'Int', value = args[i], opts = {};
      if (name === 'prefix') {
        type = 'NVarChar';
        value = value.replace(/[\\%_\[]/g, '\\$&') + '%';
        opts = {length:50};
      } else if (name === 'price') {
        type = 'Decimal';
        opts = {precision:12,scale:2};
        assert.equal(Number(value).toFixed(2),value);
      }
      binds.push({name:'@'+name,type,value,size:opts.length??0,precision:opts.precision??0,scale:opts.scale??0});
      request.addParameter(name,TYPES[type],type === 'Decimal' ? Number(value) : value,opts);
    });
    request.on('columnMetadata', fields => meta.push(fields.map(x => {
      const nullable = Boolean(x.flags & 1);
      const t = x.type.name;
      if (t === 'NVarChar') return [x.colName,'nvarchar',nullable,x.dataLength/2];
      assert.equal(t,t === 'Bit' ? 'Bit' : nullable ? 'IntN' : 'Int');
      if (t === 'IntN') assert.equal(x.dataLength,4);
      return [x.colName,t === 'Bit' ? 'bit' : 'int',nullable,0];
    })));
    request.on('row', fields => rows.push(fields.map(c => c.value)));
    request.on('done', (n,m) => done.push(['plain',n,m]));
    request.on('doneInProc', (n,m) => done.push(['in',n,m]));
    request.on('doneProc', (n,m,s) => done.push(['proc',n,m,s]));
    session.execSql(request);
  });
  const command = {sql:text,binds};
  if (error) {
    assert.equal(error.number,50001);
    assert.deepEqual([meta,rows],[[],[]]);
    return {id,command,error:error.number};
  }
  assert.equal(meta.length,1);
  assert.deepEqual(done,[['in',rows.length,true],['proc',undefined,false,0]]);
  return {id,command,metadata:meta[0],result:rows};
}

try {
  await new Promise((resolve,reject) => session.connect(e => e ? reject(e) : resolve()));
  for await (const line of createInterface({input:process.stdin}))
    console.log(JSON.stringify(await execute(JSON.parse(line))));
} finally {
  session.close();
}
