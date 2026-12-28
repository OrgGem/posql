//! META-95. The client compares independently assembled TDS bytes. A recording
//! executor checks the compiled argument order before producing synthetic rows.
use super::relational::{arguments, exchange, rpc};
use super::*;
use std::collections::VecDeque;
use tokio::io::AsyncReadExt;

const CATALOG: &str = include_str!("../../../posql-catalog/src/lab-v5.toml");
const R27: &str = "SELECT c.Id AS CustomerId FROM dbo.Customers AS c WHERE c.Id <= @n AND EXISTS \
    (SELECT 1 FROM dbo.Orders AS o WHERE o.CustomerId = c.Id) ORDER BY c.Id";
const R28: &str = "SELECT o.Id AS OrderId FROM dbo.Orders AS o WHERE o.Id <= @n AND NOT EXISTS \
    (SELECT 1 FROM dbo.OrderLines AS l WHERE l.OrderId = o.Id) ORDER BY o.Id";
const R29: &str = "SELECT p.Id AS ProductId FROM dbo.Products AS p WHERE p.Id <= @n AND p.Id IN \
    (SELECT l.ProductId FROM dbo.OrderLines AS l) ORDER BY p.Id";
const R30: &str = "SELECT c.Id AS CustomerId FROM dbo.Customers AS c WHERE EXISTS \
    (SELECT 1 FROM dbo.Orders AS o WHERE o.CustomerId = c.Id AND EXISTS \
    (SELECT 1 FROM dbo.OrderLines AS l WHERE l.OrderId = o.Id AND l.Quantity >= @n)) ORDER BY c.Id";
const R31: &str = "SELECT o.Id AS OrderId, (SELECT COUNT(*) FROM dbo.OrderLines AS l \
    WHERE l.OrderId = o.Id) AS LineCount FROM dbo.Orders AS o WHERE o.Id <= @n ORDER BY o.Id";
const R32: &str = "SELECT o.Id AS OrderId FROM dbo.Orders AS o WHERE \
    (SELECT MAX(l.Quantity) FROM dbo.OrderLines AS l WHERE l.OrderId = o.Id) >= @n ORDER BY o.Id";
const R33: &str = "SELECT o.Id AS OrderId FROM dbo.Orders AS o WHERE EXISTS \
    (SELECT 1 FROM dbo.Shipments AS s WHERE s.OrderId = o.Id AND s.DeliveredDay <= @n) ORDER BY o.Id";
const R34: &str = "SELECT o.Id AS OrderId, (SELECT MAX(s.DeliveredDay) FROM dbo.Shipments AS s \
    WHERE s.OrderId = o.Id) AS LastDay FROM dbo.Orders AS o WHERE o.Id <= @n ORDER BY o.Id";

struct Reply {
    slots: Vec<BindValue>,
    rows: Vec<Vec<Value>>,
}

struct Executor(VecDeque<Reply>);

impl Backend for Executor {
    async fn execute(
        &mut self,
        plan: &QueryPlan,
        sender: mpsc::Sender<Vec<Value>>,
    ) -> Result<usize, &'static str> {
        let reply = self.0.pop_front().expect("unexpected PG call");
        let spec = plan.catalog.as_ref().unwrap();
        assert!(spec.scoped.is_some() && spec.join.is_none() && spec.relation.is_none());
        assert_eq!(spec.params, reply.slots);
        assert!(!plan.sql.contains("@n"));
        let count = reply.rows.len();
        for row in reply.rows {
            sender.send(row).await.unwrap();
        }
        Ok(count)
    }

    async fn send_cancel(&mut self) -> bool {
        panic!("unexpected cancellation")
    }
}

