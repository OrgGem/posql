//! Typed RPC fixtures drive TDS, compiler and response encoding with a recording PG stub.
mod orm;
mod paging;
mod relational;
mod scoped;
use crate::{Metrics, QuerySurface, reload, requests, stream::Backend};
use posql_catalog::CatalogSnapshot;
use posql_core::{BindValue, QueryPlan, Value};
use tokio::{
    io::{AsyncWriteExt, duplex},
    sync::mpsc,
};

fn wire(size: u16, data: &[u8]) -> Vec<u8> {
    let mut payload = vec![
        22, 0, 0, 0, 18, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0xff, 0xff, 10, 0, 2,
        0, // ProcID, RPC_NOMETADATA
    ];
    for text in [
        "SELECT Id FROM dbo.Customers WHERE Name = @p ORDER BY Id",
        "@p nvarchar(1)",
    ] {
        payload.extend([0, 0, 0xe7, 0x40, 0x1f, 9, 4, 0xd0, 0, 0x34]);
        payload.extend(((text.len() * 2) as u16).to_le_bytes());
        payload.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    }
    payload.extend([2, b'@', 0, b'p', 0, 0, 0xe7, 2, 0, 9, 4, 0xd0, 0, 0x34]);
    payload.extend(size.to_le_bytes());
    payload.extend(data);
    let [hi, lo] = ((payload.len() + 8) as u16).to_be_bytes();
    let mut frame = vec![3, 1, hi, lo, 0, 0, 1, 0];
    frame.extend(payload);
    frame
}

struct Recording(Vec<BindValue>);

impl Backend for Recording {
    async fn execute(
        &mut self,
        plan: &QueryPlan,
        _: mpsc::Sender<Vec<Value>>,
    ) -> Result<usize, &'static str> {
        let spec = plan.catalog.as_ref().unwrap();
        assert_eq!(spec.epoch, 1);
        assert_eq!(spec.params, [self.0.remove(0)]);
        Ok(0)
    }

    async fn send_cancel(&mut self) -> bool {
        panic!("unexpected cancel")
    }
}

#[tokio::test(start_paused = true)]
async fn complete_invalid_rpc_rejects_before_pg_then_typed_null_and_empty_still_execute() {
    let catalog =
        CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v2.toml")).unwrap();
    let pinned = reload::fixture(QuerySurface::Catalog(catalog.into()));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(1024);
    let pg = Recording(vec![
        BindValue::NVarChar {
            units: 1,
            value: None,
        },
        BindValue::NVarChar {
            units: 1,
            value: Some(String::new()),
        },
    ]);
    let (result, ()) = tokio::join!(requests(server, pg, 1, pinned, &metrics), async {
        for frame in [
            wire(2, &[0, 0]),
            wire(1, &[1]),
            wire(2, &[0, 0xd8]),
            wire(2, &[1]),
        ] {
            client.write_all(&frame).await.unwrap();
            assert_eq!(
                posql_tds::receive(&mut client).await.unwrap(),
                (4, posql_tds::error(50001, true))
            );
        }
        assert_eq!(metrics.queries_started.get(), 0);
        for frame in [wire(u16::MAX, &[]), wire(0, &[])] {
            client.write_all(&frame).await.unwrap();
            let (kind, payload) = posql_tds::receive(&mut client).await.unwrap();
            assert_eq!((kind, payload[0]), (4, 0x81));
        }
        client.shutdown().await.unwrap();
    });
    result.unwrap();
    assert_eq!(metrics.queries_rejected.get(), 4);
    assert_eq!(metrics.queries_started.get(), 2);
}

fn v3_request(sql: &str, decimal_scale: Option<u8>) -> Vec<u8> {
    match decimal_scale {
        Some(scale) => catalog_frame(
            sql,
            Some((
                "@p decimal(12, 2)",
                &[2, b'@', 0, b'p', 0, 0, 0x6a, 9, 12, scale, 0],
            )),
        ),
        None => catalog_frame(sql, None),
    }
}

