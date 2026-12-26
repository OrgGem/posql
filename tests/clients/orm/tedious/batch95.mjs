// Laboratory SQLBatch oracle for the integer projections in EXT-95 and CTE-95.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Request } from 'tedious';
import { session } from './connection92.mjs';

const messages = [];
session.on('errorMessage', e => messages.push(e.number));
session.on('error', e => { throw e; });
await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
try {
  for (const item of JSON.parse(readFileSync(process.argv[2], 'utf8'))) {
    const done = [], rows = [], schemas = [];
    const error = await new Promise(resolve => {
      const command = new Request(item.sql, err => resolve(err));
      command.on('columnMetadata', cols => schemas.push(cols.map(c =>
        [c.colName, c.type.name, Boolean(c.flags & 1), c.dataLength])));
      command.on('row', cols => rows.push(cols.map(c => c.value)));
      command.on('done', (n, more) => done.push([n, more]));
      command.on('doneInProc', () => assert.fail('unexpected DONEINPROC'));
      command.on('doneProc', () => assert.fail('unexpected DONEPROC'));
      session.execSqlBatch(command);
    });
    if (item.reject) {
      assert.equal(error?.number, 50001, item.id);
      assert.deepEqual(messages.splice(0), [50001]);
      assert.deepEqual(rows, []);
      assert.deepEqual(schemas, []);
      assert.deepEqual(done, [[undefined, false]]);
    } else {
      assert.equal(error, undefined, item.id);
      assert.deepEqual(messages, []);
      const columns = item.columns.map(name => name.endsWith('?')
        ? [name.slice(0, -1), 'IntN', true, 4] : [name, 'Int', false, undefined]);
      assert.deepEqual(schemas, [columns], item.id);
      assert.deepEqual(rows, item.rows, item.id);
      assert.deepEqual(done, [[rows.length, false]], item.id);
    }
    console.log(JSON.stringify({id: item.id, error: error?.number ?? null, verifiedRows: rows.length}));
  }
} finally {
  session.close();
}
