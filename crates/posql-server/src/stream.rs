//! Run one query with independent control and data paths. Both live in this
//! session's task. Cancelling the data path drops the executor and transaction.
use crate::metrics::Metrics;
use posql_core::{QueryPlan, Value, emit_event};
use posql_postgres::Session;
use posql_tds::{ResponseStats, ResponseWriter};
use std::{
    io,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite},
    sync::mpsc,
    time::timeout,
};

const ROW_WINDOW: usize = 8;
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(10);
const CANCEL_TIMEOUT: Duration = Duration::from_secs(1);
pub const ATTENTION: u8 = 6;

#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Read(usize),
    Close,
    Cancelled,
}

pub struct Context<'a> {
    pub id: u64,
    pub request: u64,
    pub no_count: bool,
    pub metrics: &'a Metrics,
    pub generation: Option<&'a crate::reload::Generation>,
    #[cfg(feature = "catalog-lab")]
    pub observed_rows: Option<crate::orm_lab::Rows>,
}

#[derive(Default)]
struct RowTiming {
    first: Duration,
    total: Duration,
    wait: Duration,
    #[cfg(feature = "catalog-lab")]
    observed_rows: Option<crate::orm_lab::Rows>,
}

enum Delivery {
    Complete(usize),
    Failed(&'static str),
}

pub(super) trait Backend {
    async fn execute(
        &mut self,
        plan: &QueryPlan,
        rows: mpsc::Sender<Vec<Value>>,
    ) -> Result<usize, &'static str>;
    async fn send_cancel(&mut self) -> bool;
}

impl Backend for Session {
    async fn execute(
        &mut self,
        plan: &QueryPlan,
        rows: mpsc::Sender<Vec<Value>>,
    ) -> Result<usize, &'static str> {
        Session::execute(self, plan, rows).await
    }

    async fn send_cancel(&mut self) -> bool {
        self.cancel().await.is_ok()
    }
}

// An intact writer is parked in the slot only between *complete* token writes.
// Dropping the future during write_all/flush leaves it empty: no code can
// append an ACK to a partially written TDS packet or retry a TLS record.
async fn pump<'a>(
    slot: &mut Option<ResponseWriter<'a, impl AsyncWrite + Unpin>>,
    pg: &mut impl Backend,
    plan: &'a QueryPlan,
    metrics: &Metrics,
    timing: &mut Option<RowTiming>,
) -> io::Result<Delivery> {
    let start = Instant::now();
    let mut waiting = start;
    let (send, mut rows) = mpsc::channel(ROW_WINDOW);
    let mut batch = Vec::with_capacity(ROW_WINDOW);
    let execute = pg.execute(plan, send);
    tokio::pin!(execute);
    let mut completed = None;
    let mut started = false;
    loop {
        // Drain even if execute enqueued rows and returned on the same poll.
        if let Some(result) = completed
            && rows.is_empty()
        {
            let mut writer = slot.take().expect("writer parked between rows");
            return match result {
                Ok(n) => {
                    if !started {
                        writer.start_borrowed(&plan.columns).await?;
                    }
                    writer.finish(n).await?;
                    if let Some(t) = timing {
                        t.total = start.elapsed();
                    }
                    Ok(Delivery::Complete(n))
                }
                Err(reason) => {
                    writer.fail(50002).await?;
                    Ok(Delivery::Failed(reason))
                }
            };
        }
        tokio::select! {
            biased;
            // recv_many returns as soon as at least one row is available.
            // The producer is polled only by this same select, so the channel
            // cannot refill until we finish writing this window of rows.
            1.. = rows.recv_many(&mut batch, ROW_WINDOW) => {
                // Includes polling the PostgreSQL executor in this task.
                if let Some(t) = timing {
                    t.wait += waiting.elapsed();
                }
                let mut writer = slot.take().expect("writer parked between rows");
                let mut available = batch.as_slice();
                if !started {
                    writer.start_borrowed(&plan.columns).await?;
                    writer.row(&plan.columns, &available[0]).await?;
                    available = &available[1..];
                    let elapsed = start.elapsed();
                    metrics.first_row(elapsed);
                    if let Some(t) = timing {
                        t.first = elapsed;
                    }
                    started = true;
                }
                if !available.is_empty() {
                    writer.write_batch(&plan.columns, available).await?;
                }
                #[cfg(feature = "catalog-lab")]
                if let Some(rows) = timing.as_mut().and_then(|t| t.observed_rows.as_mut()) {
                    rows.observe(&batch);
                }
                batch.clear();
                *slot = Some(writer);
                if timing.is_some() {
                    waiting = Instant::now();
                }
            }
            result = &mut execute, if completed.is_none() => completed = Some(result),
        }
    }
}

