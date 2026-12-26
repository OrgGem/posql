//! COUNT-92 exercises the real request loop. Only the PostgreSQL result is
//! simulated; catalog_lab::postgres_format_two checks the PG cast separately.
use super::{Backend, Metrics, QueryPlan, Value, mpsc};
use crate::{QuerySurface, reload, requests};
use posql_catalog::CatalogSnapshot;
use posql_core::OutputOrigin;
use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

struct Overflow;

impl Backend for Overflow {
    async fn execute(
        &mut self,
        plan: &QueryPlan,
        _rows: mpsc::Sender<Vec<Value>>,
    ) -> Result<usize, &'static str> {
        let spec = plan.catalog.as_ref().unwrap();
        assert_eq!(spec.outputs, [OutputOrigin::CountStar]);
        assert!(plan.sql.contains("count(*)::integer"));
        Err("PostgreSQL read failed")
    }

    async fn send_cancel(&mut self) -> bool {
        panic!("the database error is already terminal")
    }
}

fn count_request(rpc: bool) -> Vec<u8> {
    // ALL_HEADERS, autocommit transaction descriptor.
    let mut payload = vec![
        22, 0, 0, 0, 18, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0,
    ];
    let sql = "SELECT COUNT(*) FROM dbo.Customers";
    if rpc {
        // sp_executesql with only the named @statement argument (Tedious).
        payload.extend([0xff, 0xff, 10, 0, 0, 0, 10]);
        payload.extend("@statement".encode_utf16().flat_map(u16::to_le_bytes));
        payload.extend([0, 0xe7, 0x40, 0x1f, 9, 4, 0xd0, 0, 0x34]);
        payload.extend(((sql.len() * 2) as u16).to_le_bytes());
    }
    payload.extend(sql.encode_utf16().flat_map(u16::to_le_bytes));
    let [hi, lo] = ((payload.len() + 8) as u16).to_be_bytes();
    let mut frame = vec![if rpc { 3 } else { 1 }, 1, hi, lo, 0, 0, 1, 0];
    frame.extend(payload);
    frame
}

#[tokio::test(start_paused = true)]
async fn format_two_count_overflow_closes_with_only_error_and_failed_done() {
    let catalog =
        CatalogSnapshot::parse(include_str!("../../../posql-catalog/src/lab-v2.toml")).unwrap();
    let pinned = reload::fixture(QuerySurface::Catalog(catalog.into()));
    for rpc in [false, true] {
        let metrics = Metrics::default();
        let (mut peer, server) = duplex(1024);
        peer.write_all(&count_request(rpc)).await.unwrap();
        let start = tokio::time::Instant::now();
        requests(server, Overflow, 1, pinned.clone(), &metrics)
            .await
            .unwrap();
        assert_eq!(
            tokio::time::Instant::now(),
            start,
            "waited for idle timeout"
        );
        let (kind, body) = posql_tds::receive(&mut peer).await.unwrap();
        assert_eq!(kind, 4);
        // Decode independently of the response encoder. No metadata, ROW,
        // success token, RETURNSTATUS or second packet may follow the error.
        assert_eq!(body[0], 0xaa);
        assert_eq!(&body[3..7], &50002_u32.to_le_bytes());
        let done = 3 + usize::from(u16::from_le_bytes([body[1], body[2]]));
        let mut terminal = [0; 13];
        terminal[0] = if rpc { 0xfe } else { 0xfd };
        terminal[1] = 0x02;
        assert_eq!(&body[done..], &terminal);
        assert_eq!(peer.read(&mut [0; 1]).await.unwrap(), 0);
        assert_eq!(metrics.queries_started.get(), 1);
        assert_eq!(metrics.queries_failed.get(), 1);
        assert_eq!(metrics.rows.get(), 0);
    }
}
