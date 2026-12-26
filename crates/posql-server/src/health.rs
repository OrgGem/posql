//! Loopback-only HTTP endpoints for the local supervisor. One request per connection.
use crate::{Gateway, admission::Admission};
use std::{io, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    task::JoinSet,
    time::timeout,
};

pub async fn serve(listener: TcpListener, service: Arc<Gateway>) -> io::Result<()> {
    let mut requests = JoinSet::new();
    loop {
        tokio::select! {
            Some(_) = requests.join_next(), if !requests.is_empty() => (),
            connection = listener.accept(), if requests.len() < 16 => {
                let (socket, _) = connection?;
                let service = service.clone();
                requests.spawn(async move {
                    let _ = timeout(Duration::from_secs(5), respond(socket, &service)).await;
                });
            }
        }
    }
}

async fn ready(
    admission: &Admission,
    slot: &Semaphore,
    probe: impl Future<Output = Result<(), &'static str>>,
) -> bool {
    if !admission.accepting() {
        return false;
    }
    // At most one additional PG connection, budgeted separately from TDS.
    let Ok(_guard) = slot.try_acquire() else {
        return false;
    };
    let result = timeout(Duration::from_secs(3), probe).await;
    matches!(result, Ok(Ok(()))) && admission.accepting()
}

fn path(headers: &[u8]) -> Option<&str> {
    let line = std::str::from_utf8(headers).ok()?.split_once("\r\n")?.0;
    let mut fields = line.split(' ');
    let ("GET", path, "HTTP/1.0" | "HTTP/1.1") = (fields.next()?, fields.next()?, fields.next()?)
    else {
        return None;
    };
    fields.next().is_none().then_some(path)
}

async fn respond(mut socket: TcpStream, gw: &Gateway) -> io::Result<()> {
    let mut buf = [0; 4096];
    let mut len = 0;
    while !buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
        let read = socket.read(&mut buf[len..]).await?;
        if read == 0 {
            return Ok(());
        }
        len += read;
    }
    let (status, body) = match path(&buf[..len]) {
        Some("/live") => ("200 OK", "live\n".into()),
        Some("/ready") => {
            let pinned = gw.settings.active.pin();
            if ready(&gw.admission, &gw.probe, pinned.backend.probe()).await && pinned.admits() {
                ("200 OK", "ready\n".into())
            } else {
                ("503 Service Unavailable", "not ready\n".into())
            }
        }
        Some("/metrics") => ("200 OK", gw.metrics.render(gw.admission.snapshot())),
        _ => ("404 Not Found", "not found\n".into()),
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: text/plain; version=0.0.4; charset=utf-8\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(response.as_bytes()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn readiness_allows_reserved_capacity_and_rechecks_after_probe() {
        use crate::{config::Limits, metrics::Metrics};
        use std::net::Ipv4Addr;
        use tokio::time::Instant;

        let metrics = Metrics::default();
        let gate = Admission::new(Limits {
            preauth: 3,
            per_ip: 2,
            ..Limits::load(|_| Ok(None)).unwrap()
        });
        let slot = Semaphore::new(1);
        let accept = |n| gate.accept(Ipv4Addr::new(192, 0, 2, n).into(), Instant::now(), &metrics);
        let pending = [accept(1).unwrap(), accept(2).unwrap()];
        assert!(accept(1).is_none());
        assert!(ready(&gate, &slot, async { Ok(()) }).await);
        let mut last = None;
        assert!(
            !ready(&gate, &slot, async {
                last = Some(accept(3).unwrap());
                Ok(())
            })
            .await
        );
        drop((last, pending));
        assert!(ready(&gate, &slot, async { Ok(()) }).await);
    }

    #[tokio::test(start_paused = true)]
    async fn readiness_checks_both_budgets_before_and_after_a_single_probe() {
        use crate::{config::Limits, metrics::Metrics};
        use std::{future::pending, net::Ipv4Addr};
        use tokio::time::Instant;

        let metrics = Metrics::default();
        let gate = Admission::new(Limits {
            preauth: 2,
            per_ip: 1,
            sessions: 1,
            ..Limits::load(|_| Ok(None)).unwrap()
        });
        let slot = Semaphore::new(1);
        let accept = |n| {
            gate.accept(Ipv4Addr::new(192, 0, 2, n).into(), Instant::now(), &metrics)
                .unwrap()
        };
        let skip = || ready(&gate, &slot, async { panic!("probe must be skipped") });
        let ok = || ready(&gate, &slot, async { Ok(()) });
        let busy = slot.try_acquire().unwrap();
        assert!(!skip().await);
        drop(busy);
        let mut first = accept(1);
        assert!(ok().await); // only the per-IP limit is full
        let mut second = None;
        assert!(
            !ready(&gate, &slot, async {
                second = Some(accept(2));
                Ok(())
            })
            .await
        );
        assert!(!skip().await);
        drop(second);
        assert!(
            !ready(&gate, &slot, async {
                assert_eq!(
                    first.promote().unwrap(),
                    crate::admission::Promotion::Granted
                );
                Ok(())
            })
            .await
        );
        assert!(!skip().await);
        drop(first);
        assert!(!ready(&gate, &slot, async { Err("unavailable") }).await);
        let start = Instant::now();
        assert!(!ready(&gate, &slot, pending()).await);
        assert_eq!(start.elapsed(), Duration::from_secs(3));
        assert!(ok().await);
        assert!(
            !ready(&gate, &slot, async {
                gate.drain();
                Ok(())
            })
            .await
        );
        assert!(!skip().await);
    }

    #[test]
    fn only_routes_exact_get_requests() {
        assert_eq!(path(b"GET /ready HTTP/1.1\r\n\r\n"), Some("/ready"));
        for invalid in [
            b"POST /live HTTP/1.1\r\n".as_slice(),
            b"GET /ready",
            b"GET /live HTTP/1.1 etc\r\n",
        ] {
            assert_eq!(path(invalid), None);
        }
    }
}
