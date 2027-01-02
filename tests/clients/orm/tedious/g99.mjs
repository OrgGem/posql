// One physical session per workflow. Compare precision and scale even on empty results.
import assert from 'node:assert/strict';
import {createInterface} from 'node:readline';
import {Request, TYPES} from 'tedious';
import {session} from './connection92.mjs';

async function execute({id,sql,params}) {
  const binds=[], rows=[], done=[], meta=[];
  const error = await new Promise(resolve => {
    const request = new Request(sql, err => resolve(err));
    for (const [name,value] of params) {
      const text = typeof value === 'string';
      binds.push({name:'@'+name,type:text ? 'NVarChar' : 'Int',value,size:text ? 4000 : 0,precision:0,scale:0});
      if (text) request.addParameter(name,TYPES.NVarChar,value,{length:4000});
      else request.addParameter(name,TYPES.Int,value);
    }
    request.on('columnMetadata', fields => meta.push(fields.map(x => {
      const nullable=Boolean(x.flags & 1), type=x.type.name;
      if (type==='DecimalN') {
        assert.equal(x.dataLength,x.precision <= 19 ? 9 : 13);
        return [x.colName,'decimal',nullable,x.precision,x.scale];
      }
      if (type==='Date') return [x.colName,'date',nullable,0,0];
      assert.equal(type,nullable ? 'IntN' : 'Int');
      if (nullable) assert.equal(x.dataLength,4);
      return [x.colName,'int',nullable,0,0];
    })));
    request.on('row', fields => rows.push(fields.map(({value:v},i) => {
      if (v===null) return null;
      const [,kind,,,scale]=meta[0][i];
      if (kind==='date') return v.toISOString().slice(0,10);
      if (kind==='decimal') {
        const fixed=v.toFixed(scale);
        assert.equal(Number(fixed),v);
        assert(Number.isSafeInteger(Number(fixed.replace('.',''))));
        return fixed;
      }
      return v;
    })));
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