fn catalog_frame(sql: &str, rpc: Option<(&str, &[u8])>) -> Vec<u8> {
    let mut body = vec![
        22, 0, 0, 0, 18, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0,
    ];
    let kind = if let Some((declaration, arguments)) = rpc {
        body.extend([0xff, 0xff, 10, 0, 2, 0]);
        for text in [sql, declaration] {
            let bytes = text
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            if bytes.len() <= 8000 {
                body.extend([0, 0, 0xe7, 0x40, 0x1f, 9, 4, 0xd0, 0, 0x34]);
                body.extend((bytes.len() as u16).to_le_bytes());
                body.extend(bytes);
            } else {
                body.extend([0, 0, 0xe7, 0xff, 0xff, 9, 4, 0xd0, 0, 0x34]);
                body.extend((bytes.len() as u64).to_le_bytes());
                body.extend((bytes.len() as u32).to_le_bytes());
                body.extend(bytes);
                body.extend([0; 4]);
            }
        }
        body.extend(arguments);
        3
    } else {
        body.extend(sql.encode_utf16().flat_map(u16::to_le_bytes));
        1
    };
    let [hi, lo] = ((body.len() + 8) as u16).to_be_bytes();
    let mut frame = vec![kind, 1, hi, lo, 0, 0, 1, 0];
    frame.extend(body);
    frame
}

#[tokio::test(start_paused = true)]
async fn scalar_nocount_is_local_to_sqlbatch_and_rpc_mismatch_never_reaches_pg() {
    use posql_core::Kind;
    let sql = "SELECT Price FROM dbo.Products WHERE Price >= @p ORDER BY Id";
    for (format, contents) in [
        (2, include_str!("../../posql-catalog/src/lab-v2.toml")),
        (3, include_str!("../../posql-catalog/src/lab-v3.toml")),
        (4, include_str!("../../posql-catalog/src/lab-v4.toml")),
        (5, include_str!("../../posql-catalog/src/lab-v5.toml")),
        (6, include_str!("../../posql-catalog/src/lab-v6.toml")),
        (7, include_str!("../../posql-catalog/src/lab-v7.toml")),
        (8, include_str!("../../posql-catalog/src/lab-v8.toml")),
        (9, include_str!("../../posql-catalog/src/lab-v9.toml")),
        (10, include_str!("../../posql-catalog/src/lab-v10.toml")),
    ] {
        let catalog = CatalogSnapshot::parse(contents).unwrap();
        let pinned = reload::fixture(QuerySurface::Catalog(catalog.into()));
        let metrics = Metrics::default();
        let (mut client, server) = duplex(2048);
        let bind = BindValue::new(
            Kind::Decimal {
                precision: 12,
                scale: 2,
            },
            Value::Null,
        )
        .unwrap();
        let pg = Recording(vec![bind; 2]);
        let (result, ()) = tokio::join!(requests(server, pg, 1, pinned, &metrics), async {
            for frame in [
                v3_request(sql, Some(3)),
                v3_request("SET NOCOUNT ON", Some(2)),
                v3_request("SET NOCOUNT ON; SELECT 1", None),
            ] {
                let rpc = frame[0] == 3;
                client.write_all(&frame).await.unwrap();
                assert_eq!(
                    posql_tds::receive(&mut client).await.unwrap(),
                    (4, posql_tds::error(50001, rpc))
                );
            }
            assert_eq!(metrics.queries_started.get(), 0);
            for (mode, flags) in [("ON", 1), ("OFF", 0x11)] {
                client
                    .write_all(&v3_request(&format!("SET NOCOUNT {mode}"), None))
                    .await
                    .unwrap();
                let ack = if format != 2 {
                    posql_tds::set_ack()
                } else {
                    posql_tds::error(50001, false)
                };
                assert_eq!(posql_tds::receive(&mut client).await.unwrap(), (4, ack));
                client.write_all(&v3_request(sql, Some(2))).await.unwrap();
                let (kind, data) = posql_tds::receive(&mut client).await.unwrap();
                if format == 2 {
                    assert_eq!(data, posql_tds::error(50001, true));
                    continue;
                }
                assert_eq!(kind, 4);
                assert_eq!(data[0], 0x81);
                assert_eq!(data[9..13], [0x6a, 9, 12, 2]);
                assert_eq!(data[data.len() - 31..][..3], [0xff, flags, 0]);
                assert_eq!(data[data.len() - 13], 0xfe);
            }
            client.shutdown().await.unwrap();
        });
        result.unwrap();
        assert_eq!(
            metrics.queries_started.get(),
            if format != 2 { 2 } else { 0 }
        );
        assert_eq!(
            metrics.queries_rejected.get(),
            if format != 2 { 3 } else { 7 }
        );
    }
}
