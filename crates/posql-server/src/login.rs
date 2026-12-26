//! Admission deadlines include time spent waiting for the session task to start.
use crate::{
    admission::{Permit, Promotion},
    metrics::{Counter, Metrics},
    reload::Generation,
};
use posql_tds::{self as tds, Login, LoginStatus};
use std::{io, sync::Arc};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::watch,
    time::{Instant, sleep_until},
};

async fn before<T>(
    deadline: Instant,
    shutdown: &mut watch::Receiver<bool>,
    timeouts: &Counter,
    operation: impl Future<Output = io::Result<T>>,
) -> io::Result<T> {
    if Instant::now() < deadline {
        let result = tokio::select! {
            biased;
            _ = shutdown.wait_for(|stop| *stop) => return Err(io::ErrorKind::Interrupted.into()),
            _ = sleep_until(deadline) => None,
            result = operation => Some(result),
        };
        // An immediately ready I/O future can finish in the same poll as expiry.
        if let Some(result) = result
            && Instant::now() < deadline
        {
            return result;
        }
    }
    timeouts.inc();
    Err(io::ErrorKind::TimedOut.into())
}

async fn reject<T>(stream: &mut (impl AsyncWrite + Unpin), number: u32) -> io::Result<T> {
    tds::send(stream, &tds::error(number, false)).await?;
    // Only a completed denial is a policy outcome. A failed write above
    // retains its transport error for the session supervisor.
    Err(io::ErrorKind::PermissionDenied.into())
}

async fn cooldown<T>(stream: &mut (impl AsyncWrite + Unpin), metrics: &Metrics) -> io::Result<T> {
    // A policy refusal uses the same wire error as a failed login, but
    // does not indicate an authentication or backend failure.
    metrics.login_cooldown_rejected.inc();
    reject(stream, 18456).await
}

pub async fn establish<P, S, C>(
    permit: &mut Permit,
    metrics: &Metrics,
    auth: &Login,
    options: impl Future<Output = io::Result<P>>,
    secure: impl AsyncFnOnce(P) -> io::Result<S>,
    connect: impl AsyncFnOnce() -> Result<(C, Arc<Generation>), &'static str>,
) -> io::Result<(S, C, Arc<Generation>)>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut shutdown = permit.shutdown();
    let options = before(
        permit.first_deadline(),
        &mut shutdown,
        &metrics.prelogin_timeouts,
        async { options.await.inspect_err(|_| metrics.prelogin_errors.inc()) },
    )
    .await?;
    before(
        permit.deadline(),
        &mut shutdown,
        &metrics.login_timeouts,
        async {
            let mut stream = secure(options)
                .await
                .inspect_err(|_| metrics.tls_errors.inc())?;
            let (kind, login) = tds::receive(&mut stream)
                .await
                .inspect_err(|_| metrics.login_read_errors.inc())?;
            if !permit.login_allowed()? {
                drop(login);
                return cooldown(&mut stream, metrics).await;
            }
            let status = if kind == 0x10 {
                auth.check(&login)
            } else {
                LoginStatus::Malformed
            };
            drop(login);
            permit.check_login()?;
            if status != LoginStatus::Accepted {
                if status == LoginStatus::Denied {
                    permit.failed_login()?;
                }
                metrics.login_failures.inc();
                return reject(&mut stream, 18456).await;
            }
            open_session(permit, metrics, stream, connect).await
        },
    )
    .await
}

