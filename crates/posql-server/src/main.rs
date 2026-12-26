//! One authenticated TDS connection owns one PostgreSQL session.
mod admission;
mod config;
mod health;
mod logging;
mod login;
mod metrics;
mod stream;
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
        let established = login::establish(
            &mut permit,
            &self.metrics,
            &self.settings.auth,
            tds::Prelogin::read(socket),
            async |options| {
                let (stream, suite) = options.accept(&self.settings.tls).await?;
                self.metrics.tls_accepted(suite);
                Ok(stream)
            },
            async || Session::connect(&self.settings.backend).await,
        )
        .await;
        let Some((stream, pg)) = login_outcome(established)? else {
            return Ok(());
        };
        requests(stream, pg, id, self.settings.surface.clone(), &self.metrics).await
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
    surface: QuerySurface,
    metrics: &Metrics,
) -> io::Result<()> {
    let mut no_count = false;

    let (reader, mut output) = tokio::io::split(stream);
    let mut input = tokio::io::BufReader::new(reader);
    let write_timeout = Duration::from_secs(10);
    for request in 1_u64.. {
        let Some((kind, packet)) = next_request(&mut input).await? else {
            break;
        };
        if kind == stream::ATTENTION && packet.is_empty() {
            // Late arrival after the previous DONE. No active PG command.
            timeout(
                write_timeout,
                tds::ResponseWriter::new(&mut output, false).attention(),
            )
            .await??;
            break;
        }
        if !matches!(kind, 1 | 3) {
            metrics.queries_rejected.inc();
            timeout(
                write_timeout,
                tds::send(&mut output, &tds::error(50001, false)),
            )
            .await??;
            break;
        }
        let started = Instant::now();
        let decoded_request = match &surface {
            QuerySurface::Legacy(_) => tds::decode(kind, &packet),
            QuerySurface::Catalog(_) => tds::decode_catalog(kind, &packet),
        };
        let command = decoded_request.and_then(|q| {
            let decoded = (*PROFILE).then(Instant::now);
            let result = match &surface {
                QuerySurface::Legacy(profile) => {
                    posql_compiler::classify(*profile, q.rpc, &q.sql, &q.params)
                }
                // This exact initialization batch requests the supported defaults.
                // Acknowledge locally and never forward a session batch to PostgreSQL.
                QuerySurface::Catalog(_)
                    if request == 1 && !q.rpc && tds::is_catalog_init(&q.sql) =>
                {
                    Ok(Command::Session(SessionCommand::SetNoCount(false)))
                }
                QuerySurface::Catalog(catalog) => {
                    posql_compiler::compile_catalog(catalog, &q.sql, &q.params).map(Command::Query)
                }
            };
            if let Some(t) = decoded {
                emit_event(format_args!(
                    "session={id} request={request} profile=compile decode_us={} compile_us={}",
                    t.duration_since(started).as_micros(),
                    t.elapsed().as_micros(),
                ));
            }
            result
        });
        match command {
            Err(reason) => {
                metrics.queries_rejected.inc();
                emit_event(format_args!(
                    "session={id} request={request} rejected={reason}"
                ));
                timeout(
                    write_timeout,
                    tds::send(&mut output, &tds::error(50001, kind == 3)),
                )
                .await??;
            }
            Ok(Command::Session(command)) => {
                timeout(
                    write_timeout,
                    session_command(&mut output, &mut no_count, command),
                )
                .await??;
                metrics.session_commands.inc();
            }
            Ok(Command::Query(plan)) => {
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
    let settings = Settings::load()?;
    // Only publish the immutable startup snapshot after its complete probe
    // transaction has committed. No TDS or health socket exists on failure.
    if matches!(settings.surface, QuerySurface::Catalog(_)) {
        timeout(Duration::from_secs(10), settings.backend.probe())
            .await?
            .map_err(|_| io::Error::other("Catalog verification failed"))?;
    }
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
    let mut sessions = JoinSet::new();
    let mut id = 0_u64;
    let result = loop {
        tokio::select! {
            biased;
            result = &mut shutdown => break result,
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
    let deadline = tokio::time::Instant::now() + gateway.settings.limits.drain;
    gateway.admission.drain();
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

    async fn batch(peer: &mut DuplexStream, sql: &str) -> Vec<u8> {
        // SQLBatch with the required ALL_HEADERS transaction descriptor.
        let mut body = vec![
            22, 0, 0, 0, 18, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0,
        ];
        body.extend(sql.encode_utf16().flat_map(u16::to_le_bytes));
        let [hi, lo] = ((body.len() + 8) as u16).to_be_bytes();
        peer.write_all(&[1, 1, hi, lo, 0, 0, 1, 0]).await.unwrap();
        peer.write_all(&body).await.unwrap();
        let (kind, response) = tds::receive(peer).await.unwrap();
        assert_eq!(kind, 4);
        response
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
                QuerySurface::Legacy(SqlProfile::SalesV2),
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
                QuerySurface::Legacy(SqlProfile::SalesV2),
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
                QuerySurface::Legacy(SqlProfile::SalesV2),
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
