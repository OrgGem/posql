//! RPC-92 drives the TDS reader, compiler and writer with a recording PG stub.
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