// A successful credential check does not reserve a session. Admission must
// recheck the peer atomically with promotion before any backend I/O.
async fn open_session<S: AsyncWrite + Unpin, C>(
    permit: &mut Permit,
    metrics: &Metrics,
    mut stream: S,
    connect: impl AsyncFnOnce() -> Result<(C, Arc<Generation>), &'static str>,
) -> io::Result<(S, C, Arc<Generation>)> {
    match permit.promote()? {
        Promotion::Granted => (),
        Promotion::Cooldown => return cooldown(&mut stream, metrics).await,
        Promotion::Full => {
            metrics.sessions_rejected.inc();
            return reject(&mut stream, 50002).await;
        }
    }
    permit.check_login()?;
    let (pg, generation) = match connect().await {
        Ok(pg) => pg,
        Err(_) => {
            permit.check_login()?;
            metrics.login_failures.inc();
            return reject(&mut stream, 50002).await;
        }
    };
    permit.check_login()?;
    // A reload can occur while opening PG or while writing LOGINACK.
    // Never retry a partially written acknowledgement on a new generation.
    let ack = tds::login_ack();
    tokio::select! {
        biased;
        _ = generation.retired() => return Err(io::ErrorKind::Interrupted.into()),
        result = tds::send(&mut stream, &ack) => result?,
    }
    permit.check_login()?;
    if !generation.admits() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok((stream, pg, generation))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{admission::Admission, config::Limits};
    use std::{
        cell::Cell,
        future::{pending, ready},
        net::Ipv4Addr,
        sync::Arc,
        time::Duration,
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt, DuplexStream, duplex},
        time::{advance, sleep},
    };

    fn gate() -> Arc<Admission> {
        Admission::new(Limits {
            sessions: 1,
            failure_limit: 1,
            ..Limits::load(|_| Ok(None)).unwrap()
        })
    }

    fn accept(gate: &Arc<Admission>, metrics: &Metrics) -> Permit {
        gate.accept(Ipv4Addr::LOCALHOST.into(), Instant::now(), metrics)
            .unwrap()
    }

    // In-memory fixture matching the Login unit test. No TLS or external service.
    fn fixture() -> Vec<u8> {
        let mut data = vec![0u8; 94];
        data[4..8].copy_from_slice(&[4, 0, 0, 0x74]);
        for (field, bytes) in [
            (40, b"u\0".as_slice()),
            (44, &[0xa2, 0xa5]), // "p"
            (68, b"S\0a\0l\0e\0s\0"),
        ] {
            let offset = data.len() as u16;
            data[field..field + 2].copy_from_slice(&offset.to_le_bytes());
            data[field + 2..field + 4].copy_from_slice(&((bytes.len() / 2) as u16).to_le_bytes());
            data.extend_from_slice(bytes);
        }
        let size = data.len() as u32;
        data[..4].copy_from_slice(&size.to_le_bytes());
        let mut wire = vec![0x10, 1, 0, (size + 8) as u8, 0, 0, 1, 0];
        wire.extend(data);
        wire
    }

    async fn response(mut peer: DuplexStream, expected: Vec<u8>) {
        assert_eq!(tds::receive(&mut peer).await.unwrap(), (4, expected));
        assert_eq!(peer.read(&mut [0; 1]).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn completed_denial_is_distinct_from_a_failed_response_write() {
        for number in [18456, 50002] {
            let (peer, mut socket) = duplex(512);
            let error = reject::<()>(&mut socket, number).await.unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
            drop(socket);
            response(peer, tds::error(number, false)).await;

            let (peer, mut socket) = duplex(512);
            drop(peer);
            let error = reject::<()>(&mut socket, number).await.unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn retirement_during_pg_open_or_partial_loginack_disposes_the_session() {
        let metrics = Metrics::default();
        let auth = Login::new("u", "p").unwrap();
        for partial in [false, true] {
            let gate = gate();
            let pinned = test_generation();
            let (mut peer, socket) = duplex(16);
            let mut permit = accept(&gate, &metrics);
            let handshake = establish(
                &mut permit,
                &metrics,
                &auth,
                ready(Ok(socket)),
                async |s| Ok(s),
                async || {
                    if !partial {
                        pinned.retire(Instant::now());
                    }
                    Ok(((), pinned.clone()))
                },
            );
            let (result, ()) = tokio::join!(handshake, async {
                peer.write_all(&fixture()).await.unwrap();
                if partial {
                    assert_eq!(peer.read_u8().await.unwrap(), 4);
                    pinned.retire(Instant::now());
                }
            });
            assert_eq!(result.err().unwrap().kind(), io::ErrorKind::Interrupted);
            drop(permit);
            let mut remaining = vec![];
            peer.read_to_end(&mut remaining).await.unwrap();
            assert_eq!(remaining.len(), if partial { 15 } else { 0 });
            assert_eq!(gate.snapshot().sessions, 0);
            assert_eq!(metrics.login_failures.get(), 0);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn two_logins_compete_for_one_session_before_opening_pg() {
        let gate = gate();
        let metrics = Metrics::default();
        let auth = Login::new("u", "p").unwrap();
        let calls = Cell::new(0);
        let connect = async || {
            calls.set(calls.get() + 1);
            assert_eq!(gate.snapshot().sessions, 1);
            tokio::task::yield_now().await;
            Ok(((), test_generation()))
        };
        let (mut first, a) = duplex(512);
        let (mut second, b) = duplex(512);
        first.write_all(&fixture()).await.unwrap();
        second.write_all(&fixture()).await.unwrap();
        let mut x = accept(&gate, &metrics);
        let mut y = accept(&gate, &metrics);
        let (won, lost) = tokio::join!(
            biased;
            establish(&mut x, &metrics, &auth, ready(Ok(a)), async |s| Ok(s), connect),
            establish(&mut y, &metrics, &auth, ready(Ok(b)), async |s| Ok(s), connect)
        );
        assert!(lost.is_err());
        assert_eq!(calls.get(), 1);
        let state = gate.snapshot();
        assert_eq!((state.sessions, state.preauth), (1, 1));
        drop((won.unwrap(), x, y));
        response(first, tds::login_ack()).await;
        response(second, tds::error(50002, false)).await;
        let report = metrics.render(gate.snapshot());
        assert!(report.contains("posql_sessions_rejected_total 1\n"));
        assert!(report.contains("posql_login_failures_total 0\n"));
        assert!(gate.accepting());
    }

    #[tokio::test(start_paused = true)]
    async fn login_denials_are_generic_and_only_valid_denials_trigger_cooldown() {
        let auth = Login::new("u", "p").unwrap();
        let metrics = Metrics::default();
        let gate = gate();
        for case in ["pg", "malformed", "denied"] {
            let (mut peer, socket) = duplex(512);
            let mut data = fixture();
            match case {
                "malformed" => data[8] = 0,      // incompatible body length
                "denied" => data[8 + 98] = b'X', // wrong database
                _ => (),
            }
            peer.write_all(&data).await.unwrap();
            let mut permit = accept(&gate, &metrics);
            let result = establish(
                &mut permit,
                &metrics,
                &auth,
                ready(Ok(socket)),
                async |s| Ok(s),
                async || {
                    assert_eq!(case, "pg");
                    Err::<((), Arc<Generation>), _>("unavailable")
                },
            )
            .await;
            assert!(result.is_err());
            drop(permit);
            response(
                peer,
                tds::error(if case == "pg" { 50002 } else { 18456 }, false),
            )
            .await;
            let s = gate.snapshot();
            assert_eq!((s.preauth, s.sessions), (0, 0));
            assert_eq!(s.peer_entries, usize::from(case == "denied"));
        }
        assert!(
            gate.accept(Ipv4Addr::LOCALHOST.into(), Instant::now(), &metrics)
                .is_none()
        );
        let report = metrics.render(gate.snapshot());
        assert!(report.contains("posql_login_failures_total 3\n"));
        assert!(report.contains("posql_login_cooldown_rejected_total 0\n"));
        assert!(report.contains("posql_sessions_rejected_total 0\n"));
        assert!(report.contains("posql_cooldown_rejected_total 1\n"));
    }

    #[tokio::test(start_paused = true)]
    async fn auth_cooldown_before_verification_has_one_generic_response_and_no_pg() {
        let auth = Login::new("u", "p").unwrap();
        // An invalid body would fail before promotion if the first policy
        // check were missing. Both fixtures must take the same cooldown path.
        for malformed in [false, true] {
            let gate = gate();
            let metrics = Metrics::default();
            let mut pending = accept(&gate, &metrics);
            accept(&gate, &metrics).failed_login().unwrap();
            let (mut peer, socket) = duplex(512);
            let mut data = fixture();
            if malformed {
                data[8] = 0;
            }
            peer.write_all(&data).await.unwrap();
            let result = establish(
                &mut pending,
                &metrics,
                &auth,
                ready(Ok(socket)),
                async |s| Ok(s),
                unexpected_pg,
            )
            .await;
            assert!(result.is_err());
            drop(pending);
            check_cooldown(peer, &gate, &metrics).await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn auth_cooldown_at_promotion_has_one_generic_response_and_no_pg() {
        let gate = gate();
        let metrics = Metrics::default();
        let auth = Login::new("u", "p").unwrap();
        let mut pending = accept(&gate, &metrics);
        let (mut peer, mut socket) = duplex(512);
        peer.write_all(&fixture()).await.unwrap();
        let (kind, login) = tds::receive(&mut socket).await.unwrap();
        assert_eq!(kind, 0x10);
        assert!(pending.login_allowed().unwrap());
        assert_eq!(auth.check(&login), LoginStatus::Accepted);
        drop(login);
        // Model a concurrent policy change precisely between the two checks.
        accept(&gate, &metrics).failed_login().unwrap();
        let result = open_session(&mut pending, &metrics, socket, unexpected_pg).await;
        assert!(result.is_err());
        drop(pending);
        check_cooldown(peer, &gate, &metrics).await;
    }

    fn test_generation() -> Arc<Generation> {
        crate::reload::fixture(crate::QuerySurface::Legacy(
            posql_core::SqlProfile::CustomersV1,
        ))
    }

    async fn unexpected_pg() -> Result<((), Arc<Generation>), &'static str> {
        panic!("PG must not be opened")
    }

    async fn check_cooldown(peer: DuplexStream, gate: &Arc<Admission>, metrics: &Metrics) {
        response(peer, tds::error(18456, false)).await;
        assert_eq!(metrics.login_cooldown_rejected.get(), 1);
        assert_eq!(metrics.login_failures.get(), 0);
        assert_eq!(metrics.cooldown_rejected.get(), 0);
        assert_eq!(metrics.sessions_rejected.get(), 0);
        assert_eq!((gate.snapshot().sessions, gate.snapshot().preauth), (0, 0));
        advance(Duration::from_secs(30)).await;
        assert!(accept(gate, metrics).login_allowed().unwrap());
    }

    #[tokio::test(start_paused = true)]
    async fn prelogin_deadline_starts_at_accept_and_includes_the_last_fragment() {
        let gate = gate();
        let metrics = Metrics::default();
        let auth = Login::new("u", "p").unwrap();
        for elapsed_ms in [2999, 3000, 3001] {
            let mut permit = accept(&gate, &metrics);
            let (mut peer, socket) = duplex(512);
            peer.write_all(&[0x12, 0, 0, 9, 0, 0, 1, 0, 0])
                .await
                .unwrap();
            advance(Duration::from_millis(elapsed_ms)).await;
            let result = establish(
                &mut permit,
                &metrics,
                &auth,
                tds::Prelogin::read(socket),
                async |_| -> io::Result<DuplexStream> { unreachable!() },
                unexpected_pg,
            )
            .await;
            assert_eq!(result.err().unwrap().kind(), io::ErrorKind::TimedOut);
            assert!(Instant::now() >= permit.first_deadline());
            drop(permit);
            assert_eq!(gate.snapshot().preauth, 0);
        }
        let report = metrics.render(gate.snapshot());
        assert!(report.contains("posql_prelogin_timeouts_total 3\n"));
        assert!(report.contains("posql_login_timeouts_total 0\n"));
    }

    #[tokio::test(start_paused = true)]
    async fn all_pending_stages_observe_one_deadline_and_drain() {
        let auth = Login::new("u", "p").unwrap();
        for stage in ["options", "tls", "login", "connect", "ack"] {
            for drain in [false, true] {
                let gate = gate();
                let metrics = Metrics::default();
                let mut permit = accept(&gate, &metrics);
                let start = Instant::now();
                let (mut peer, socket) = duplex(if stage == "ack" { 16 } else { 512 });
                let handshake = establish(
                    &mut permit,
                    &metrics,
                    &auth,
                    async {
                        if stage == "options" {
                            pending::<()>().await;
                        }
                        Ok(socket)
                    },
                    async |stream| {
                        if stage == "tls" {
                            pending::<()>().await;
                        }
                        Ok(stream)
                    },
                    async || {
                        assert!(matches!(stage, "connect" | "ack"));
                        if stage == "connect" {
                            pending::<()>().await;
                        }
                        Ok(((), test_generation()))
                    },
                );
                let (result, ()) = tokio::join!(handshake, async {
                    if matches!(stage, "connect" | "ack") {
                        peer.write_all(&fixture()).await.unwrap();
                        if stage == "ack" {
                            peer.read_exact(&mut [0; 1]).await.unwrap();
                        }
                    }
                    sleep(Duration::from_secs(1)).await;
                    let state = gate.snapshot();
                    assert_eq!(
                        state.sessions,
                        usize::from(matches!(stage, "connect" | "ack"))
                    );
                    assert_eq!(state.preauth + state.sessions, 1);
                    if drain {
                        gate.drain();
                    }
                });
                let seconds = if drain {
                    1
                } else if stage == "options" {
                    3
                } else {
                    10
                };
                assert_eq!(Instant::now() - start, Duration::from_secs(seconds));
                assert_eq!(
                    result.err().unwrap().kind(),
                    if drain {
                        io::ErrorKind::Interrupted
                    } else {
                        io::ErrorKind::TimedOut
                    }
                );
                drop(permit);
                let state = gate.snapshot();
                assert_eq!(
                    (state.sessions, state.preauth, state.peer_entries),
                    (0, 0, 0)
                );
                let report = metrics.render(state);
                assert!(report.contains(&format!(
                    "posql_prelogin_timeouts_total {}\n",
                    usize::from(!drain && stage == "options")
                )));
                assert!(report.contains(&format!(
                    "posql_login_timeouts_total {}\n",
                    usize::from(!drain && stage != "options")
                )));
            }
        }
    }
}
