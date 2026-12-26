// Repeat one RPC with different integer binds on a single TLS connection.
import assert from 'node:assert/strict';
import { Request, TYPES } from 'tedious';
import { session } from './connection92.mjs';

const closed = new Promise(resolve => session.once('end', resolve));
const errors = [];
session.on('errorMessage', e => errors.push(e.number));
session.on('error', () => assert.deepEqual(errors, [50002]));
const sql = 'SELECT CASE WHEN Id > @n THEN 1 ELSE 2147483647+1 END AS Safe FROM dbo.Products WHERE Id=1';

try {
  await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
  for (const n of [0, 1]) {
    const rows = [];
    let schemas = 0;
    const error = await new Promise(resolve => {
      const req = new Request(sql, err => resolve(err?.number));
      req.addParameter('n', TYPES.Int, n);
      req.on('columnMetadata', () => schemas++);
      req.on('row', fields => rows.push(fields.map(field => field.value)));
      session.execSql(req);
    });
    assert.equal(error, n ? 50002 : undefined);
    assert.deepEqual(errors, n ? [50002] : []);
    assert.deepEqual(rows, n ? [] : [[1]]);
    assert.equal(schemas, n ? 0 : 1);
  }
  const timer = setTimeout(() => assert.fail('expected closure after overflow'), 4000);
  try { await closed; } finally { clearTimeout(timer); }
  console.log(JSON.stringify({unselected: 1, selected: 50002, closed: true}));
} finally {
  session.close();
}
