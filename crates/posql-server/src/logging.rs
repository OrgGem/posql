//! Fixed-size, best-effort events. Only the writer thread touches stderr.
//! Startup errors before installation are returned to main as usual.
use crate::metrics::Counter;
use std::{
    fmt::{self, Write as _},
    io::{self, Write},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, timeout_at},
};

const CAPACITY: usize = 1024;
static LOG: OnceLock<Arc<Log>> = OnceLock::new();

struct Event {
    len: u16,
    bytes: [u8; 510],
}

impl fmt::Write for Event {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let start = self.len as usize;
        if s.len() > self.bytes.len() - start {
            return Err(fmt::Error);
        }
        self.bytes[start..start + s.len()].copy_from_slice(s.as_bytes());
        self.len += s.len() as u16;
        Ok(())
    }
}

pub struct Log {
    tx: mpsc::WeakSender<Event>,
    pub attempted: Counter,
    pub written: Counter,
    pub dropped: Counter,
    pub errors: Counter,
    peak: AtomicUsize,
}

impl Log {
    fn submit(&self, args: fmt::Arguments<'_>) {
        self.attempted.inc();
        let Some(tx) = self.tx.upgrade() else {
            self.dropped.inc();
            return;
        };
        let Ok(slot) = tx.try_reserve() else {
            self.dropped.inc();
            return;
        };
        // Reserved slots count towards capacity even before formatting.
        self.peak
            .fetch_max(tx.max_capacity() - tx.capacity(), Relaxed);
        let mut event = Event {
            len: 0,
            bytes: [0; 510],
        };
        if writeln!(event, "{args}").is_err() {
            self.dropped.inc();
            return;
        }
        slot.send(event);
    }

    pub fn depth(&self) -> usize {
        self.tx
            .upgrade()
            .map_or(0, |tx| tx.max_capacity() - tx.capacity())
    }

    pub fn peak(&self) -> usize {
        self.peak.load(Relaxed)
    }
}

pub fn active() -> Option<&'static Log> {
    LOG.get().map(Arc::as_ref)
}

pub struct Writer {
    tx: mpsc::Sender<Event>,
    done: oneshot::Receiver<()>,
}

impl Writer {
    pub async fn drain(self, deadline: Instant) {
        drop(self.tx);
        // A blocked OS write cannot be interrupted portably. The detached
        // writer owns no session, so it must never hold up process exit.
        let grace = Instant::now() + Duration::from_millis(200);
        let _ = timeout_at(deadline.min(grace), self.done).await;
    }
}

fn start(
    mut output: impl Write + Send + 'static,
    capacity: usize,
) -> io::Result<(Arc<Log>, Writer)> {
    let (tx, mut rx) = mpsc::channel::<Event>(capacity);
    let (finished, done) = oneshot::channel();
    let log = Arc::new(Log {
        tx: tx.downgrade(),
        attempted: Counter::default(),
        written: Counter::default(),
        dropped: Counter::default(),
        errors: Counter::default(),
        peak: AtomicUsize::default(),
    });
    let stats = log.clone();
    std::thread::Builder::new()
        .name("posql-log".into())
        .spawn(move || {
            while let Some(event) = rx.blocking_recv() {
                let bytes = &event.bytes[..event.len as usize];
                if output.write_all(bytes).and_then(|_| output.flush()).is_ok() {
                    stats.written.inc();
                } else {
                    stats.errors.inc();
                }
            }
            let _ = finished.send(());
        })?;
    Ok((log, Writer { tx, done }))
}

pub fn install() -> io::Result<Writer> {
    let (log, writer) = start(io::stderr(), CAPACITY)?;
    let installed = |_| io::Error::other("log already installed");
    LOG.set(log).map_err(installed)?;
    posql_core::install_event_sink(|args| {
        if let Some(log) = active() {
            log.submit(args);
        }
    })
    .map_err(|_| io::Error::other("event sink already installed"))?;
    Ok(writer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc as sync;

    // Signal the test once a record has left the queue, then wait for a
    // predetermined result. No sleeps or OS pipe sizes enter the assertions.
    struct Controlled {
        received: sync::Sender<Vec<u8>>,
        resume: sync::Receiver<io::Result<()>>,
    }

    impl Write for Controlled {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.received.send(bytes.to_vec()).unwrap();
            self.resume.recv().unwrap()?;
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn log_bounded_under_backpressure_counts_errors_recovers_and_closes() {
        assert_eq!(size_of::<Event>(), 512);
        let (received, lines) = sync::channel();
        let (resume, steps) = sync::channel();
        let (log, writer) = start(
            Controlled {
                received,
                resume: steps,
            },
            2,
        )
        .unwrap();
        let next = || lines.recv_timeout(Duration::from_secs(2)).unwrap();
        log.submit(format_args!("{}", "x".repeat(510))); // no room for newline
        log.submit(format_args!("profile=pg rows=1"));
        assert_eq!(next(), b"profile=pg rows=1\n");
        log.submit(format_args!("second"));
        log.submit(format_args!("third"));
        log.submit(format_args!("full"));
        assert_eq!((log.depth(), log.peak()), (2, 2));
        assert_eq!(log.dropped.get(), 2);
        resume.send(Ok(())).unwrap();
        assert_eq!(next(), b"second\n");
        resume.send(Err(io::ErrorKind::BrokenPipe.into())).unwrap();
        assert_eq!(next(), b"third\n");
        resume.send(Ok(())).unwrap();
        drop(writer.tx);
        writer.done.await.unwrap();
        log.submit(format_args!("closed"));
        assert_eq!(log.depth(), 0);
        assert_eq!(log.attempted.get(), 6);
        assert_eq!(log.dropped.get(), 3);
        assert_eq!(log.written.get(), 2);
        assert_eq!(log.errors.get(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn log_drain_respects_session_deadline_while_stalled() {
        let (received, lines) = sync::channel();
        let (resume, steps) = sync::channel();
        let (log, writer) = start(
            Controlled {
                received,
                resume: steps,
            },
            1,
        )
        .unwrap();
        log.submit(format_args!("draining"));
        lines.recv_timeout(Duration::from_secs(2)).unwrap();
        let deadline = Instant::now() + Duration::from_millis(5);
        writer.drain(deadline).await;
        assert_eq!(Instant::now(), deadline);
        assert_eq!(log.written.get(), 0);
        resume.send(Ok(())).unwrap();
    }
}
