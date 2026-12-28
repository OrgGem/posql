// A real Tedious TLS session. The relay controls only delivery of PG ciphertext.
import assert from 'node:assert/strict';
import {createInterface} from 'node:readline';
import {Request, TYPES} from 'tedious';
import {session} from './connection92.mjs';

const emit = x => console.log(JSON.stringify(x));
const like = String.raw`c.Name LIKE @pattern ESCAPE N'\'`;
const source = ' FROM dbo.Customers c INNER JOIN dbo.Orders o ON c.Id=o.CustomerId' +
               ' WHERE c.Name IS NOT NULL AND ' + like + ' ORDER BY c.Id,o.Id';
const plain = 'SELECT c.Id,c.Name FROM dbo.Customers c WHERE ' + like + ' ORDER BY c.Id';
const emoji = '😀'.repeat(24);
const transport = [];
session.on('error', err => transport.push(err.code));
await new Promise((resolve,reject) => session.connect(e => e ? reject(e) : resolve()));

async function textCases(legacy) {
  const checks = [];
  async function check(test, pattern, expected, sql = plain, length = 50) {
    const rows = [], metadata = [], done = [];
    const status = await new Promise(resolve => {
      const r = new Request(sql, e => resolve(e?.number ?? e?.code ?? 0));
      r.addParameter('pattern', TYPES.NVarChar, pattern, { length });
      r.on('columnMetadata', cols => metadata.push(cols.map(c => [c.colName, c.type.name, c.dataLength, c.flags & 1])));
      r.on('row', cols => rows.push(cols.map(c => c.value)));
      r.on('done', () => assert.fail('SQLBatch marker in RPC result'));
      r.on('doneInProc', (n, more) => done.push(['in', n, more]));
      r.on('doneProc', (n, more, result) => done.push(['proc', n, more, result]));
      session.execSql(r);
    });
    const failed = expected == null;
    assert.equal(status, failed ? 50001 : 0, test);
    assert.deepEqual(rows, expected ?? []);
    assert.deepEqual(metadata, failed ? [] : [[['Id','Int',undefined,0],['Name','NVarChar',100,1]]]);
    assert.deepEqual(done, failed ? [['proc',undefined,false,undefined]] :
        [['in',rows.length,true],['proc',undefined,false,0]]);
    checks.push({test, status, rows:rows.length});
  }
  if (legacy) {
    await check('v6-refusal','Huế%',null);
    await check('v6-equality','Huế',[[1,'Huế '],[2,'Huế']],plain.replace(like, 'c.Name = @pattern'));
    return checks;
  }
  await check('exact','Huế%',[[1,'Huế '],[2,'Huế']]);
  await check('wildcard','H%u%',null);
  await check('space','Huế %',[[1,'Huế ']]);
  await check('lower','huế%',[[9,'huế']]);
  await check('decomposed','Hue\u0302\u0301%',[[8,'Hue\u0302\u0301']]);
  await check('special','\\%\\_\\[%',[[4,'%_[sale']]);
  await check('slash','\\\\%',[[5,'\\sale']]);
  await check('units50',emoji+'x%',[[6,emoji+'x']]);
  await check('units51',emoji+'xy%',null,plain,51);
  await check('wrong-width','H%',null,plain,49);
  await check('no-pattern',null,null);
  await check('unescaped','H_%',null);
  await check('bracket','[%',null);
  await check('dangling','H\\',null);
  await check('missing-escape','H%',null,plain.replace(like,'c.Name LIKE @pattern'));
  await check('no-policy','N%',null, "SELECT r.Id FROM dbo.Regions r WHERE "+like.replace("c.Name","r.Code"));
  await check('shared-equality','H%',null,plain.replace(like,like+' OR c.Name=@pattern'));
  await check('repeated-pattern','\\%\\_\\[%',[[4,'%_[sale']],plain.replace(like,like+' AND '+like));
  await check('recover','Huế%',[[1,'Huế '],[2,'Huế']]);
  return checks;
}

function stream(key, state) {
  // Sixteen columns ensure a 1,000-row response exceeds the relay's 64 KiB gate.
  const labels = Array.from({length:16}, (_, i) => 'V' + i);
  const page = key === 'late' ? '' : ' OFFSET 0 ROWS FETCH NEXT 1000 ROWS ONLY';
  const query = 'SELECT ' + labels.map(label => 'o.Id AS ' + label).join(', ') + source + page;
  const cmd = new Request(query, err => { state.callback = err?.number ?? err?.code ?? 'ok'; });
  cmd.addParameter('pattern', TYPES.NVarChar, 'Huế%', {length:50});
  cmd.on('columnMetadata', cols => {
    assert.equal(state.metadata,false);
    assert.deepEqual(cols.map(c => [c.colName,c.type.name,c.flags & 1]), labels.map(x => [x,'Int',0]));
    state.metadata = true;
  });
  cmd.on('row', cols => {
    assert.ok(state.metadata);
    state.rows++;
    assert.deepEqual(cols.map(c => c.value), labels.map(() => state.rows));
    if (key === 'stream' && state.rows === 1) {
      cmd.pause();
      emit('first');
    }
  });
  cmd.on('done', () => assert.fail('SQLBatch marker in RPC stream'));
  cmd.on('doneInProc', (n, more) => state.done.push(['in',n,more]));
  cmd.on('doneProc', (n, more, result) => state.done.push(['proc',n,more,result]));
  session.execSql(cmd);
  return cmd;
}

if (process.argv[2] === 'text' || process.argv[2] === 'legacy') {
  try {
    emit(await textCases(process.argv[2] === 'legacy'));
    assert.deepEqual(transport,[]);
  } finally { session.close(); }
} else {
  const state = {metadata:false,rows:0,done:[],callback:null,transport};
  const commands = createInterface({input:process.stdin});
  session.on('end', () => {
    commands.close();
    process.stdin.pause();
    setImmediate(() => emit(state));
  });
  let cmd;
  commands.on('line', key => {
    if (key === 'resume') cmd.resume();
    else if (key === 'cancel') session.cancel();
    else if (key === 'disconnect') session.close();
    else if (['stream','late','lock'].includes(key)) cmd = stream(key,state);
    else assert.fail('unexpected input');
  });
  emit('ready');
}
