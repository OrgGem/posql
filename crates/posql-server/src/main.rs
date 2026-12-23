//! One authenticated TDS connection owns one PostgreSQL session.
mod config;
mod health;
mod metrics;
mod stream;
use config::Settings;
use metrics::Metrics;
use posql_postgres::Session;
use posql_tds as tds;
use std::{
    io,
    net::Ipv4Addr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    task::JoinSet,
    time::timeout,
};

static PROFILE: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("POSQL_PROFILE").as_deref() == Ok("1"));

struct Gateway {
    settings: Settings,
    slots: Arc<Semaphore>,
    probe: Semaphore,
    draining: AtomicBool,
    metrics: Metrics,
}

impl Gateway {
    async fn serve(&self, socket: TcpStream, id: u64) -> io::Result<()> {
        socket.set_nodelay(true)?;
        let (stream, mut pg) = timeout(Duration::from_secs(10), async {
            let mut stream = tds::handshake(socket, &self.settings.tls).await?;
            let (kind, login) = tds::receive(&mut stream).await?;
            if kind != 0x10 || !self.settings.auth.accepts(&login) {
                self.metrics.login_failures.inc();
                tds::send(&mut stream, &tds::error(18456, false)).await?;
                return Err(io::Error::other("login denied"));
            }
            drop(login);
            let pg = match Session::connect(&self.settings.backend).await {
                Ok(pg) => pg,
                Err(reason) => {
                    self.metrics.login_failures.inc();
                    tds::send(&mut stream, &tds::error(50002, false)).await?;
                    return Err(io::Error::other(reason));
                }
            };
            tds::send(&mut stream, &tds::login_ack()).await?;
            Ok((stream, pg))
        })
        .await??;

        let (reader, mut output) = tokio::io::split(stream);
        let mut input = tokio::io::BufReader::new(reader);
        let write_timeout = Duration::from_secs(10);
        for request in 1_u64.. {
            let (kind, packet) =
                timeout(Duration::from_secs(60), tds::receive(&mut input)).await??;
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
                self.metrics.queries_rejected.inc();
                timeout(
                    write_timeout,
                    tds::send(&mut output, &tds::error(50001, false)),
                )
                .await??;
                break;
            }
            let started = Instant::now();
            let plan = tds::decode(kind, &packet).and_then(|q| {
                let decoded = (*PROFILE).then(Instant::now);
                let result = posql_compiler::compile(&q.sql, &q.params);
                if let Some(t) = decoded {
                    eprintln!(
                        "session={id} request={request} profile=compile decode_us={} compile_us={}",
                        t.duration_since(started).as_micros(),
                        t.elapsed().as_micros(),
                    );
                }
                result
            });
            match plan {
                Err(reason) => {
                    self.metrics.queries_rejected.inc();
                    eprintln!("session={id} request={request} rejected={reason}");
                    timeout(
                        write_timeout,
                        tds::send(&mut output, &tds::error(50001, kind == 3)),
                    )
                    .await??;
                }
                Ok(plan) => {
                    self.metrics.queries_started.inc();
                    let result = stream::run(
                        &mut input,
                        &mut output,
                        &mut pg,
                        &plan,
                        kind == 3,
                        stream::Context {
                            id,
                            request,
                            metrics: &self.metrics,
                        },
                    )
                    .await;
                    self.metrics.finished(started.elapsed());
                    match result {
                        Ok(stream::Next::Read(rows)) => self.metrics.rows.add(rows as u64),
                        Ok(stream::Next::Cancelled) => break,
                        Ok(stream::Next::Close) => {
                            self.metrics.queries_failed.inc();
                            break;
                        }
                        Err(error) => {
                            self.metrics.queries_failed.inc();
                            return Err(error);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

#[tokio::main]
async fn main() -> io::Result<()> {
    let settings = Settings::load()?;
    let listener = TcpListener::bind(settings.listen).await?;
    let health = match settings.health_port {
        Some(port) => Some(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?),
        None => None,
    };
    let gateway = Arc::new(Gateway {
        slots: Arc::new(Semaphore::new(settings.max_sessions)),
        settings,
        probe: Semaphore::new(1),
        draining: AtomicBool::new(false),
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
                break Err(io::Error::other("health listener stopped"));
            }
            Some(done) = sessions.join_next(), if !sessions.is_empty() => {
                if done.is_err() { eprintln!("session task failed"); }
            }
            connection = listener.accept() => {
                let (socket, _) = match connection {
                    Ok(pair) => pair,
                    Err(error) => break Err(error),
                };
                let Ok(permit) = gateway.slots.clone().try_acquire_owned() else {
                    gateway.metrics.sessions_rejected.inc();
                    continue;
                };
                id = id.wrapping_add(1);
                let service = gateway.clone();
                sessions.spawn(async move {
                    let _guard = permit;
                    if let Err(err) = service.serve(socket, id).await
                        && err.kind() != io::ErrorKind::UnexpectedEof
                    {
                        eprintln!("session={id} ended kind={:?}", err.kind());
                    }
                });
            }
        }
    };
    gateway.draining.store(true, Ordering::Release);
    drop(listener);
    eprintln!("draining sessions={}", sessions.len());
    // Observe each completion without letting one panicking session abort the drain.
    let finish = async {
        while let Some(done) = sessions.join_next().await {
            if done.is_err() {
                eprintln!("session task failed while draining");
            }
        }
    };
    if timeout(gateway.settings.drain, finish).await.is_err() {
        eprintln!("drain deadline reached remaining={}", sessions.len());
        sessions.shutdown().await;
    }
    supervisor.shutdown().await;
    result
}