// ATTENTION is a single empty end-of-message packet. Read its fixed-size
// header only after fill_buf has won the race and the query future is gone.
async fn attention(input: &mut (impl AsyncBufRead + Unpin)) -> io::Result<()> {
    let mut header = [0; 8];
    timeout(CANCEL_TIMEOUT, input.read_exact(&mut header)).await??;
    if !matches!(header, [ATTENTION, 1, 0, 8, ..]) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected ATTENTION",
        ));
    }
    Ok(())
}

pub async fn run(
    input: &mut (impl AsyncBufRead + Unpin),
    output: &mut (impl AsyncWrite + Unpin),
    pg: &mut impl Backend,
    plan: &QueryPlan,
    rpc: bool,
    Context {
        id,
        request,
        no_count,
        generation,
        #[cfg(feature = "catalog-lab")]
        observed_rows,
        metrics,
    }: Context<'_>,
) -> io::Result<Next> {
    let mut timing = (*crate::PROFILE).then(RowTiming::default);
    #[cfg(feature = "catalog-lab")]
    if let Some(t) = &mut timing {
        t.observed_rows = observed_rows;
    }
    let mut stats = ResponseStats::default();
    let mut response = ResponseWriter::new(output, rpc).with_no_count(no_count);
    if timing.is_some() {
        response.profile(&mut stats);
    }
    let mut writer = Some(response);
    let mut retired = false;
    let interrupt = tokio::select! {
        biased;
        _ = async {
            if let Some(generation) = generation {
                generation.expired().await;
            } else {
                std::future::pending::<()>().await;
            }
        } => {
            retired = true;
            Err(io::ErrorKind::Interrupted.into())
        },
        // This branch stays live even when pump is stalled writing to TLS.
        incoming = input.fill_buf() => match incoming {
            Ok([]) => Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(_) => attention(input).await,
            Err(err) => Err(err),
        },
        delivery = timeout(RESPONSE_TIMEOUT, pump(&mut writer, pg, plan, metrics, &mut timing)) => match delivery {
            Ok(Ok(Delivery::Complete(count))) => {
                if let Some(t) = timing {
                    #[cfg(feature = "catalog-lab")]
                    if let Some(rows) = t.observed_rows {
                        rows.finish(count);
                    }
                    emit_event(format_args!(
                        "session={id} request={request} profile=tds rows={count} packets={} bytes={} first_us={} total_us={} encode_us={} write_us={} row_wait_us={}",
                        stats.packets, stats.bytes, t.first.as_micros(), t.total.as_micros(),
                        stats.encode.as_micros(), stats.write.as_micros(), t.wait.as_micros(),
                    ));
                }
                return Ok(Next::Read(count));
            }
            Ok(Ok(Delivery::Failed(reason))) => {
                emit_event(format_args!("session={id} request={request} pg=error reason={reason}"));
                return Ok(Next::Close);
            }
            Ok(Err(err)) => Err(err),
            Err(_) => Err(io::ErrorKind::TimedOut.into()),
        },
    };

    let cause = match &interrupt {
        Ok(()) => "attention",
        Err(_) if retired => "retired",
        Err(err) if err.kind() == io::ErrorKind::TimedOut => "timeout",
        Err(err) if err.kind() == io::ErrorKind::InvalidData => "protocol",
        Err(_) => "disconnect",
    };
    let sent = matches!(timeout(CANCEL_TIMEOUT, pg.send_cancel()).await, Ok(true));
    metrics.cancellation(sent);
    emit_event(format_args!(
        "session={id} request={request} pg_cancel_sent={sent} cause={cause} write_pending={}",
        writer.is_none()
    ));
    if retired {
        // No ATTENTION was received and a token may be partially written.
        return Ok(Next::Cancelled);
    }
    interrupt?;
    if let Some(writer) = writer {
        timeout(CANCEL_TIMEOUT, writer.attention()).await??;
        // Separate from sending the PG cancel. No event when the writer was
        // interrupted mid-packet, or even if only its final flush failed.
        #[cfg(feature = "catalog-lab")]
        if *crate::PROFILE {
            emit_event(format_args!(
                "session={id} request={request} profile=done_attn flushed=true rpc={rpc} nocount={no_count}"
            ));
        }
        return Ok(Next::Cancelled);
    }
    Ok(Next::Close)
}

