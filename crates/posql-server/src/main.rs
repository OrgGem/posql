//! One authenticated TDS connection owns one PostgreSQL session.
mod admission;
mod config;
mod health;
mod logging;
mod login;
mod metrics;
#[cfg(feature = "catalog-lab")]
mod orm_lab;
#[cfg(feature = "catalog-lab")]
mod paging_lab;
mod reload;
mod stream;
#[cfg(test)]
mod typed_rpc;
use admission::{Admission, Permit};
use config::{QuerySurface, Settings};
use metrics::Metrics;
#[cfg(test)]
use posql_core::SqlProfile;
use posql_core::{Column, Command, Kind, SessionCommand, Value, emit_event};
use posql_postgres::Session;
use posql_tds as tds;
use std::{
    io,
    net::Ipv4Addr,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncWrite},
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    task::JoinSet,
    time::timeout,
};

static PROFILE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("POSQL_PROFILE").as_deref() == Ok("1"));

struct Gateway {
    settings: Settings,
    admission: Arc<Admission>,
    probe: Semaphore,
    metrics: Metrics,
}

impl Gateway {
    async fn serve(&self, socket: TcpStream, id: u64, mut permit: Permit) -> io::Result<()> {
        socket.set_nodelay(true)?;
        // Measure successful setup separately from all query distributions.
        let setup = (*PROFILE).then(Instant::now);
        let mut tls = Duration::ZERO;
        let established = login::establish(
            &mut permit,
            &self.metrics,
            &self.settings.auth,
            tds::Prelogin::read(socket),
            async |options| {
                let handshake = (*PROFILE).then(Instant::now);
                let (stream, suite) = options.accept(&self.settings.tls).await?;
                if let Some(start) = handshake {
                    tls = start.elapsed();
                }
                self.metrics.tls_accepted(suite);
                Ok(stream)
            },
            async || {
                // Pin after authentication and admission, before any PG I/O.
                let pinned = self.settings.active.pin();
                let pg = Session::connect(&pinned.backend).await?;
                Ok((pg, pinned))
            },
        )
        .await;
        let Some((stream, pg, pinned)) = login_outcome(established)? else {
            return Ok(());
        };
        if let Some(start) = setup {
            emit_event(format_args!(
                "session={id} setup_us={} tds_tls_us={}",
                start.elapsed().as_micros(),
                tls.as_micros(),
            ));
        }
        requests(stream, pg, id, pinned, &self.metrics).await
    }
}

// These outcomes already have admission / login accounting. A failed write
// of the rejection or LOGINACK still propagates to the session task.
fn login_outcome<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    use io::ErrorKind::{Interrupted, PermissionDenied, TimedOut, UnexpectedEof};
    match result {
        Ok(session) => Ok(Some(session)),
        Err(err) => match err.kind() {
            PermissionDenied | Interrupted | TimedOut | UnexpectedEof => Ok(None),
            _ => Err(err),
        },
    }
}

async fn next_request(
    input: &mut (impl AsyncBufRead + Unpin),
) -> io::Result<Option<(u8, Vec<u8>)>> {
    // Only EOF between requests is a clean close. Peek through the existing
    // buffer so the same timeout covers both idle time and the entire frame.
    timeout(Duration::from_secs(60), async {
        if input.fill_buf().await?.is_empty() {
            return Ok(None);
        }
        tds::receive(input).await.map(Some)
    })
    .await?
}

