//! RPC-96/META-96. Replay the provider's SQL against the real compiler.
//! The executor checks resolved PG slots before returning a synthetic page.
use super::{relational::exchange, scoped::expected, *};
use posql_core::Value::{Int, Null};
use std::collections::VecDeque;
use tokio::io::AsyncReadExt;

const CATALOG: &str = include_str!("../../../posql-catalog/src/lab-v6.toml");

fn statement(id: &str) -> &'static str {
    include_str!("../../../../docs/g9.6/linq.md")
        .split("```sql\n-- ")
        .skip(1)
        .find_map(|block| {
            let (label, sql) = block.split_once('\n')?;
            (label.split_once(' ')?.0 == id).then(|| sql.split_once("\n```").unwrap().0)
        })
        .unwrap()
}

fn rpc(sql: &str, args: &[(&str, Option<i32>)]) -> Vec<u8> {
    let mut decl = vec![];
    let mut wire = vec![];
    for (name, value) in args.iter().rev() {
        decl.push(format!("{name} int"));
        wire.push(name.len() as u8);
        wire.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
        wire.extend([0, 0x26, 4]); // input, INTN, MaxLen
        if let Some(n) = value {
            wire.push(4);
            wire.extend(n.to_le_bytes());
        } else {
            wire.push(0);
        }
    }
    decl.reverse(); // Declaration and wire order intentionally disagree.
    catalog_frame(sql, Some((&decl.join(", "), &wire)))
}

