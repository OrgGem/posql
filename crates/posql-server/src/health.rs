//! Loopback-only HTTP endpoints for the local supervisor. One request per connection.
use crate::Gateway;
use std::{
    io,
    sync::{Arc, atomic::Ordering},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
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

async fn ready(gw: &Gateway) -> bool {
    let accepting = || !gw.draining.load(Ordering::Acquire) && gw.slots.available_permits() > 0;
    if !accepting() {
        return false;
    }
    // At most one additional PG connection, budgeted separately from TDS.
    let Ok(_guard) = gw.probe.try_acquire() else {
        return false;
    };
    let result = timeout(Duration::from_secs(3), gw.settings.backend.probe()).await;
    matches!(result, Ok(Ok(()))) && accepting()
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
            if ready(gw).await {
                ("200 OK", "ready\n".into())
            } else {
                ("503 Service Unavailable", "not ready\n".into())
            }
        }
        Some("/metrics") => {
            let max = gw.settings.max_sessions;
            (
                "200 OK",
                gw.metrics.render(
                    max - gw.slots.available_permits(),
                    max,
                    gw.draining.load(Ordering::Acquire),
                ),
            )
        }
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
