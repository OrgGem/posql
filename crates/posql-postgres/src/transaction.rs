//! A mapped read starts with one static BEGIN + LOCK batch. The driver
//! transaction builder cannot include the lock in its BEGIN request.
use super::Session;
use std::sync::Arc;
use tokio::task::JoinHandle;
use tokio_postgres::Client;

const FAILED: &str = "PostgreSQL transaction failed";

// A test harness may gate transaction boundaries while a second connection
// observes the exact reader PID. No hooks are compiled into the gateway.
#[cfg(all(test, feature = "catalog-lab"))]
pub(super) type Lifecycle =
    tokio::sync::mpsc::Sender<(&'static str, tokio::sync::oneshot::Sender<()>)>;

#[cfg(all(test, feature = "catalog-lab"))]
async fn checkpoint(probe: &Option<Lifecycle>, event: &'static str) {
    if let Some(probe) = probe {
        tokio::time::timeout(std::time::Duration::from_secs(20), async {
            let (ack, wait) = tokio::sync::oneshot::channel();
            probe
                .send((event, ack))
                .await
                .expect("lifecycle receiver dropped");
            wait.await.expect("lifecycle acknowledgment missing");
        })
        .await
        .expect("transaction checkpoint timeout");
    }
}

#[derive(Default)]
pub(super) enum Cleanup {
    #[default]
    Idle,
    Pending(JoinHandle<bool>),
    Failed,
}

impl Cleanup {
    // Wait by reference. If a second execute is also dropped while waiting,
    // the task is still owned by the session and no new command can start.
    pub async fn wait(&mut self) -> Result<(), &'static str> {
        if let Self::Pending(task) = self {
            *self = if matches!(task.await, Ok(true)) {
                Self::Idle
            } else {
                Self::Failed
            };
        }
        match self {
            Self::Idle => Ok(()),
            _ => Err(FAILED),
        }
    }
}

pub(super) struct ReadTransaction<'a> {
    session: &'a mut Session,
    finished: bool,
}

impl<'a> ReadTransaction<'a> {
    pub fn new(session: &'a mut Session) -> Self {
        debug_assert!(matches!(session.cleanup, Cleanup::Idle));
        Self {
            session,
            finished: false,
        }
    }

    #[cfg(all(test, feature = "catalog-lab"))]
    pub(super) async fn gate(&self, event: &'static str) {
        checkpoint(&self.session.lifecycle, event).await;
    }

    pub fn client(&self) -> &Client {
        &self.session.client
    }

    pub async fn finish<T>(mut self, result: Result<T, &'static str>) -> Result<T, &'static str> {
        let sql = if result.is_ok() { "COMMIT" } else { "ROLLBACK" };
        if self.client().batch_execute(sql).await.is_err() {
            // Drop queues rollback even when commit failed.
            return Err(FAILED);
        }
        self.finished = true;
        #[cfg(all(test, feature = "catalog-lab"))]
        self.gate(sql).await;
        result
    }
}

impl Drop for ReadTransaction<'_> {
    fn drop(&mut self) {
        if !self.finished {
            // Covers cancellation at any await, including BEGIN + LOCK.
            // PG serializes ROLLBACK after any requests already in flight.
            // The independent cancel channel remains usable while it waits.
            let client = Arc::clone(&self.session.client);
            #[cfg(all(test, feature = "catalog-lab"))]
            let probe = self.session.lifecycle.clone();
            let task = self.session.runtime.spawn(async move {
                #[cfg(all(test, feature = "catalog-lab"))]
                checkpoint(&probe, "PENDING").await;
                let ok = client.batch_execute("ROLLBACK").await.is_ok();
                #[cfg(all(test, feature = "catalog-lab"))]
                if ok {
                    checkpoint(&probe, "CLEANED").await;
                }
                ok
            });
            self.session.cleanup = Cleanup::Pending(task);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cleanup_survives_cancelled_wait_and_failure_prevents_reuse() {
        let (release, wait) = tokio::sync::oneshot::channel();
        let mut cleanup = Cleanup::Pending(tokio::spawn(async move { wait.await.unwrap() }));
        assert!(futures_util::poll!(Box::pin(cleanup.wait())).is_pending());
        release.send(true).unwrap();
        assert_eq!(cleanup.wait().await, Ok(()));
        assert!(matches!(cleanup, Cleanup::Idle));

        let mut failed = Cleanup::Pending(tokio::spawn(async { false }));
        assert_eq!(failed.wait().await, Err(FAILED));
        assert_eq!(failed.wait().await, Err(FAILED));
    }
}