/// Only authenticated sessions reach this loop. NOCOUNT belongs to this
/// connection, never to the gateway or to a cached PostgreSQL statement.
async fn requests(
    stream: impl AsyncRead + AsyncWrite + Unpin,
    mut pg: impl stream::Backend,
    id: u64,
    pinned: Arc<reload::Generation>,
    metrics: &Metrics,
) -> io::Result<()> {
    let surface = &pinned.surface;
    let mut no_count = false;

    let (reader, mut output) = tokio::io::split(stream);
    let mut input = tokio::io::BufReader::new(reader);
    for request in 1_u64.. {
        let frame = tokio::select! {
            biased;
            _ = pinned.retired() => break,
            frame = next_request(&mut input) => frame?,
        };
        let Some((kind, packet)) = frame else {
            break;
        };
        // A frame and a reload can arrive in the same poll. This final check
        // orders the start of *every* command against publication.
        if !pinned.admits() {
            break;
        }
        if kind == stream::ATTENTION && packet.is_empty() {
            // Late arrival after the previous DONE. No active PG command.
            pinned
                .local_reply(tds::ResponseWriter::new(&mut output, false).attention())
                .await?;
            break;
        }
        if !matches!(kind, 1 | 3) {
            metrics.queries_rejected.inc();
            pinned
                .local_reply(tds::send(&mut output, &tds::error(50001, false)))
                .await?;
            break;
        }
        let started = Instant::now();
        let mut decoded = None;
        let mut compiled = || {
            decoded = (*PROFILE).then(Instant::now);
        };
        let init = |rpc: bool, sql: &str| request == 1 && !rpc && tds::is_catalog_init(sql);
        #[cfg(feature = "catalog-lab")]
        let mut observed_rows = None;
        let command = match surface {
            QuerySurface::Legacy(profile) => tds::decode(kind, &packet).and_then(|q| {
                compiled();
                posql_compiler::classify(*profile, q.rpc, &q.sql, &q.params)
            }),
            QuerySurface::Catalog(catalog) if surface.uses_typed_binds() => {
                // Formats 4 through 10 extend SQL, keeping the format 3 TDS scalar contract.
                let scalar = matches!(catalog.format(), 3..=10);
                let decode = if scalar {
                    tds::decode_catalog_v3
                } else {
                    tds::decode_catalog_typed
                };
                decode(kind, &packet).and_then(|q| {
                    compiled();
                    if init(q.rpc, &q.sql) {
                        return Ok(Command::Session(SessionCommand::SetNoCount(false)));
                    }
                    if scalar
                        && !q.rpc
                        && let Some(command) = posql_compiler::catalog_nocount(&q.sql)
                    {
                        return Ok(Command::Session(command));
                    }
                    #[cfg(feature = "catalog-lab")]
                    let observation = orm_lab::before_compile(id, request, no_count, &q);
                    let result = posql_compiler::compile_catalog_typed(catalog, &q.sql, &q.params);
                    #[cfg(feature = "catalog-lab")]
                    if let Some(check) = observation {
                        observed_rows = check.after_compile(result.as_ref().ok());
                    }
                    let plan = result?;
                    #[cfg(feature = "catalog-lab")]
                    if *PROFILE && q.rpc {
                        paging_lab::observe(id, request, no_count, &q.params, &plan);
                    }
                    Ok(Command::Query(plan))
                })
            }
            QuerySurface::Catalog(catalog) if catalog.format() == 1 => {
                tds::decode_catalog(kind, &packet).and_then(|q| {
                    compiled();
                    if init(q.rpc, &q.sql) {
                        return Ok(Command::Session(SessionCommand::SetNoCount(false)));
                    }
                    posql_compiler::compile_catalog(catalog, &q.sql, &q.params).map(Command::Query)
                })
            }
            QuerySurface::Catalog(_) => Err("unsupported catalog format"),
        };
        if let Some(t) = decoded {
            emit_event(format_args!(
                "session={id} request={request} profile=compile decode_us={} compile_us={}",
                t.duration_since(started).as_micros(),
                t.elapsed().as_micros(),
            ));
        }
        match command {
            Err(reason) => {
                metrics.queries_rejected.inc();
                emit_event(format_args!(
                    "session={id} request={request} rejected={reason}"
                ));
                if !pinned
                    .local_reply(tds::send(&mut output, &tds::error(50001, kind == 3)))
                    .await?
                {
                    break;
                }
            }
            Ok(Command::Session(command)) => {
                if !pinned
                    .local_reply(session_command(&mut output, &mut no_count, command))
                    .await?
                {
                    break;
                }
                metrics.session_commands.inc();
            }
            Ok(Command::Query(plan)) => {
                #[cfg(feature = "catalog-lab")]
                if *PROFILE
                    && let Some(spec) = &plan.catalog
                    && spec.scoped.is_some()
                {
                    emit_event(format_args!(
                        "session={id} request={request} profile=scoped rpc={} nocount={no_count} slots={}",
                        kind == 3,
                        spec.params.len(),
                    ));
                }
                metrics.queries_started.inc();
                let result = stream::run(
                    &mut input,
                    &mut output,
                    &mut pg,
                    &plan,
                    kind == 3,
                    stream::Context {
                        id,
                        request,
                        no_count,
                        generation: Some(&pinned),
                        #[cfg(feature = "catalog-lab")]
                        observed_rows,
                        metrics,
                    },
                )
                .await;
                metrics.finished(started.elapsed());
                match result {
                    Ok(stream::Next::Read(rows)) => metrics.rows.add(rows as u64),
                    Ok(stream::Next::Cancelled) => break,
                    Ok(stream::Next::Close) => {
                        metrics.queries_failed.inc();
                        break;
                    }
                    Err(error) => {
                        metrics.queries_failed.inc();
                        return Err(error);
                    }
                }
            }
        }
    }
    Ok(())
}

