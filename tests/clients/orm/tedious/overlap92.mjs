// Observe a single real TLS stream. The controller never reads TLS contents.
import assert from 'node:assert/strict';
import { createInterface } from 'node:readline';
import { Request } from 'tedious';
import { session } from './connection92.mjs';

const emit = value => console.log(JSON.stringify(value));
const errors = [], done = [], events = [];
let rows = 0, metadata = false, callback = 'not-delivered';
session.on('error', error => { errors.push(error.code); events.push('connection-error'); });
session.on('errorMessage', info => errors.push(info.number));
await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
const commands = createInterface({ input: process.stdin });
session.on('end', () => {
  commands.close();
  process.stdin.pause();
  events.push('end');
  setImmediate(() => emit({closed: true, metadata, rows, done, callback, errors, events}));
});
const key = process.argv[2];
assert.ok(['Name', 'SortKey', 'RankKey'].includes(key));
const labels = Array.from({length: 7}, (_,i) => 'V' + i);
const projections = [...labels.map(label => 'Name AS ' + label), key];
const sql = 'SELECT TOP (1000) ' + projections.join(', ') + ' FROM dbo.Customers ORDER BY Id';
const request = new Request(sql, err => {
  events.push('callback');
  callback = err ? (err.code ?? err.number ?? 'error') : 'success';
});
request.on('columnMetadata', columns => {
  assert.equal(metadata, false);
  const string = label => [label, 'NVarChar', 100, true];
  assert.deepEqual(columns.map(c => [c.colName, c.type.name, c.dataLength, Boolean(c.flags & 1)]),
    [...labels.map(string), key === 'Name' ? string(key) : [key, 'IntN', 4, true]]);
  metadata = true;
});
request.on('done', (n, more) => { done.push([n, more]); events.push('done'); });
request.on('row', cols => {
  assert.equal(metadata, true);
  ++rows;
  const text = String(rows).padStart(50, 'x');
  assert.deepEqual(cols.map(c => c.value),
    [...Array(7).fill(text), key === 'Name' ? text : rows]);
  if (rows === 1) {
    request.pause();
    emit('first');
  }
});
commands.on('line', op => {
  if (op === 'start') session.execSqlBatch(request);
  else if (op === 'resume') request.resume();
  else if (op === 'cancel') session.cancel();
  else if (op === 'disconnect') session.close();
  else throw new Error('Unexpected input');
});
emit('ready');
