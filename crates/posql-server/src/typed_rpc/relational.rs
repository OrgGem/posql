//! META-94. Compare to independently specified wire bytes, including empty results.
use super::*;
use std::collections::VecDeque;
use tokio::io::AsyncReadExt;

const CATALOG: &str = include_str!("../../../posql-catalog/src/lab-v4.toml");
const SET: &str = "SELECT o.PreviousOrderId AS K FROM dbo.Orders o WHERE o.Id<=@n \
                   UNION ALL SELECT p.OrderId AS K FROM dbo.Payments p WHERE p.Id<=@n";

pub(super) fn arguments(values: &[Option<i32>]) -> Vec<u8> {
    let mut bytes = vec![];
    for n in values {
        bytes.extend([2, b'@', 0, b'n', 0, 0, 0x26, 4]); // @n, input, INTN(4)
        if let Some(value) = n {
            bytes.push(4);
            bytes.extend(value.to_le_bytes());
        } else {
            bytes.push(0);
        }
    }
    bytes
}

pub(super) fn rpc(sql: &str, values: &[Option<i32>]) -> Vec<u8> {
    catalog_frame(sql, Some(("@n int", &arguments(values))))
}

struct Reply {
    slots: Vec<Option<i32>>,
    refs: usize,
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
        let catalog = plan.catalog.as_ref().unwrap();
        assert!(catalog.relation.is_some());
        assert_eq!(
            catalog.params,
            reply
                .slots
                .into_iter()
                .map(BindValue::Int)
                .collect::<Vec<_>>()
        );
        assert_eq!(plan.sql.matches("$1").count(), reply.refs);
        assert!(!plan.sql.contains('@'));
        let n = reply.rows.len();
        for row in reply.rows {
            sender.send(row).await.unwrap();
        }
        Ok(n)
    }

    async fn send_cancel(&mut self) -> bool {
        panic!("unexpected cancel")
    }
}

pub(super) async fn exchange(client: &mut tokio::io::DuplexStream, frame: &[u8], expected: &[u8]) {
    client.write_all(frame).await.unwrap();
    let (kind, bytes) = posql_tds::receive(client).await.unwrap();
    assert_eq!(kind, 4);
    assert_eq!(bytes, expected);
}

#[tokio::test(start_paused = true)]
async fn set_has_one_slot_and_one_metadata_row_done_sequence_across_both_branches() {
    let catalog = CatalogSnapshot::parse(CATALOG).unwrap();
    let pinned = reload::fixture(QuerySurface::Catalog(catalog.into()));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(4096);
    let pg = Executor(
        [None, Some(17), Some(23)]
            .map(|n| Reply {
                slots: vec![n],
                refs: 2,
                rows: n.map_or_else(Vec::new, |n| vec![vec![Value::Null], vec![Value::Int(n)]]),
            })
            .into(),
    );
    let (result, ()) = tokio::join!(requests(server, pg, 1, pinned, &metrics), async {
        let conflicting = SET.replace("p.Id<=@n", "p.Amount<=@n");
        let duplicate = arguments(&[Some(1), Some(1)]);
        for bad in [
            rpc(SET, &[]),
            rpc(SET, &[Some(1), Some(2)]),
            catalog_frame(SET, Some(("@n int, @n int", &duplicate))),
            catalog_frame(SET, Some(("@n bigint", &arguments(&[Some(1)])))),
            rpc(&conflicting, &[Some(1)]),
        ] {
            exchange(&mut client, &bad, &posql_tds::error(50001, true)).await;
        }
        assert_eq!(metrics.queries_started.get(), 0);
        for (mode, value, count) in [("OFF", None, 0), ("ON", Some(17), 0), ("OFF", Some(23), 2)] {
            let command = catalog_frame(&format!("SET NOCOUNT {mode}"), None);
            exchange(&mut client, &command, &posql_tds::set_ack()).await;
            let mut expected = vec![0x81, 1, 0, 0, 0, 0, 0, 1, 0, 0x26, 4, 1, b'K', 0];
            if let Some(n) = value {
                expected.extend([0xd1, 0, 0xd1, 4, n, 0, 0, 0]);
            }
            let flags = if mode == "ON" { 1 } else { 0x11 };
            expected.extend([0xff, flags, 0, 0xc1, 0, count, 0, 0, 0, 0, 0, 0, 0]);
            expected.extend([0x79, 0, 0, 0, 0, 0xfe]);
            expected.extend([0; 12]);
            exchange(&mut client, &rpc(SET, &[value.map(i32::from)]), &expected).await;
        }
        // A corrupt TDS length cannot be resynchronized. No token, no PG call.
        client.write_all(&[3, 1, 0, 7, 0, 0, 1, 0]).await.unwrap();
        assert_eq!(client.read(&mut [0]).await.unwrap(), 0);
    });
    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(metrics.queries_rejected.get(), 5);
    assert_eq!(metrics.queries_started.get(), 3);
}