async fn session_command(
    output: &mut (impl AsyncWrite + Unpin),
    no_count: &mut bool,
    command: SessionCommand,
) -> io::Result<()> {
    let (named, name, value) = match command {
        SessionCommand::SetNoCount(enabled) => {
            tds::send(output, &tds::set_ack()).await?;
            *no_count = enabled;
            return Ok(());
        }
        SessionCommand::Version { named } => (named, "Version", "PoSQL TDS 7.4"),
        SessionCommand::DatabaseName { named } => (named, "DatabaseName", "Sales"),
    };
    let columns = [Column {
        name: if named { name.into() } else { String::new() },
        kind: Kind::NVarChar,
        nullable: false,
    }];
    let mut response = tds::ResponseWriter::new(output, false).with_no_count(*no_count);
    response.start(&columns).await?;
    response.row(&columns, &[Value::Text(value.into())]).await?;
    response.finish(1).await
}

#[tokio::main]
async fn main() -> io::Result<()> {
    let signals = reload::Reload::install()?;
    let settings = Settings::load()?;
    // Only publish the immutable startup snapshot after its complete probe
    // transaction has committed. No TDS or health socket exists on failure.
    let startup = settings.active.pin();
    if matches!(startup.surface, QuerySurface::Catalog(_)) {
        timeout(Duration::from_secs(10), startup.backend.probe())
            .await?
            .map_err(|_| io::Error::other("Catalog verification failed"))?;
    }
    drop(startup);
    let log = logging::install()?;
    let listener = TcpListener::bind(settings.listen).await?;
    let health = match settings.health_port {
        Some(port) => Some(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?),
        None => None,
    };
    let gateway = Arc::new(Gateway {
        admission: Admission::new(settings.limits),
        settings,
        probe: Semaphore::new(1),
        metrics: Metrics::default(),
    });
    #[cfg(unix)]
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let shutdown = async {
        #[cfg(unix)]
        tokio::select! {
            _ = terminate.recv() => Ok(()),
            result = tokio::signal::ctrl_c() => result,
        }
        #[cfg(not(unix))]
        tokio::signal::ctrl_c().await
    };
    tokio::pin!(shutdown);
    gateway.settings.active.initialize_metrics(&gateway.metrics);
    println!("PoSQL listening on {}", listener.local_addr()?);
    let mut supervisor = JoinSet::new();
    let admission = gateway.admission.clone();
    supervisor.spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            admission.sweep();
        }
    });
    if let Some(health) = health {
        println!("PoSQL health on {}", health.local_addr()?);
        supervisor.spawn(health::serve(health, gateway.clone()));
    }
    let mut reload = Box::pin(signals.next(&gateway));
    let mut sessions = JoinSet::new();
    let mut id = 0_u64;
    let result = loop {
        tokio::select! {
            biased;
            result = &mut shutdown => break result,
            (signals, candidate) = &mut reload => {
                gateway.settings.active.finish(candidate, gateway.settings.limits.drain, &gateway.metrics);
                reload.set(signals.next(&gateway));
            }
            Some(_) = supervisor.join_next(), if !supervisor.is_empty() => {
                break Err(io::Error::other("supervisor stopped"));
            }
            Some(done) = sessions.join_next(), if !sessions.is_empty() => {
                if done.is_err() { emit_event(format_args!("session task failed")); }
            }
            connection = listener.accept() => {
                let start = tokio::time::Instant::now();
                let (socket, peer) = match connection {
                    Ok(pair) => pair,
                    Err(error) => break Err(error),
                };
                let Some(permit) = gateway.admission.accept(peer.ip(), start, &gateway.metrics) else {
                    continue;
                };
                id = id.wrapping_add(1);
                let service = gateway.clone();
                sessions.spawn(async move {
                    let result = service.serve(socket, id, permit).await;
                    service.metrics.session_finished(result);
                });
            }
        }
    };
    drop(reload); // no detached candidate may publish after shutdown
    let deadline = tokio::time::Instant::now() + gateway.settings.limits.drain;
    gateway.admission.drain();
    gateway.settings.active.shutdown(deadline);
    drop(listener);
    emit_event(format_args!("draining sessions={}", sessions.len()));
    // Observe each completion without letting one panicking session abort the drain.
    let finish = async {
        while let Some(done) = sessions.join_next().await {
            if done.is_err() {
                emit_event(format_args!("session task failed while draining"));
            }
        }
    };
    if tokio::time::timeout_at(deadline, finish).await.is_err() {
        emit_event(format_args!(
            "drain deadline reached remaining={}",
            sessions.len()
        ));
        sessions.shutdown().await;
    }
    supervisor.shutdown().await;
    log.drain(deadline).await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use posql_core::{QueryPlan, Source};
    use std::cell::Cell;
    use tokio::io::{AsyncWriteExt, DuplexStream, duplex};
    use tokio::sync::mpsc;

    const FIRST: &str = "SELECT TOP (2) o.Id AS OrderId, c.Id AS CustomerId, c.Name AS Name,
        ISNULL(c.SortKey, 0) AS RankKey, o.Paid AS Paid FROM dbo.Customers AS c
        INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId ORDER BY o.Id ASC";
    const TOTAL: &str = "SELECT COUNT(*) AS Total FROM dbo.Customers AS c
        INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId";
    const SET_DONE: [u8; 13] = [0xfd, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    struct Orders<'a> {
        calls: &'a Cell<usize>,
        overflow: bool,
    }

    impl stream::Backend for Orders<'_> {
        async fn execute(
            &mut self,
            plan: &QueryPlan,
            rows: mpsc::Sender<Vec<Value>>,
        ) -> Result<usize, &'static str> {
            self.calls.set(self.calls.get() + 1);
            assert_eq!(plan.source, Source::CustomersOrders);
            if plan.columns[0].name == "Total" {
                if self.overflow {
                    return Err("integer out of range");
                }
                rows.send(vec![Value::Int(5)]).await.unwrap();
                return Ok(1);
            }
            for (order, customer, name, rank, paid) in [
                (10, 1, Value::Null, 0, true),
                (20, 2, Value::Text("Huế".into()), 2, false),
            ] {
                rows.send(vec![
                    Value::Int(order),
                    Value::Int(customer),
                    name,
                    Value::Int(rank),
                    Value::Bit(paid),
                ])
                .await
                .unwrap();
            }
            Ok(2)
        }

        async fn send_cancel(&mut self) -> bool {
            panic!("no active query when late ATTENTION arrives")
        }
    }

    async fn send_batch(peer: &mut DuplexStream, sql: &str) {
        // SQLBatch with the required ALL_HEADERS transaction descriptor.
        let mut body = vec![
            22, 0, 0, 0, 18, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0,
        ];
        body.extend(sql.encode_utf16().flat_map(u16::to_le_bytes));
        let [hi, lo] = ((body.len() + 8) as u16).to_be_bytes();
        peer.write_all(&[1, 1, hi, lo, 0, 0, 1, 0]).await.unwrap();
        peer.write_all(&body).await.unwrap();
    }

    async fn batch(peer: &mut DuplexStream, sql: &str) -> Vec<u8> {
        send_batch(peer, sql).await;
        let (kind, response) = tds::receive(peer).await.unwrap();
        assert_eq!(kind, 4);
        response
    }

    #[tokio::test(start_paused = true)]
    async fn admitted_query_finishes_once_during_drain_then_closes() {
        use tokio::io::AsyncReadExt;
        struct Running(Arc<reload::Generation>);
        impl stream::Backend for Running {
            async fn execute(
                &mut self,
                _: &QueryPlan,
                rows: mpsc::Sender<Vec<Value>>,
            ) -> Result<usize, &'static str> {
                self.0
                    .retire(tokio::time::Instant::now() + Duration::from_secs(2));
                tokio::time::sleep(Duration::from_secs(1)).await;
                rows.send(vec![Value::Int(1)]).await.unwrap();
                Ok(1)
            }

            async fn send_cancel(&mut self) -> bool {
                panic!("completed inside drain")
            }
        }
        let pinned = reload::fixture(QuerySurface::Legacy(SqlProfile::SalesV2));
        let metrics = Metrics::default();
        let (mut client, server) = duplex(1024);
        let (result, ()) = tokio::join!(
            requests(server, Running(pinned.clone()), 1, pinned, &metrics),
            async {
                assert!(
                    batch(&mut client, TOTAL)
                        .await
                        .ends_with(&select_done(Some(1)))
                );
                assert_eq!(client.read(&mut [0; 1]).await.unwrap(), 0);
            }
        );
        result.unwrap();
        assert_eq!(metrics.queries_started.get(), 1);
        assert_eq!(metrics.rows.get(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn retirement_closes_idle_and_rejects_already_buffered_frames() {
        use tokio::io::AsyncReadExt;
        for queued in [false, true] {
            let calls = Cell::new(0);
            let metrics = Metrics::default();
            let pinned = reload::fixture(QuerySurface::Legacy(SqlProfile::SalesV2));
            let (mut peer, server) = duplex(1024);
            if queued {
                send_batch(&mut peer, TOTAL).await;
                pinned.retire(tokio::time::Instant::now());
            }
            let start = tokio::time::Instant::now();
            let (result, ()) = tokio::join!(biased;
                requests(server, Orders { calls: &calls, overflow: false }, 1, pinned.clone(), &metrics),
                async {
                    if !queued { pinned.retire(tokio::time::Instant::now()); }
                }
            );
            result.unwrap();
            assert_eq!(tokio::time::Instant::now(), start);
            assert_eq!(peer.read(&mut [0; 1]).await.unwrap(), 0);
            assert_eq!(calls.get(), 0);
            assert_eq!(metrics.queries_started.get(), 0);
        }
    }

    fn select_done(rows: Option<u64>) -> Vec<u8> {
        let mut expected = vec![0xfd, if rows.is_some() { 0x10 } else { 0 }, 0, 0xc1, 0];
        expected.extend(rows.unwrap_or(0).to_le_bytes());
        expected
    }

    fn scalar(name: &str, value: &str, count: bool) -> Vec<u8> {
        let mut expected = vec![
            0x81, 1, 0, 0, 0, 0, 0, 0, 0, 0xe7, 100, 0, 9, 4, 0xd0, 0, 0x34,
        ];
        expected.push(name.encode_utf16().count() as u8);
        expected.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
        expected.push(0xd1);
        expected.extend((value.encode_utf16().count() as u16 * 2).to_le_bytes());
        expected.extend(value.encode_utf16().flat_map(u16::to_le_bytes));
        expected.extend(select_done(count.then_some(1)));
        expected
    }

    async fn late_attention(peer: &mut DuplexStream) {
        peer.write_all(&[6, 1, 0, 8, 0, 0, 1, 0]).await.unwrap();
        let mut ack = SET_DONE;
        ack[1] = 0x20;
        assert_eq!(tds::receive(peer).await.unwrap(), (4, ack.to_vec()));
    }

    #[test]
    fn session_io_distinguishes_login_denial_from_write_failure() {
        use io::ErrorKind::{BrokenPipe, Interrupted, PermissionDenied, TimedOut, UnexpectedEof};
        let metrics = Metrics::default();
        assert_eq!(login_outcome(Ok(7)).unwrap(), Some(7));
        for kind in [PermissionDenied, Interrupted, TimedOut, UnexpectedEof] {
            assert_eq!(login_outcome::<()>(Err(kind.into())).unwrap(), None);
        }
        let error = io::Error::new(BrokenPipe, "private fixture text");
        let failed = login_outcome::<()>(Err(error));
        assert_eq!(failed.as_ref().unwrap_err().kind(), BrokenPipe);
        metrics.session_finished(failed.map(|_| ()));
        let text = metrics.render(Default::default());
        assert!(text.contains("# TYPE posql_session_io_errors_total counter\n"));
        assert!(text.contains("posql_session_io_errors_total 1\n"));
        assert!(!text.contains("private fixture text"));
    }

    #[tokio::test(start_paused = true)]
    async fn session_io_counts_idle_timeout_and_truncation_but_not_clean_eof() {
        let metrics = Metrics::default();
        let calls = Cell::new(0);
        let serve = |socket| {
            requests(
                socket,
                Orders {
                    calls: &calls,
                    overflow: false,
                },
                1,
                reload::fixture(QuerySurface::Legacy(SqlProfile::SalesV2)),
                &metrics,
            )
        };
        let (mut peer, socket) = duplex(1024);
        let (result, ()) = tokio::join!(serve(socket), async {
            assert_eq!(batch(&mut peer, "SET NOCOUNT ON").await, SET_DONE);
            drop(peer);
        });
        result.as_ref().unwrap();
        metrics.session_finished(result);
        assert!(
            metrics
                .render(Default::default())
                .contains("posql_session_io_errors_total 0\n")
        );

        let (mut peer, socket) = duplex(32);
        peer.write_all(&[1, 1, 0]).await.unwrap();
        drop(peer);
        let truncated = serve(socket).await;
        assert_eq!(
            truncated.as_ref().unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
        metrics.session_finished(truncated);

        let (_idle_peer, socket) = duplex(32);
        let start = tokio::time::Instant::now();
        let expired = serve(socket).await;
        assert_eq!(
            expired.as_ref().unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        assert!(start.elapsed() >= Duration::from_secs(60));
        metrics.session_finished(expired);
        let text = metrics.render(Default::default());
        assert!(text.contains("posql_session_io_errors_total 2\n"));
        assert!(text.contains("posql_queries_failed_total 0\n"));
        assert_eq!(calls.get(), 0);
    }

    #[tokio::test]
    async fn nocount_is_per_connection_and_session_commands_never_execute_on_pg() {
        let metrics = Metrics::default();
        let calls = Cell::new(0);
        let serve = |socket, id| {
            requests(
                socket,
                Orders {
                    calls: &calls,
                    overflow: false,
                },
                id,
                reload::fixture(QuerySurface::Legacy(SqlProfile::SalesV2)),
                &metrics,
            )
        };
        let (mut x, a) = duplex(1024);
        let (mut y, b) = duplex(1024);
        let (a, b, ()) = tokio::join!(serve(a, 1), serve(b, 2), async {
            assert_eq!(
                batch(&mut x, "SELECT @@VERSION AS [Version]").await,
                scalar("Version", "PoSQL TDS 7.4", true)
            );
            assert_eq!(
                batch(&mut x, "SELECT DB_NAME() AS [DatabaseName]").await,
                scalar("DatabaseName", "Sales", true)
            );
            for _ in 0..2 {
                assert_eq!(batch(&mut x, "SET NOCOUNT ON").await, SET_DONE);
            }
            assert_eq!(
                batch(&mut x, "SELECT @@VERSION").await,
                scalar("", "PoSQL TDS 7.4", false)
            );
            assert_eq!(
                batch(&mut x, "SELECT DB_NAME()").await,
                scalar("", "Sales", false)
            );
            assert_eq!(calls.get(), 0);
            let suppressed = batch(&mut x, FIRST).await;
            assert!(suppressed.ends_with(&select_done(None)));
            let normal = batch(&mut y, FIRST).await;
            assert!(normal.ends_with(&select_done(Some(2))));
            assert_eq!(
                &suppressed[..suppressed.len() - 13],
                &normal[..normal.len() - 13]
            );
            assert_eq!(
                batch(&mut x, "SET NOCOUNT OFF; SELECT 1").await,
                tds::error(50001, false)
            );
            assert!(batch(&mut x, TOTAL).await.ends_with(&select_done(None)));
            assert_eq!(batch(&mut x, "SET NOCOUNT OFF").await, SET_DONE);
            assert_eq!(batch(&mut x, FIRST).await, normal);
            assert_eq!(batch(&mut x, "SET NOCOUNT ON").await, SET_DONE);
            late_attention(&mut x).await;
            late_attention(&mut y).await;
        });
        a.unwrap();
        b.unwrap();
        let (mut z, c) = duplex(1024);
        let (c, ()) = tokio::join!(serve(c, 3), async {
            assert!(batch(&mut z, FIRST).await.ends_with(&select_done(Some(2))));
            late_attention(&mut z).await;
        });
        c.unwrap();
        assert_eq!(calls.get(), 5);
        let report = metrics.render(Default::default());
        for line in [
            "posql_session_commands_total 8",
            "posql_queries_started_total 5",
            "posql_queries_rejected_total 1",
            "posql_rows_total 9",
            "posql_query_duration_seconds_count 5",
            "posql_time_to_first_row_seconds_count 5",
        ] {
            assert!(report.lines().any(|actual| actual == line), "{line}");
        }
    }

    #[tokio::test]
    async fn simulated_count_overflow_fails_the_request_and_closes_the_connection() {
        let metrics = Metrics::default();
        let calls = Cell::new(0);
        let (mut peer, socket) = duplex(1024);
        let (result, ()) = tokio::join!(
            requests(
                socket,
                Orders {
                    calls: &calls,
                    overflow: true
                },
                1,
                reload::fixture(QuerySurface::Legacy(SqlProfile::SalesV2)),
                &metrics
            ),
            async {
                assert_eq!(batch(&mut peer, TOTAL).await, tds::error(50002, false));
                assert_eq!(
                    tds::receive(&mut peer).await.unwrap_err().kind(),
                    io::ErrorKind::UnexpectedEof
                );
            }
        );
        result.unwrap();
        assert_eq!(calls.get(), 1);
        assert!(
            metrics
                .render(Default::default())
                .contains("posql_queries_failed_total 1\n")
        );
    }
}
