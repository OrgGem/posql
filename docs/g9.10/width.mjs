// Inspect Tedious 18.6.1's outgoing TDS packets for this disposable, post-login RPC only.
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { createInterface } from 'node:readline';

const client = pathToFileURL(resolve('tests/clients/orm/tedious/connection92.mjs'));
const { session } = await import(client.href);
const require = createRequire(client);
const { Request, TYPES } = require('tedious');
const sql = "SELECT c.Id FROM dbo.Customers c WHERE c.Id IN (SELECT j.v FROM OPENJSON(@bag) WITH (v int '$') AS j) ORDER BY c.Id";

function inspect(packets, source) {
  if (!packets.length) return {sent:false};
  const raw = Buffer.concat(packets);
  const parts = [];
  for (let i=0; i<raw.length;) {
    assert.equal(raw[i], 3); // RPC
    const len = raw.readUInt16BE(i+2);
    assert.ok(len > 8 && i+len <= raw.length);
    assert.equal(raw[i+6], parts.length+1);
    assert.equal(Boolean(raw[i+1]&1), i+len === raw.length);
    parts.push(raw.subarray(i+8,i+len));
    i += len;
  }
  const message = Buffer.concat(parts);
  let pos = message.readUInt32LE();
  assert.equal(pos, 22);
  assert.deepEqual([...message.subarray(pos,pos+6)], [255,255,10,0,0,0]); // sp_executesql
  pos += 6;
  function text(n) {
    assert.ok(!(n%2) && pos+n <= message.length);
    const value = message.toString('utf16le',pos,pos+n);
    pos += n;
    return value;
  }
  function read(name) {
    assert.equal(text(message[pos++]*2), '@'+name);
    assert.equal(message[pos++], 0); // input
    assert.equal(message[pos++], 0xe7);
    const maximum = message.readUInt16LE(pos);
    pos += 7; // maximum plus collation
    if (maximum !== 65535) {
      const bytes = message.readUInt16LE(pos);
      pos += 2;
      return {maximum, value:text(bytes), plp:false};
    }
    assert.equal(message.readBigUInt64LE(pos), 0xfffffffffffffffen); // unknown PLP length
    pos += 8;
    let value = '';
    for (;;) {
      const bytes = message.readUInt32LE(pos);
      pos += 4;
      if (!bytes) break;
      value += text(bytes);
    }
    return {maximum, value, plp:true};
  }
  assert.equal(read('statement').value, sql);
  const declaration = read('params').value;
  const {maximum,value,plp} = read('bag');
  assert.equal(pos, message.length);
  assert.match(declaration, /^@bag nvarchar\((?:\d+|max)\)$/);
  return {sent:true, packets:parts.length, declaration, maximum, plp,
          bytes:2*value.length, intact:value === source};
}

async function execute(units, digit) {
  const source = '[' + ' '.repeat(units-3) + digit + ']';
  assert.equal(source.length, units);
  const packets = [], errors = [], rows = [], metadata = [], done = [];
  const capture = data => packets.push(Buffer.from(data));
  const onError = e => errors.push(e.number);
  // Attach after the handshake. No login packet, query or payload is written to the report.
  const stream = session.messageIo.outgoingMessageStream;
  stream.on('data', capture);
  session.on('errorMessage', onError);
  try {
    const error = await new Promise(resolve => {
      const request = new Request(sql, resolve);
      request.addParameter('bag', TYPES.NVarChar, source); // Deliberately omit length.
      request.on('columnMetadata', cols => metadata.push(cols.map(c => [c.colName,c.type.name,c.flags&1])));
      request.on('row', cols => rows.push(cols.map(c => c.value)));
      request.on('done', (n,m) => done.push(['plain',n,m]));
      request.on('doneInProc', (n,m) => done.push(['in',n,m]));
      request.on('doneProc', (n,m,s) => done.push(['proc',n,m,s]));
      session.execSql(request);
    });
    return {units, wire:inspect(packets, source), callback:error?.number ?? error?.code ?? 'ok',
            errors, metadata, rows, done};
  } finally {
    stream.off('data', capture);
    session.off('errorMessage', onError);
  }
}

try {
  await new Promise((resolve,reject) => session.connect(e => e ? reject(e) : resolve()));
  console.log(JSON.stringify({tedious:require('tedious/package.json').version}));
  for await (const line of createInterface({input:process.stdin})) {
    console.log(JSON.stringify(await execute(...JSON.parse(line))));
  }
} finally {
  session.close();
}