#[tokio::test(start_paused = true)]
async fn right_and_full_join_extend_only_the_required_columns_in_sqlbatch() {
    let catalog = CatalogSnapshot::parse(CATALOG).unwrap();
    let pinned = reload::fixture(QuerySurface::Catalog(catalog.into()));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(4096);
    let pg = Executor(
        [false, true]
            .map(|full| Reply {
                slots: vec![],
                refs: 0,
                rows: vec![if full {
                    vec![Value::Int(5), Value::Null]
                } else {
                    vec![Value::Null, Value::Int(7)]
                }],
            })
            .into(),
    );
    let (result, ()) = tokio::join!(requests(server, pg, 1, pinned, &metrics), async {
        for join in ["RIGHT", "FULL"] {
            let sql = format!(
                "SELECT o.Id AS K,p.Id AS P FROM dbo.Orders o {join} JOIN dbo.Payments p ON p.OrderId=o.Id"
            );
            let mut expected = vec![0x81, 2, 0, 0, 0, 0, 0, 1, 0, 0x26, 4, 1, b'K', 0];
            if join == "RIGHT" {
                expected.extend([0, 0, 0, 0, 0, 0, 0x38, 1, b'P', 0]);
                expected.extend([0xd1, 0, 7, 0, 0, 0]);
            } else {
                expected.extend([0, 0, 0, 0, 1, 0, 0x26, 4, 1, b'P', 0]);
                expected.extend([0xd1, 4, 5, 0, 0, 0, 0]);
            }
            expected.extend([0xfd, 0x10, 0, 0xc1, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
            exchange(&mut client, &catalog_frame(&sql, None), &expected).await;
        }
        client.shutdown().await.unwrap();
    });
    result.unwrap();
    assert_eq!(metrics.queries_started.get(), 2);
}

// Split a request into normal 4096-byte TDS packets. A length budget applies
// to the whole logical body, independently of the transport fragmentation.
fn packets(body: &[u8]) -> Vec<u8> {
    let mut frame = vec![];
    let chunks = body.chunks(4088);
    let count = chunks.len();
    for (i, fragment) in chunks.enumerate() {
        let [hi, lo] = ((fragment.len() + 8) as u16).to_be_bytes();
        frame.extend([3, u8::from(i + 1 == count), hi, lo, 0, 0, (i + 1) as u8, 0]);
        frame.extend(fragment);
    }
    frame
}

#[tokio::test(start_paused = true)]
async fn check_whole_rpc_and_statement_limits_before_entering_executor() {
    let catalog = CatalogSnapshot::parse(CATALOG).unwrap();
    let pinned = reload::fixture(QuerySurface::Catalog(catalog.into()));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(4096);
    let pg = Recording(vec![BindValue::Int(None)]);
    let (result, ()) = tokio::join!(requests(server, pg, 1, pinned, &metrics), async {
        let chain = |n| {
            let mut sql = "SELECT t0.Id FROM dbo.Orders t0".to_string();
            for i in 1..=n {
                sql.push_str(&format!(
                    " JOIN dbo.Orders t{i} ON t{}.PreviousOrderId=t{i}.Id",
                    i - 1
                ));
            }
            sql.push_str(" WHERE t0.Id<=@n");
            sql
        };
        let at_limit = format!("{:8192}", chain(5));
        let valid = rpc(&at_limit, &[None]);
        let mut body = valid[8..].to_vec();
        // Length valid, trailing bytes after the last parameter are not.
        body.resize(128 * 1024, 0);
        for bad in [
            rpc(&chain(6), &[None]),
            rpc(&chain(5).replace("t0.Id<=", "t0.order_id<="), &[None]),
            packets(&rpc(&(at_limit + " "), &[None])[8..]),
            packets(&body),
        ] {
            exchange(&mut client, &bad, &posql_tds::error(50001, true)).await;
        }
        assert_eq!(metrics.queries_started.get(), 0);
        client.write_all(&packets(&valid[8..])).await.unwrap();
        let (kind, data) = posql_tds::receive(&mut client).await.unwrap();
        assert_eq!((kind, data[0]), (4, 0x81));
        body.push(0);
        client.write_all(&packets(&body)).await.unwrap();
        assert_eq!(client.read(&mut [0]).await.unwrap(), 0);
    });
    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(metrics.queries_rejected.get(), 4);
    assert_eq!(metrics.queries_started.get(), 1);
}