#[cfg(test)]
mod tests {
    use super::*;
    use posql_core::{Command, Source, SqlProfile};
    use std::future::pending;
    use tokio::io::{AsyncWriteExt, BufReader, duplex};

    const CANCEL: [u8; 8] = [ATTENTION, 1, 0, 8, 0, 0, 1, 0];

    #[tokio::test]
    async fn profiling_preserves_empty_stream_filled_window_and_late_error() {
        struct Ids(usize);
        impl Backend for Ids {
            async fn execute(
                &mut self,
                _: &QueryPlan,
                rows: mpsc::Sender<Vec<Value>>,
            ) -> Result<usize, &'static str> {
                for i in 1..=self.0 {
                    if i > 1000 {
                        return Err("row limit");
                    }
                    rows.send(vec![Value::Int(i as i32)]).await.unwrap();
                }
                // A closed channel is not proof of successful completion.
                drop(rows);
                tokio::task::yield_now().await;
                Ok(self.0)
            }

            async fn send_cancel(&mut self) -> bool {
                unreachable!()
            }
        }

        let plan =
            posql_compiler::compile("SELECT Id FROM dbo.Customers ORDER BY Id", &[]).unwrap();
        for n in [0, 1, 7, 8, 9, 16, 17, 1000, 1001] {
            let mut reference = vec![];
            for enabled in [false, true] {
                let mut wire = vec![];
                let mut stats = ResponseStats::default();
                let mut timing = enabled.then(RowTiming::default);
                let mut writer = ResponseWriter::new(&mut wire, false);
                if enabled {
                    writer.profile(&mut stats);
                }
                let metrics = Metrics::default();
                let delivered = pump(&mut Some(writer), &mut Ids(n), &plan, &metrics, &mut timing)
                    .await
                    .unwrap();
                let first = usize::from(n > 0);
                assert!(
                    metrics
                        .render(Default::default())
                        .contains(&format!("posql_time_to_first_row_seconds_count {first}"))
                );
                if n > 1000 {
                    assert!(matches!(delivered, Delivery::Failed("row limit")));
                    assert!(wire.ends_with(&posql_tds::error(50002, false)));
                } else {
                    assert!(matches!(delivered, Delivery::Complete(rows) if rows == n));
                    assert!(wire.ends_with(&(n as u64).to_le_bytes()));
                }
                if let Some(t) = timing {
                    assert_eq!(
                        stats.packets,
                        match n {
                            0 => 1,
                            1..=17 => 2,
                            _ => 3,
                        }
                    );
                    assert_eq!(stats.bytes, wire.len());
                    assert_eq!(wire, reference);
                    if n == 0 {
                        assert_eq!(t.first, Duration::ZERO);
                    }
                    if n <= 1000 {
                        assert!(t.total >= t.first);
                        assert!(t.total >= t.wait + stats.write + stats.encode);
                    }
                } else {
                    reference = wire;
                }
            }
        }
    }

    #[tokio::test]
    async fn pending_first_packet_stops_producer_at_one_window() {
        use std::cell::Cell;
        struct Many<'a>(&'a Cell<usize>);

        impl Backend for Many<'_> {
            async fn execute(
                &mut self,
                _: &QueryPlan,
                rows: mpsc::Sender<Vec<Value>>,
            ) -> Result<usize, &'static str> {
                for i in 1..=2 * ROW_WINDOW {
                    rows.send(vec![Value::Int(i as i32)]).await.unwrap();
                    self.0.set(i);
                }
                Ok(2 * ROW_WINDOW)
            }

            async fn send_cancel(&mut self) -> bool {
                unreachable!()
            }
        }

        let plan = posql_compiler::compile("SELECT Id FROM dbo.Customers", &[]).unwrap();
        let produced = Cell::new(0);
        let mut pg = Many(&produced);
        let metrics = Metrics::default();
        let (mut peer, socket) = duplex(8);
        let mut writer = Some(ResponseWriter::new(socket, false));
        let mut timing = None;
        timeout(Duration::from_secs(2), async {
            let (result, ()) = tokio::join!(
                pump(&mut writer, &mut pg, &plan, &metrics, &mut timing),
                async {
                    assert_eq!(peer.read_u8().await.unwrap(), 4);
                    assert_eq!(produced.get(), ROW_WINDOW);
                    drop(peer);
                }
            );
            assert!(result.is_err());
        })
        .await
        .unwrap();
        assert!(writer.is_none());
        assert_eq!(produced.get(), ROW_WINDOW);
    }

    #[derive(Default)]
    struct PendingQuery {
        rows: Option<mpsc::Sender<Vec<Value>>>,
        cancellations: usize,
        stall_cancel: bool,
    }

    impl Backend for PendingQuery {
        async fn execute(
            &mut self,
            _plan: &QueryPlan,
            rows: mpsc::Sender<Vec<Value>>,
        ) -> Result<usize, &'static str> {
            rows.send(vec![Value::Int(1)]).await.unwrap();
            self.rows = Some(rows);
            pending().await
        }

        async fn send_cancel(&mut self) -> bool {
            // Dropping the execution future must release the receiver first.
            assert!(self.rows.as_ref().unwrap().is_closed());
            self.cancellations += 1;
            if self.stall_cancel {
                pending::<()>().await;
            }
            true
        }
    }

    #[tokio::test(start_paused = true)]
    async fn retiring_partial_packet_cancels_on_deadline_without_appending_done() {
        let (mut client, server) = duplex(8);
        let (read, mut write) = tokio::io::split(server);
        let mut input = BufReader::new(read);
        let mut pg = PendingQuery::default();
        let plan = posql_compiler::compile("SELECT 1 AS [Value]", &[]).unwrap();
        let metrics = Metrics::default();
        let pinned = crate::reload::fixture(crate::QuerySurface::Legacy(
            posql_core::SqlProfile::CustomersV1,
        ));
        let context = Context {
            #[cfg(feature = "catalog-lab")]
            observed_rows: None,
            generation: Some(&pinned),
            id: 1,
            request: 1,
            no_count: false,
            metrics: &metrics,
        };
        let (result, deadline) = tokio::join!(
            run(&mut input, &mut write, &mut pg, &plan, false, context),
            async {
                // First packet is in flight. Leave less than a header's space
                // for the writer and withhold both reads and ATTENTION.
                assert_eq!(client.read_u8().await.unwrap(), 4);
                let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
                pinned.retire(deadline);
                deadline
            }
        );
        assert_eq!(result.unwrap(), Next::Cancelled);
        assert_eq!(pg.cancellations, 1);
        assert_eq!(tokio::time::Instant::now(), deadline);
        drop((input, write));
        let mut tail = vec![];
        client.read_to_end(&mut tail).await.unwrap();
        assert!(tail.len() <= 8);
        assert!(
            metrics
                .render(Default::default())
                .contains("posql_cancellations_total 1\n")
        );
    }

    async fn interrupt(
        capacity: usize,
        control: &[u8],
        stall_cancel: bool,
    ) -> (io::Result<Next>, Vec<u8>) {
        let (mut client, server) = duplex(capacity);
        let (read, mut write) = tokio::io::split(server);
        let mut input = BufReader::new(read);
        let mut pg = PendingQuery {
            stall_cancel,
            ..Default::default()
        };
        let plan = posql_compiler::compile("SELECT 1 AS [Value]", &[]).unwrap();
        let metrics = Metrics::default();
        let context = Context {
            #[cfg(feature = "catalog-lab")]
            observed_rows: None,
            generation: None,
            id: 1,
            request: 2,
            no_count: false,
            metrics: &metrics,
        };
        let (result, first) = timeout(Duration::from_secs(2), async {
            tokio::join!(
                run(&mut input, &mut write, &mut pg, &plan, false, context),
                async {
                    // Do not interrupt until a real write occurred. An 8-byte
                    // duplex capacity stalls the writer inside the first packet.
                    let first = client.read_u8().await.unwrap();
                    if control.is_empty() {
                        client.shutdown().await.unwrap();
                    } else {
                        client.write_all(control).await.unwrap();
                    }
                    first
                }
            )
        })
        .await
        .expect("control read blocked behind output");
        assert_eq!(pg.cancellations, 1);
        if stall_cancel {
            assert!(
                metrics
                    .render(Default::default())
                    .contains("posql_cancel_send_failures_total 1")
            );
        }
        drop((input, write));
        let mut wire = vec![first];
        client.read_to_end(&mut wire).await.unwrap();
        (result, wire)
    }

    #[tokio::test]
    async fn stalled_write_attention_closes_without_appending_to_partial_packet() {
        let (result, wire) = interrupt(8, &CANCEL, false).await;
        assert_eq!(result.unwrap(), Next::Close);
        assert_eq!(&wire[..2], &[4, 0]);
        assert!(wire.len() < u16::from_be_bytes([wire[2], wire[3]]) as usize);
    }

    #[tokio::test]
    async fn stalled_write_disconnect_cancels_and_releases_query() {
        let (result, wire) = interrupt(8, &[], false).await;
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        assert!(wire.len() <= 9);
    }

    #[tokio::test]
    async fn intact_stream_acknowledges_attention_before_close() {
        let (result, wire) = interrupt(512, &CANCEL, false).await;
        assert_eq!(result.unwrap(), Next::Cancelled);
        let first = u16::from_be_bytes([wire[2], wire[3]]) as usize;
        assert_eq!(&wire[first..first + 2], &[4, 1]);
        assert_eq!(&wire[first + 8..first + 11], &[0xfd, 0x20, 0]);
        assert_eq!(wire.len(), first + 8 + 13);
    }

    #[tokio::test]
    async fn cancel_timeout_is_counted_and_session_is_not_reused() {
        // DONE_ATTN acknowledges receipt, not completion at PostgreSQL.
        let (result, _) = interrupt(512, &CANCEL, true).await;
        assert_eq!(result.unwrap(), Next::Cancelled);
    }

    #[tokio::test]
    async fn malformed_control_never_receives_ack() {
        let (result, wire) = interrupt(512, &[ATTENTION, 1, 0, 9, 0, 0, 1, 0], false).await;
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(wire.len(), u16::from_be_bytes([wire[2], wire[3]]) as usize);
    }

    // Signal only after TLS itself returned Pending on a data write.
    // No artificial sleep and no assumption about kernel socket buffers.
    struct ObservedWriter<W> {
        inner: W,
        pending: Option<tokio::sync::oneshot::Sender<()>>,
    }

    impl<W: AsyncWrite + Unpin> AsyncWrite for ObservedWriter<W> {
        fn poll_write(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buf: &[u8],
        ) -> std::task::Poll<io::Result<usize>> {
            let result = std::pin::Pin::new(&mut self.inner).poll_write(cx, buf);
            if result.is_pending()
                && let Some(tx) = self.pending.take()
            {
                tx.send(()).unwrap();
            }
            result
        }

        fn poll_flush(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<io::Result<()>> {
            std::pin::Pin::new(&mut self.inner).poll_flush(cx)
        }

        fn poll_shutdown(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<io::Result<()>> {
            std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
        }
    }

    fn test_tls() -> (posql_tds::TlsAcceptor, tokio_native_tls::TlsConnector) {
        use openssl::{pkcs12::Pkcs12, pkey::PKey, x509::X509};
        use tokio_native_tls::native_tls::{Certificate, TlsConnector};
        // Ephemeral key and trust anchor stay in memory, scoped to this test.
        let generated = std::process::Command::new("openssl")
            .args([
                "req",
                "-x509",
                "-newkey",
                "ec",
                "-pkeyopt",
                "ec_paramgen_curve:prime256v1",
                "-nodes",
                "-subj",
                "/CN=localhost",
                "-addext",
                "subjectAltName=DNS:localhost",
                "-days",
                "1",
                "-keyout",
                "-",
                "-out",
                "-",
            ])
            .output()
            .expect("OpenSSL is required for the TLS flow-control test");
        assert!(generated.status.success());
        let marker = b"-----BEGIN CERTIFICATE-----";
        let begin = generated
            .stdout
            .windows(marker.len())
            .position(|s| s == marker)
            .unwrap();
        let (key, pem) = generated.stdout.split_at(begin);
        let identity = Pkcs12::builder()
            .pkey(&PKey::private_key_from_pem(key).unwrap())
            .cert(&X509::from_pem(pem).unwrap())
            .build2("")
            .unwrap()
            .to_der()
            .unwrap();
        let server = posql_tds::TlsAcceptor::from_pkcs12(&identity, "").unwrap();
        let client = TlsConnector::builder()
            .disable_built_in_roots(true)
            .add_root_certificate(Certificate::from_pem(pem).unwrap())
            .build()
            .unwrap();
        (server, client.into())
    }

    async fn stalled_tls(
        pg: &mut impl Backend,
        plan: &QueryPlan,
        metrics: &Metrics,
        rpc: bool,
        no_count: bool,
        disconnect: bool,
        before_interrupt: impl Future<Output = ()>,
    ) {
        let (server_tls, client_tls) = test_tls();
        let join = plan.source == Source::CustomersOrders;
        let (client, server) = duplex(if join { 512 } else { 256 });
        let (mut client, server) = timeout(Duration::from_secs(5), async {
            let (client, server) = tokio::join!(
                client_tls.connect("localhost", client),
                server_tls.accept(server),
            );
            let (stream, suite) = server.unwrap();
            assert!(matches!(
                suite,
                posql_tds::CipherSuite::EcdsaAes128Gcm | posql_tds::CipherSuite::EcdsaAes256Gcm
            ));
            (client.unwrap(), stream)
        })
        .await
        .expect("TLS handshake stalled");

        let (read, write) = tokio::io::split(server);
        let mut input = BufReader::new(read);
        let (signal, blocked) = tokio::sync::oneshot::channel();
        let mut output = ObservedWriter {
            inner: write,
            pending: Some(signal),
        };
        let context = Context {
            #[cfg(feature = "catalog-lab")]
            observed_rows: None,
            generation: None,
            id: 3,
            request: 4,
            no_count,
            metrics,
        };
        let (result, _peer) = timeout(Duration::from_secs(4), async {
            tokio::join!(
                run(&mut input, &mut output, pg, plan, rpc, context),
                async {
                    if join {
                        // Read one complete TDS packet, then stop reading. The first
                        // order is (1, 1, NULL, 0, true) in the cancellation fixture.
                        let mut header = [0; 8];
                        client.read_exact(&mut header).await.unwrap();
                        assert_eq!(&header[..2], &[4, 0]);
                        let size = u16::from_be_bytes([header[2], header[3]]) as usize;
                        assert!((9..=4096).contains(&size));
                        let mut first = vec![0; size - 8];
                        client.read_exact(&mut first).await.unwrap();
                        assert!(first.starts_with(&[0x81, 5, 0]));
                        assert!(first.ends_with(&[
                            0xd1, 1, 0, 0, 0, 1, 0, 0, 0, 255, 255, 0, 0, 0, 0, 1, 1
                        ]));
                    }
                    blocked.await.expect("TLS write did not stall");
                    before_interrupt.await;
                    if disconnect {
                        drop(client);
                        None
                    } else {
                        client.write_all(&CANCEL).await.unwrap();
                        client.flush().await.unwrap();
                        Some(client) // Keep open without reading pending records.
                    }
                }
            )
        })
        .await
        .expect("TLS writer blocked the control path");
        if disconnect {
            assert!(result.is_err());
        } else {
            assert_eq!(result.unwrap(), Next::Close);
        }
    }

    #[tokio::test]
    async fn tls_stalled_write_accepts_attention_and_detects_disconnect() {
        let mut plan = posql_compiler::compile("SELECT 1 AS [Value]", &[]).unwrap();
        // First-row packet including a legal TDS label exceeds the 256-byte pipe.
        plan.columns[0].name = "x".repeat(128);
        let metrics = Metrics::default();
        for disconnect in [false, true] {
            let mut pg = PendingQuery::default();
            stalled_tls(&mut pg, &plan, &metrics, false, false, disconnect, async {}).await;
            assert_eq!(pg.cancellations, 1);
        }
    }

    #[tokio::test]
    #[ignore = "tests/g4.py supplies a disposable TLS database and synchronizes the lock"]
    async fn postgres_stalled_tls() {
        let plan = posql_compiler::compile("SELECT Id, Name FROM dbo.Customers", &[]).unwrap();
        check_postgres_stall("CAN-04", plan, false).await;
    }

    #[tokio::test]
    #[ignore = "tests/g4.py supplies an ordered scan, TLS database and synchronized lock"]
    async fn postgres_stalled_page() {
        let plan = posql_compiler::compile(
            "SELECT TOP (@take) Id, Name FROM dbo.Customers WHERE Id > @last ORDER BY Id",
            &[("@last".into(), Some(3)), ("@take".into(), Some(900))],
        )
        .unwrap();
        check_postgres_stall("CAN-06", plan, true).await;
    }

    #[tokio::test]
    #[ignore = "tests/g7_stall.py supplies Orders with a synchronized lock and a TLS database"]
    async fn postgres_stalled_join() {
        let sql = "SELECT TOP (@take) o.Id AS OrderId, c.Id AS CustomerId, c.Name AS Name,
                   ISNULL(c.SortKey, 0) AS RankKey, o.Paid AS Paid
                   FROM dbo.Customers AS c INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId
                   ORDER BY o.Id ASC";
        let Command::Query(plan) = posql_compiler::classify(
            SqlProfile::SalesV2,
            true,
            sql,
            &[("@take".into(), Some(900))],
        )
        .unwrap() else {
            panic!("expected a JOIN plan")
        };
        assert_eq!(plan.source, Source::CustomersOrders);
        check_postgres_stall("CAN-07", plan, true).await;
    }

    async fn check_postgres_stall(case: &str, plan: QueryPlan, rpc: bool) {
        use std::env;

        async fn synchronize(case: &str, step: &str, expected: &str) {
            // Let the runtime continue driving PostgreSQL, including the
            // aborted connection task after the Session has been dropped.
            println!("{case} {step}");
            let line = tokio::task::spawn_blocking(|| {
                let mut signal = String::new();
                std::io::stdin().read_line(&mut signal).unwrap();
                signal
            })
            .await
            .unwrap();
            assert_eq!(line.trim(), expected);
        }

        // Never connect to a configured remote address from the lab harness.
        let mut config = tokio_postgres::Config::new();
        config
            .host("127.0.0.1")
            .port(env::var("PGPORT").unwrap().parse().unwrap())
            .dbname("postgres")
            .user("posql_reader")
            .password(env::var("PGPASSWORD").unwrap())
            .application_name("posql-stall");
        let ca = std::fs::read(env::var("POSQL_PG_CA").unwrap()).unwrap();
        let join = plan.source == Source::CustomersOrders;
        if join {
            // Only the stall client should prefer the ordered Orders index
            // followed by indexed customer lookups. Verify delivery above.
            config.options("-c enable_hashjoin=off -c enable_mergejoin=off -c enable_sort=off");
        }
        let profile = if join {
            SqlProfile::SalesV2
        } else {
            SqlProfile::CustomersV1
        };
        let backend = posql_postgres::Backend::new(config, Some(&ca))
            .unwrap()
            .with_sql_profile(profile);
        let cases = [(false, false), (false, true), (true, false), (true, true)];
        for &(no_count, disconnect) in &cases[..if join { 4 } else { 2 }] {
            let mut pg = Session::connect(&backend).await.unwrap();
            let metrics = Metrics::default();
            stalled_tls(&mut pg, &plan, &metrics, rpc, no_count, disconnect, async {
                // The observer checks PostgreSQL is actually blocked while
                // TLS is backpressured, then verifies a second reader.
                synchronize(case, "BLOCKED", "INTERRUPT").await;
            })
            .await;
            drop(pg);
            let report = metrics.render(Default::default());
            assert!(report.contains("posql_cancellations_total 1\n"));
            assert!(report.contains("posql_cancel_send_failures_total 0\n"));
            assert!(report.contains("posql_time_to_first_row_seconds_count 1\n"));
            synchronize(case, "CLOSED", "NEXT").await;
        }
    }
}

#[cfg(test)]
mod count_overflow;
