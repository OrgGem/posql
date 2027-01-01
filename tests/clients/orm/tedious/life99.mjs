// LIFE-99. Intercept only synthetic post-login responses after SET NOCOUNT.
// Driver callbacks alone cannot demonstrate receipt of the terminal token.
import assert from 'node:assert/strict';
import {createInterface} from 'node:readline';
import {Request, TYPES} from 'tedious';
import {session} from './connection92.mjs';

const [, , mode, countMode] = process.argv;
assert.ok(['rpc', 'batch'].includes(mode) && ['on', 'off'].includes(countMode));
const rpc = mode === 'rpc';
const emit = value => console.log(JSON.stringify(value));
const chunks = [];
const state = {rows:0, done:[], errors:[], callback:null, metadata:false};
const prices = Array.from({length:8}, (_, i) => 'P' + i);
const wideSQL = 'SELECT p.Id,p.Price*p.Price AS Squared FROM dbo.Products p WHERE p.Id=5 ORDER BY p.Id';

function payload() {
  const raw = Buffer.concat(chunks), bodies = [];
  let end = false;
  for (let pos=0; pos<raw.length;) {
    assert.ok(!end && pos+8 <= raw.length);
    assert.equal(raw[pos], 4);
    const length = raw.readUInt16BE(pos+2);
    assert.ok(length > 8 && pos+length <= raw.length);
    end = Boolean(raw[pos+1] & 1);
    bodies.push(raw.subarray(pos+8, pos+length));
    pos += length;
  }
  assert.ok(end);
  return Buffer.concat(bodies);
}

function metadata(wide) {
  const integers = wide ? ['Id'] : ['OrderId','LineNo'];
  const decimals = wide ? ['Squared'] : prices;
  const b = [0x81,integers.length+decimals.length,0];
  for (const label of [...integers, ...decimals]) {
    b.push(0,0,0,0,0,0, ...(integers.includes(label) ? [0x38] : [0x6a,13,25,4]),
           label.length, ...Buffer.from(label, 'utf16le'));
  }
  return Buffer.from(b);
}

function coefficient(body, pos) {
  assert.equal(body[pos], 13);
  assert.equal(body[pos+1], 1);
  return body.readBigUInt64LE(pos+2) + (BigInt(body.readUInt32LE(pos+10)) << 64n);
}

function inspect(wide) {
  const body = payload();
  let pos = 0, rows = 0;
  if (state.metadata) {
    const meta = metadata(wide);
    assert.deepEqual(body.subarray(0,meta.length), meta);
    pos = meta.length;
    while (body[pos] === 0xd1) {
      ++pos;
      ++rows;
      assert.equal(body.readInt32LE(pos), wide ? 5 : rows);
      pos += 4;
      if (wide) {
        state.coefficient = coefficient(body,pos).toString();
        assert.equal(state.coefficient,'999999999998000000000001');
        pos += 14;
      } else {
        assert.equal(body.readInt32LE(pos),1);
        pos += 4;
        for (const _ of prices) {
          assert.equal(coefficient(body,pos),998001n); // 9.99 * 9.99
          pos += 14;
        }
      }
    }
  }
  const done = Buffer.alloc(13);
  done[0] = 0xfd;
  if (wide) {
    assert.equal(rows,1);
    done[1] = 0x10;
    done[3] = 0xc1;
    done[5] = 1;
  } else {
    assert.ok(rows >= state.rows && rows < 1000);
    done[1] = 0x20;
    state.ack = {rows, done:[['DONE',32,0,0]]};
  }
  assert.deepEqual(body.subarray(pos), done);
}

session.on('errorMessage', e => state.errors.push(e.number));
session.on('error', e => assert.ok(['ESOCKET','ECONNRESET'].includes(e.code)));
await new Promise((resolve,reject) => session.connect(err => err ? reject(err) : resolve()));
await new Promise((resolve,reject) => {
  const cmd = new Request('SET NOCOUNT ' + countMode.toUpperCase(), err => err ? reject(err) : resolve());
  session.execSqlBatch(cmd);
});

const commands = createInterface({input:process.stdin});
let active, cancelling = false, wide = false;
session.on('end', () => {
  commands.close();
  process.stdin.pause();
  setImmediate(() => {
    if (cancelling || wide) inspect(wide);
    emit(state);
  });
});

function start(action) {
  wide = action === 'wide';
  const n = action === 'late' ? 1001 : 1000;
  if (['wide','stream','lock'].includes(action)) {
    session.messageIo.securePair.cleartext.on('data', chunk => chunks.push(chunk));
  }
  const sql = wide ? wideSQL :
    'SELECT l.OrderId,l.LineNo,' + prices.map(k => 'p.Price*p.Price AS ' + k).join(',') +
    ' FROM dbo.OrderLines l JOIN dbo.Products p ON p.Id=l.ProductId WHERE l.OrderId<=' +
    (rpc ? '@n' : String(n)) + ' ORDER BY l.OrderId,l.LineNo';
  const cmd = new Request(sql, err => {
    state.callback = err?.number ?? err?.code ?? 'ok';
    if (!err) session.close();
  });
  if (rpc) cmd.addParameter('n', TYPES.Int, n);
  cmd.on('columnMetadata', cols => {
    assert.equal(state.metadata,false);
    assert.deepEqual(cols.map(c => [c.colName,c.type.name,c.flags & 1]), [
      ...(wide ? [['Id','Int',0]] : [['OrderId','Int',0],['LineNo','Int',0]]),
      ...(wide ? ['Squared'] : prices).map(k => [k,'DecimalN',0])
    ]);
    for (const col of cols.slice(wide ? 1 : 2)) {
      assert.deepEqual([col.dataLength,col.precision,col.scale],[13,25,4]);
    }
    state.metadata = true;
  });
  cmd.on('row', cols => {
    assert.ok(state.metadata);
    const i = ++state.rows;
    if (wide) {
      assert.equal(cols[0].value,5);
      state.js = cols[1].value.toFixed(4);
    } else {
      assert.deepEqual(cols.map(c => c.value),[i,1,...prices.map(() => 99.8001)]);
    }
    if (action === 'stream' && i === 1) {
      cmd.pause();
      emit('first');
    }
  });
  cmd.on('done', (n,more) => state.done.push(['plain',n,more]));
  cmd.on('doneInProc', (n,more) => state.done.push(['in',n,more]));
  cmd.on('doneProc', (n,more,status) => state.done.push(['proc',n,more,status]));
  if (rpc) session.execSql(cmd);
  else session.execSqlBatch(cmd);
  return cmd;
}

commands.on('line', key => {
  if (key === 'cancel') {
    cancelling = true;
    session.cancel();
  } else if (key === 'disconnect') session.socket.resetAndDestroy();
  else if (key === 'resume') active.resume();
  else if (['wide','lock','stream','late','complete'].includes(key)) active = start(key);
  else assert.fail('unexpected LIFE-99 action');
});
emit('ready');