struct Reply {
    slots: Vec<i32>,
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
        assert!(plan.params.is_empty() && !plan.sql.contains('@'));
        assert!(spec.page.as_ref().unwrap().valid_shape(&spec.params));
        assert_eq!(
            spec.params,
            reply
                .slots
                .iter()
                .map(|&n| BindValue::Int(Some(n)))
                .collect::<Vec<_>>()
        );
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

async fn verify(
    id: &str,
    args: &[(&str, i32)],
    names: &[&str],
    nullable: Option<usize>,
    row: Vec<Value>,
) {
    let catalog = CatalogSnapshot::parse(CATALOG).unwrap();
    let pinned = reload::fixture(QuerySurface::Catalog(catalog.into()));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(4096);
    let sql = statement(id);
    let binds = args.iter().map(|&(n, v)| (n, Some(v))).collect::<Vec<_>>();
    let mut literal = sql.to_owned();
    for &(name, value) in args.iter().rev() {
        literal = literal.replace(name, &value.to_string());
    }
    let mut frames = vec![];
    let mut replies = VecDeque::new();
    for nocount in [false, true] {
        let mode = if nocount { "ON" } else { "OFF" };
        frames.push((
            catalog_frame(&format!("SET NOCOUNT {mode}"), None),
            posql_tds::set_ack(),
        ));
        for is_rpc in [false, true] {
            for empty in [false, true] {
                let mut slots = args.iter().map(|pair| pair.1).collect::<Vec<_>>();
                if id == "R41" {
                    slots.insert(0, 1);
                }
                let frame = if is_rpc {
                    let mut frame = rpc(sql, &binds);
                    if empty {
                        frame[8 + 22 + 4] = 0; // also exercise RPC without RPC_NOMETADATA
                    }
                    frame
                } else {
                    // Identical literal occurrences still receive separate slots.
                    if id.ends_with(".02") {
                        slots.push(*slots.last().unwrap());
                    } else if id == "R42" {
                        slots.insert(2, slots[1]);
                    }
                    catalog_frame(&literal, None)
                };
                let rows = if empty { vec![] } else { vec![row.clone()] };
                frames.push((frame, expected(names, nullable, &rows, is_rpc, nocount)));
                replies.push_back(Reply { slots, rows });
            }
        }
    }
    let (result, ()) = tokio::join!(
        requests(server, Executor(replies), 1, pinned, &metrics),
        async {
            for (frame, response) in frames {
                exchange(&mut client, &frame, &response).await;
            }
            client.shutdown().await.unwrap();
        }
    );
    result.unwrap();
    assert_eq!(metrics.queries_started.get(), 8);
    assert_eq!(metrics.queries_rejected.get(), 0);
    assert_eq!(metrics.rows.get(), 4);
}

#[tokio::test(start_paused = true)]
async fn twelve_provider_shapes_have_exact_metadata_row_done_and_bind_order() {
    let lines = &["OrderId", "LineNo", "Quantity"];
    verify(
        "R35",
        &[("@p", 3), ("@n", 106)],
        lines,
        None,
        vec![Int(103), Int(1), Int(3)],
    )
    .await;
    verify(
        "R42",
        &[("@p", 2), ("@afterId", 101), ("@afterLine", 1)],
        lines,
        None,
        vec![Int(101), Int(2), Int(2)],
    )
    .await;
    for shared in [false, true] {
        let id = |key: &str| {
            if shared {
                format!("{key}.02")
            } else {
                key.to_owned()
            }
        };
        let mut pair = vec![("@p", 2)];
        let mut triple = vec![("@n", 9), ("@p", 9)];
        if !shared {
            pair.push(("@p1", 3));
            triple.push(("@p2", 3));
        }
        verify(
            &id("R36"),
            &triple,
            &["CustomerId", "OrderId"],
            Some(1),
            vec![Int(7), Null],
        )
        .await;
        verify(
            &id("R37"),
            &pair,
            &["OrderId", "PriorId"],
            Some(1),
            vec![Int(105), Null],
        )
        .await;
        verify(
            &id("R38"),
            &pair,
            &["OrderId", "LineNo", "PaymentId"],
            Some(2),
            vec![Int(103), Int(2), Null],
        )
        .await;
        verify(
            &id("R39"),
            &triple,
            &["CustomerId", "Orders"],
            Some(1),
            vec![Int(2), Int(18)],
        )
        .await;
    }
    verify(
        "R40",
        &[("@p", 0), ("@p1", 1)],
        &["PreviousOrderId"],
        Some(0),
        vec![Null],
    )
    .await;
    verify(
        "R41",
        &[("@n", 9), ("@p", 0), ("@p2", 1)],
        &["OrderId"],
        None,
        vec![Int(101)],
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn complete_bad_pages_reject_before_pg_then_good_rpc_then_corrupt_frame_closes() {
    let catalog = CatalogSnapshot::parse(CATALOG).unwrap();
    let pinned = reload::fixture(QuerySurface::Catalog(catalog.into()));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(4096);
    let sql = statement("R37");
    let shared = statement("R37.02");
    let one = ("@p", Some(1));
    let take = ("@p1", Some(1));
    let pg = Executor(
        [Reply {
            slots: vec![i32::MAX, 1],
            rows: vec![],
        }]
        .into(),
    );
    let (result, ()) = tokio::join!(requests(server, pg, 1, pinned, &metrics), async {
        let invalid = [
            rpc(sql, &[one]),
            rpc(sql, &[one, take, ("@extra", Some(0))]),
            rpc(sql, &[one, ("@P", Some(1))]),
            rpc(sql, &[("@p", None), take]),
            rpc(sql, &[one, ("@p1", None)]),
            rpc(sql, &[one, ("@p1", Some(1001))]),
            rpc(shared, &[("@p", Some(0))]),
            rpc(shared, &[("@p", Some(-1))]),
            rpc(shared, &[("@p", None)]),
            catalog_frame(
                shared,
                Some((
                    "@p bigint",
                    &[2, b'@', 0, b'p', 0, 0, 0x26, 8, 8, 1, 0, 0, 0, 0, 0, 0, 0],
                )),
            ),
        ];
        let count = invalid.len();
        for frame in invalid {
            exchange(&mut client, &frame, &posql_tds::error(50001, true)).await;
        }
        assert_eq!(metrics.queries_rejected.get(), count as u64);
        assert_eq!(metrics.queries_started.get(), 0);
        exchange(
            &mut client,
            &rpc(sql, &[("@p", Some(i32::MAX)), take]),
            &expected(&["OrderId", "PriorId"], Some(1), &[], true, false),
        )
        .await;
        client.write_all(&[3, 1, 0, 7, 0, 0, 1, 0]).await.unwrap();
        assert_eq!(client.read(&mut [0]).await.unwrap(), 0);
    });
    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(metrics.queries_started.get(), 1);
}
