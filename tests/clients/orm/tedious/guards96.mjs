// A single TLS session. The controller checks PG state between requests.
import assert from 'node:assert/strict';
import { createInterface } from 'node:readline';
import { Request, TYPES } from 'tedious';
import { session } from './connection92.mjs';

function request({ sql, params }) {
  return new Promise(resolve => {
    const rows = [], metadata = [], done = [];
    const cmd = new Request(sql, err => resolve({ rows, metadata, done, error: err?.number ?? null }));
    cmd.on('columnMetadata', cols => metadata.push(cols.map(c => {
      const nullable = Boolean(c.flags & 1);
      assert.equal(c.type.name, nullable ? 'IntN' : 'Int');
      assert.equal(c.dataLength, nullable ? 4 : undefined);
      return c.colName + (nullable ? '?' : '');
    })));
    cmd.on('row', cols => rows.push(cols.map(c => c.value)));
    cmd.on('done', (n, more) => done.push(['done', n, more]));
    cmd.on('doneInProc', (n, more) => done.push(['in', n, more]));
    cmd.on('doneProc', (n, more, status) => done.push(['proc', n, more, status]));
    if (params) {
      for (const [name, value, type = 'Int', options] of params) cmd.addParameter(name, TYPES[type], value, options);
      session.execSql(cmd);
    } else session.execSqlBatch(cmd);
  });
}

const errors = [];
session.on('errorMessage', e => errors.push(e.number));
await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
const commands = createInterface({ input: process.stdin });
try {
  console.log('"ready"');
  for await (const command of commands) {
    const result = await request(JSON.parse(command));
    assert.deepEqual(errors.splice(0), result.error === null ? [] : [result.error]);
    console.log(JSON.stringify(result));
  }
} finally {
  session.close();
}
