// Sequential TDS driver. Duplicate labels stay separate on the wire and in rows.
import assert from 'node:assert/strict';
import {createInterface} from 'node:readline';
import {Request, TYPES} from 'tedious';
import {session} from './connection92.mjs';

async function execute({id,sql,params}) {
  const binds=[], rows=[], done=[], meta=[];
  const error = await new Promise(resolve => {
    const request = new Request(sql, err => resolve(err));
    for (const [name,value] of params) {
      binds.push({name:'@'+name,type:'Int',value,size:0,precision:0,scale:0});
      request.addParameter(name,TYPES.Int,value);
    }
    request.on('columnMetadata', fields => meta.push(fields.map(x => {
      const nullable=Boolean(x.flags & 1), type=x.type.name;
      if (type==='NVarChar') return [x.colName,'nvarchar',nullable,x.dataLength/2];
      if (type==='BitN') {
        assert.equal(x.dataLength,1);
        return [x.colName,'bit',nullable,0];
      }
      assert.equal(type,nullable ? 'IntN' : 'Int');
      if (nullable) assert.equal(x.dataLength,4);
      return [x.colName,'int',nullable,0];
    })));
    request.on('row', fields => rows.push(fields.map(c => c.value)));
    request.on('done', (n,m) => done.push(['plain',n,m]));
    request.on('doneInProc', (n,m) => done.push(['in',n,m]));
    request.on('doneProc', (n,m,s) => done.push(['proc',n,m,s]));
    if (params.length) session.execSql(request);
    else session.execSqlBatch(request);
  });
  const command={sql,binds};
  if (error) {
    assert.equal(error.number,50001);
    assert.deepEqual([meta,rows],[[],[]]);
    return {id,command,error:error.number};
  }
  assert.equal(meta.length,1);
  assert.deepEqual(done,params.length ? [['in',rows.length,true],['proc',undefined,false,0]]
                                    : [['plain',rows.length,false]]);
  return {id,command,metadata:meta[0],result:rows};
}

try {
  await new Promise((resolve,reject) => session.connect(e => e ? reject(e) : resolve()));
  for await (const line of createInterface({input:process.stdin}))
    console.log(JSON.stringify(await execute(JSON.parse(line))));
} finally {
  session.close();
}
