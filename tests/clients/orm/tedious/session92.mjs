// One process per connection. Report server-initiated close independently of request status.
import { createInterface } from 'node:readline';
import { Request } from 'tedious';
import { session } from './connection92.mjs';

const reads = {
  page: 'SELECT c.Id AS CustomerId FROM dbo.Customers AS c WHERE NOT EXISTS ' +
        '(SELECT 1 FROM dbo.Orders AS o WHERE o.CustomerId = c.Id) ORDER BY c.Id OFFSET 1 ROW FETCH NEXT 2 ROWS ONLY',
  pageGroup: 'SELECT s.OrderId, COUNT(*) AS Shipments FROM dbo.Shipments AS s ' +
             'GROUP BY s.OrderId ORDER BY s.OrderId OFFSET 1 ROW FETCH NEXT 1000 ROWS ONLY',
  unmatched: 'SELECT c.Id AS CustomerId FROM dbo.Customers AS c WHERE NOT EXISTS ' +
             '(SELECT 1 FROM dbo.Orders AS o WHERE o.CustomerId = c.Id) ORDER BY c.Id',
  shipped: 'SELECT o.Id AS OrderId FROM dbo.Orders AS o WHERE EXISTS ' +
           '(SELECT 1 FROM dbo.Shipments AS s WHERE s.OrderId = o.Id) ORDER BY o.Id',
  latest: 'WITH Latest AS (SELECT s.OrderId, MAX(s.DeliveredDay) AS LastDay FROM dbo.Shipments AS s ' +
          'GROUP BY s.OrderId) SELECT l.OrderId, l.LastDay FROM Latest AS l ORDER BY l.OrderId',
  old: 'SELECT c.Id FROM dbo.Customers AS c ORDER BY c.Id',
  join: 'SELECT c.Id, r.Code FROM dbo.Customers AS c LEFT JOIN dbo.Regions AS r ON c.RegionId = r.Id ORDER BY c.Id',
  group: 'SELECT p.OrderId, AVG(p.Amount) AS Mean FROM dbo.Payments AS p GROUP BY p.OrderId ORDER BY p.OrderId',
  added: 'SELECT SortKey FROM dbo.Customers ORDER BY Id',
  renamed: 'SELECT RankKey FROM dbo.Customers ORDER BY Id'
};
const emit = v => console.log(JSON.stringify(v));
session.on('error', () => {}); // An unsolicited close is expected on retirement.
// Pause after certificate verification, before LOGIN7. The pinned Tedious
// version calls this method exactly once per fresh SQL-authenticated session.
if (process.argv[2] === 'pause') {
  const login = session.sendLogin7Packet.bind(session);
  session.sendLogin7Packet = () => {
    emit('tls');
    process.stdin.once('data', () => login());
  };
}
await new Promise((resolve, reject) => session.connect(err => err ? reject(err) : resolve()));
const commands = createInterface({ input: process.stdin });
session.on('end', () => {
  emit('closed');
  commands.close();
  process.stdin.pause();
});
commands.on('line', key => {
  if (key === 'cancel') return session.cancel();
  if (key === 'stop') return session.close();
  if (!Object.hasOwn(reads, key)) throw new Error('Unexpected command');
  const rows = [], labels = [];
  const request = new Request(reads[key], err => emit({ error: err?.number ?? err?.code, labels, rows }));
  request.on('columnMetadata', cols => labels.push(...cols.map(c => c.colName)));
  request.on('row', cols => rows.push(cols.map(c => c.value)));
  session.execSqlBatch(request);
});
emit('ready');
