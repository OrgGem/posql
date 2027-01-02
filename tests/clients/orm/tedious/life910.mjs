// LIFE-910. Exercise one T-SQL request after NOCOUNT on an isolated TLS connection.
import assert from 'node:assert/strict';
import {createInterface} from 'node:readline';
import {Request, TYPES} from 'tedious';
import {session} from './connection92.mjs';

const [, , mode, count] = process.argv;
assert.ok(['rpc', 'batch'].includes(mode) && ['on', 'off'].includes(count));
const rpc = mode === 'rpc';
const emit = v => console.log(JSON.stringify(v));
const state = {rows:0, metadata:false, done:[], errors:[], callback:null};
const nameAt = i => 'x'.repeat(i <= 389 ? 47 : 46);
const chunks = [];

// Tedious may report ECONNRESET after cancellation. Inspect the actual TDS
// response for every partial ROW and the single terminal ATTN acknowledgement.
function checkAck() {
  const raw = Buffer.concat(chunks), packets = [];
  let end = false;
  for (let i=0; i<raw.length;) {
    assert.ok(!end && i+8 <= raw.length && raw[i] === 4);
    const size = raw.readUInt16BE(i+2);
    assert.ok(size > 8 && i+size <= raw.length);
    end = Boolean(raw[i+1] & 1);
    packets.push(raw.subarray(i+8,i+size));
    i += size;
  }
  assert.ok(end);
  const body = Buffer.concat(packets);
  let pos = 0, rows = 0;
  if (state.metadata) {
    const metadata = [0x81,4,0];
    for (const [key, info] of [['Id',[0x38]],['Active',[0x68,1]],
         ...['N0','N1'].map(k => [k,[0xe7,100,0,9,4,0xd0,0,0x34]])]) {
      metadata.push(0,0,0,0,Number(key !== 'Id'),0,...info,key.length,...Buffer.from(key,'utf16le'));
    }
    assert.deepEqual(body.subarray(0,metadata.length),Buffer.from(metadata));
    pos += metadata.length;
    while (body[pos] === 0xd1) {
      ++rows;
      assert.equal(body.readInt32LE(++pos),2000+rows);
      pos += 4;
      assert.equal(body[pos++],0); // missing Region, NULL BITN
      const name = nameAt(rows);
      for (let k=0; k<2; ++k) {
        const len = body.readUInt16LE(pos);
        pos += 2;
        assert.equal(len,2*name.length);
        assert.equal(body.toString('utf16le',pos,pos+len),name);
        pos += len;
      }
    }
  }
  assert.ok(rows >= state.rows && rows < 1000);
  const ack = Buffer.alloc(13);
  ack[0] = 0xfd;
  ack[1] = 0x20;
  assert.deepEqual(body.subarray(pos),ack);
  state.ack = {rows,done:[['DONE',32,0,0]]};
}

session.on('errorMessage', e => state.errors.push(e.number));
session.on('error', e => assert.ok(['ESOCKET','ECONNRESET'].includes(e.code)));
await new Promise((resolve,reject) => session.connect(err => err ? reject(err) : resolve()));
await new Promise((resolve,reject) =>
  session.execSqlBatch(new Request('SET NOCOUNT '+count.toUpperCase(), err => err ? reject(err) : resolve())));

const commands = createInterface({input:process.stdin});
let active, cancelling = false;
session.on('end', () => {
  commands.close();
  process.stdin.pause();
  setImmediate(() => {
    if (cancelling) checkAck();
    emit(state);
  });
});

function start(key) {
  const fresh = key === 'fresh', wide = key.startsWith('bytes');
  const names = Array.from({length:wide ? 11 : 2}, (_,i) => 'N'+i);
  const columns = names.map(n => 'c.Name AS '+n).join(',');
  const packed = "SELECT j.v FROM OPENJSON(@bag) WITH (v int '$') AS j";
  const literal = '1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,3001';
  const sql = fresh ? 'SELECT c.SortKey FROM dbo.Customers c WHERE c.Id IN ('+packed+') ORDER BY c.Id' :
    'SELECT c.Id,r.Active,'+columns+' FROM dbo.Customers c LEFT JOIN dbo.Regions r ON c.RegionId=r.Id ' +
    'WHERE c.Id NOT IN ('+(rpc ? packed : literal)+') ORDER BY c.Id';
  if (key === 'lock' || key === 'stream') {
    session.messageIo.securePair.cleartext.on('data', chunk => chunks.push(chunk));
  }
  if (wide) state.rowBytes = 0;
  if (fresh) state.sortKeys = [];
  const cmd = new Request(sql, err => {
    state.callback = err?.number ?? err?.code ?? 'ok';
    if (!err) session.close();
  });
  if (rpc) cmd.addParameter('bag', TYPES.NVarChar,
    key === 'late' || fresh ? '[1,2,3]' : '[1,2,2,3,3001]', {length:4000});
  cmd.on('columnMetadata', cols => {
    assert.equal(state.metadata,false);
    assert.deepEqual(cols.map(c => [c.colName,c.type.name,c.flags&1]),fresh ? [['SortKey','IntN',1]] :
      [['Id','Int',0], ['Active','BitN',1], ...names.map(n => [n,'NVarChar',1])]);
    state.metadata = true;
  });
  cmd.on('row', fields => {
    assert.ok(state.metadata);
    const i = ++state.rows;
    if (fresh) {
      state.sortKeys.push(fields[0].value);
      return;
    }
    const active = wide && i <= Number(key.slice(5)) ? true : null;
    const name = nameAt(i);
    assert.deepEqual(fields.map(f=>f.value), [2000+i, active, ...names.map(()=>name)]);
    if (wide) state.rowBytes += 1+4+1+Number(active !== null)+names.length*(2+2*name.length);
    if (key === 'stream' && i === 1) {
      cmd.pause();
      emit('first');
    }
  });
  cmd.on('done',(n,m) => state.done.push(['plain',n,m]));
  cmd.on('doneInProc',(n,m) => state.done.push(['in',n,m]));
  cmd.on('doneProc',(n,m,s) => state.done.push(['proc',n,m,s]));
  if (rpc) session.execSql(cmd);
  else session.execSqlBatch(cmd);
  return cmd;
}

commands.on('line', key => {
  if (key === 'resume') active.resume();
  else if (key === 'cancel') {
    cancelling = true;
    session.cancel();
  } else if (key === 'disconnect') session.socket.resetAndDestroy();
  else if (['stream','late','lock','complete','bytes17','bytes18','bytes19','fresh'].includes(key))
    active = start(key);
  else assert.fail('unexpected LIFE-910 action');
});
emit('ready');
