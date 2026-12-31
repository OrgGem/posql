// LIFE-98 uses a real Tedious TLS session. Keep column order and duplicate Id labels.
import assert from 'node:assert/strict';
import {createInterface} from 'node:readline';
import {Request, TYPES} from 'tedious';
import {session} from './connection92.mjs';

const emit = value => console.log(JSON.stringify(value));
const state = {metadata:false, rows:0, rowBytes:0, done:[], callback:null, errors:[]};
session.on('errorMessage', e => state.errors.push(e.number));
session.on('error', e => assert.ok(['ESOCKET','ECONNRESET'].includes(e.code)));
await new Promise((resolve,reject) => session.connect(err => err ? reject(err) : resolve()));
// Tedious consumes ATTENTION internally, and may report ECONNRESET at EOF.
// Observe only the post-login response of the interrupted request. Reassemble
// TDS packet bodies across TLS records. Do not save or log response bytes.
const chunks = [];
let cancelling = false;
function acknowledgement() {
  const raw = Buffer.concat(chunks), bodies = [];
  let end = false;
  for (let pos = 0; pos < raw.length;) {
    assert.ok(!end && pos + 8 <= raw.length);
    assert.equal(raw[pos], 4);
    const size = raw.readUInt16BE(pos+2);
    assert.ok(size > 8 && pos + size <= raw.length);
    end = Boolean(raw[pos+1] & 1);
    bodies.push(raw.subarray(pos+8, pos+size));
    pos += size;
  }
  assert.ok(end);
  const payload = Buffer.concat(bodies);
  let pos = 0, rows = 0;
  if (state.metadata) {
    assert.deepEqual([...payload.subarray(0,3)],[0x81,4,0]);
    // Known COLMETADATA (Id, Id?, N0?, N1?), then complete 214-byte ROWs.
    pos = 3 + 12 + 13 + 19 + 19;
    while (payload[pos] === 0xd1) {
      pos += 214;
      rows++;
    }
    assert.ok(rows >= state.rows && rows < 1000);
  }
  // Exactly one DONE with ATTN, zero command and count, no other terminal.
  const ack = Buffer.alloc(13);
  ack[0] = 0xfd;
  ack[1] = 0x20;
  assert.deepEqual(payload.subarray(pos),ack);
  return {rows,done:[['DONE',0x20,0,0]]};
}

const commands = createInterface({input:process.stdin});
session.on('end', () => {
  commands.close();
  process.stdin.pause();
  setImmediate(() => {
    if (cancelling) state.attention = acknowledgement();
    emit(state);
  });
});

function start(key) {
  if (key === 'lock' || key === 'stream') {
    session.messageIo.securePair.cleartext.on('data', chunk => chunks.push(chunk));
  }
  const wide = key.startsWith('bytes');
  const names = Array.from({length:wide ? 11 : 2}, (_,i) => 'N' + i);
  const text = names.map(n => 'c.Name AS ' + n).join(',');
  const sql = wide ?
    'SELECT o.Id,c.Id,r.Active,' + text + ' FROM dbo.Orders o ' +
    'JOIN dbo.Customers c ON o.CustomerId=c.Id LEFT JOIN dbo.Regions r ON c.RegionId=r.Id ' +
    'WHERE o.Id>@n ORDER BY o.Id' :
    'SELECT c.Id,p.Id,' + text + ' FROM dbo.Customers c LEFT JOIN ' +
    '(SELECT o.Id,o.CustomerId FROM dbo.Orders o WHERE o.Id<=@n) p ON p.CustomerId=c.Id ' +
    'WHERE c.Id=1 ORDER BY c.Id,p.Id';
  const cmd = new Request(sql, err => {
    state.callback = err?.number ?? err?.code ?? 'ok';
    // Error, cancellation, retirement and shutdown must close from the server.
    if (wide && !err) session.close();
  });
  cmd.addParameter('n', TYPES.Int, wide ? 2000 : key === 'late' ? 1001 : 1000);
  cmd.on('columnMetadata', cols => {
    assert.equal(state.metadata,false);
    assert.deepEqual(cols.map(c => [c.colName,c.type.name,c.flags & 1]), [
      ['Id','Int',0], wide ? ['Id','Int',0] : ['Id','IntN',1],
      ...(wide ? [['Active','BitN',1]] : []), ...names.map(n => [n,'NVarChar',1])
    ]);
    state.metadata = true;
  });
  cmd.on('row', cols => {
    assert.ok(state.metadata);
    const i = ++state.rows;
    const values = cols.map(c => c.value);
    if (wide) {
      const bit = i <= Number(key.slice(5)) ? true : null;
      const name = 'x'.repeat(i <= 207 ? 47 : 46);
      assert.deepEqual(values, [2000+i,2000+i,bit,...names.map(() => name)]);
      // ROW + two INT4 + BITN length and data + eleven length-prefixed UTF-16 strings.
      state.rowBytes += 1+4+4+1+Number(bit !== null)+names.length*(2+Buffer.byteLength(name,'utf16le'));
    } else {
      assert.deepEqual(values,[1,i,...names.map(() => 'x'.repeat(50))]);
      state.rowBytes += 1+4+5+names.length*102;
    }
    if (key === 'stream' && i === 1) {
      cmd.pause();
      emit('first');
    }
  });
  cmd.on('done', () => assert.fail('unexpected SQLBatch DONE'));
  cmd.on('doneInProc', (n,more) => state.done.push(['in',n,more]));
  cmd.on('doneProc', (n,more,status) => state.done.push(['proc',n,more,status]));
  session.execSql(cmd);
  return cmd;
}

let active;
commands.on('line', key => {
  if (key === 'resume') active.resume();
  else if (key === 'cancel') {
    cancelling = true;
    session.cancel();
  }
  else if (key === 'disconnect') session.socket.resetAndDestroy();
  else if (['stream','late','lock','bytes21','bytes22','bytes23'].includes(key)) active = start(key);
  else assert.fail('unexpected LIFE-98 action');
});
emit('ready');