// Integer projections with at most one nullable output.
pub(super) fn expected(
    names: &[&str],
    nullable: Option<usize>,
    rows: &[Vec<Value>],
    rpc: bool,
    nocount: bool,
) -> Vec<u8> {
    let mut bytes = vec![0x81, names.len() as u8, 0];
    for (i, name) in names.iter().enumerate() {
        bytes.extend([0, 0, 0, 0, u8::from(nullable == Some(i)), 0]); // user type and flags
        if nullable != Some(i) {
            bytes.push(0x38);
        } else {
            bytes.extend([0x26, 4]);
        }
        bytes.push(name.encode_utf16().count() as u8);
        bytes.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    for row in rows {
        bytes.push(0xd1);
        for (i, value) in row.iter().enumerate() {
            match value {
                Value::Int(n) => {
                    if nullable == Some(i) {
                        bytes.push(4);
                    }
                    bytes.extend(n.to_le_bytes());
                }
                Value::Null if nullable == Some(i) => bytes.push(0),
                _ => panic!("unexpected field in test oracle"),
            }
        }
    }
    let flags = u8::from(rpc) | if nocount { 0 } else { 0x10 };
    bytes.extend([if rpc { 0xff } else { 0xfd }, flags, 0, 0xc1, 0]);
    bytes.extend(if nocount { 0_u64 } else { rows.len() as u64 }.to_le_bytes());
    if rpc {
        bytes.extend([0x79, 0, 0, 0, 0, 0xfe]); // RETURNSTATUS then DONEPROC
        bytes.extend([0; 12]);
    }
    bytes
}

async fn check(sql: &str, order: &str, names: &[&str], example: Vec<Vec<Value>>) {
    let catalog = CatalogSnapshot::parse(CATALOG).unwrap();
    let pinned = reload::fixture(QuerySurface::Catalog(catalog.into()));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(4096);
    let mut frames = Vec::new();
    let mut replies = VecDeque::new();
    for nocount in [false, true] {
        let mode = if nocount { "ON" } else { "OFF" };
        frames.push((
            catalog_frame(&format!("SET NOCOUNT {mode}"), None),
            posql_tds::set_ack(),
        ));
        for (is_rpc, n) in [(true, None), (true, Some(17)), (false, Some(17))] {
            let rows = if n.is_none() { vec![] } else { example.clone() };
            let request = if is_rpc {
                let mut frame = rpc(sql, &[n]);
                if n.is_some() {
                    frame[8 + 22 + 4] = 0; // No RPC_NOMETADATA
                }
                frame
            } else {
                catalog_frame(&sql.replace("@n", "17"), None)
            };
            let slots = order
                .chars()
                .map(|c| match c {
                    '1' => BindValue::Int(Some(1)),
                    'n' => BindValue::Int(n),
                    _ => panic!("unexpected slot"),
                })
                .collect();
            frames.push((request, expected(names, Some(1), &rows, is_rpc, nocount)));
            replies.push_back(Reply { slots, rows });
        }
    }
    let pg = Executor(replies);
    let (result, ()) = tokio::join!(requests(server, pg, 1, pinned, &metrics), async {
        for (frame, response) in frames {
            exchange(&mut client, &frame, &response).await;
        }
        client.shutdown().await.unwrap();
    });
    result.unwrap();
    assert_eq!(metrics.queries_started.get(), 6);
    assert_eq!(metrics.queries_rejected.get(), 0);
}

#[tokio::test(start_paused = true)]
async fn predicate_and_scalar_only_expose_outer_columns_and_preserve_slot_order() {
    for (sql, order, label) in [
        (R27, "n1", "CustomerId"),
        (R28, "n1", "OrderId"),
        (R29, "n", "ProductId"),
        (R30, "11n", "CustomerId"),
        (R32, "n", "OrderId"),
        (R33, "1n", "OrderId"),
    ] {
        check(sql, order, &[label], vec![vec![Value::Int(7)]]).await;
    }
    check(
        R31,
        "n",
        &["OrderId", "LineCount"],
        vec![vec![Value::Int(7), Value::Int(0)]],
    )
    .await;
    check(
        R34,
        "n",
        &["OrderId", "LastDay"],
        vec![vec![Value::Int(7), Value::Null]],
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn ctes_produce_one_result_and_no_intermediate_column() {
    let blocks: Vec<_> = include_str!("../../../../docs/g9.5/cte.sql")
        .trim()
        .split("\n\n")
        .collect();
    assert_eq!(blocks.len(), 2);
    for (block, (column, first)) in blocks
        .iter()
        .zip([("LastDay", Value::Null), ("DeliveredCount", Value::Int(1))])
    {
        let (_, sql) = block.split_once('\n').unwrap();
        check(
            sql,
            "n",
            &["OrderId", column],
            vec![
                vec![Value::Int(7), first],
                vec![Value::Int(9), Value::Int(2)],
            ],
        )
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn complete_bad_parameters_reject_before_pg_then_valid_rpc_then_corrupt_frame_closes() {
    let catalog = CatalogSnapshot::parse(CATALOG).unwrap();
    let pinned = reload::fixture(QuerySurface::Catalog(catalog.into()));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(4096);
    let pg = Executor(
        [Reply {
            slots: vec![BindValue::Int(None), BindValue::Int(Some(1))],
            rows: vec![],
        }]
        .into(),
    );
    let (result, ()) = tokio::join!(requests(server, pg, 1, pinned, &metrics), async {
        let mut other = arguments(&[Some(1)]);
        other[3] = b'x';
        let pair = arguments(&[Some(1), Some(1)]);
        for bad in [
            rpc(R27, &[]),
            rpc(R27, &[Some(1), None]),
            catalog_frame(R27, Some(("@n int, @n int", &pair))),
            catalog_frame(R27, Some(("@x int", &other))),
            catalog_frame(R27, Some(("@n int", &other))),
            catalog_frame(R27, Some(("@n bigint", &arguments(&[Some(1)])))),
        ] {
            exchange(&mut client, &bad, &posql_tds::error(50001, true)).await;
        }
        assert_eq!(metrics.queries_started.get(), 0);
        exchange(
            &mut client,
            &rpc(R27, &[None]),
            &expected(&["CustomerId"], None, &[], true, false),
        )
        .await;
        client.write_all(&[3, 1, 0, 7, 0, 0, 1, 0]).await.unwrap();
        assert_eq!(client.read(&mut [0]).await.unwrap(), 0);
    });
    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(metrics.queries_started.get(), 1);
    assert_eq!(metrics.queries_rejected.get(), 6);
}
