//! One published immutable pair for compilation, execution and readiness.
//! A private retirement channel per generation preserves the *first* deadline
//! even if more reloads arrive before a session's next poll.
use crate::{
    Gateway,
    config::{QuerySurface, read_catalog},
    metrics::Metrics,
};
use posql_core::emit_event;
use posql_postgres::Backend;
use std::{
    io,
    sync::{Arc, RwLock},
    time::Duration,
};
use tokio::{
    sync::watch,
    time::{Instant, sleep_until, timeout},
};

pub struct Generation {
    pub surface: QuerySurface,
    pub backend: Backend,
    retired: watch::Sender<Option<Instant>>,
}

impl Generation {
    fn new(surface: QuerySurface, backend: Backend) -> Self {
        let backend = match &surface {
            QuerySurface::Legacy(profile) => backend.with_sql_profile(*profile),
            QuerySurface::Catalog(snapshot) => backend.with_catalog(snapshot.clone()),
        };
        Self {
            surface,
            backend,
            retired: watch::Sender::new(None),
        }
    }

    fn epoch(&self) -> u64 {
        match &self.surface {
            QuerySurface::Catalog(snapshot) if matches!(snapshot.format(), 2 | 3) => {
                snapshot.epoch()
            }
            _ => 0,
        }
    }

    // The watch read lock orders admission against retire's write lock. No
    // lock or borrowed watch value is held across any await.
    pub fn admits(&self) -> bool {
        self.retired.borrow().is_none()
    }

    pub fn retire(&self, deadline: Instant) {
        self.retired.send_if_modified(|value| {
            if value.is_some() {
                return false;
            }
            *value = Some(deadline);
            true
        });
    }

    pub async fn retired(&self) -> Instant {
        let mut rx = self.retired.subscribe();
        // wait_for also sees a publication that preceded subscribe().
        let deadline = *rx
            .wait_for(Option::is_some)
            .await
            .expect("sender owned by generation");
        deadline.expect("retired")
    }

    // Local replies (e.g. a rejected request) have no PG operation to
    // cancel. They still cannot keep a retired session alive past drain.
    pub async fn local_reply(
        &self,
        send: impl Future<Output = io::Result<()>>,
    ) -> io::Result<bool> {
        tokio::select! {
            biased;
            _ = self.expired() => Ok(false),
            result = timeout(Duration::from_secs(10), send) => {
                result??;
                Ok(true)
            }
        }
    }

    pub async fn expired(&self) {
        sleep_until(self.retired().await).await
    }
}

pub struct Active(RwLock<Arc<Generation>>);

impl Active {
    pub fn new(surface: QuerySurface, backend: Backend) -> Self {
        Self(RwLock::new(Arc::new(Generation::new(surface, backend))))
    }

    pub fn pin(&self) -> Arc<Generation> {
        self.0.read().expect("generation lock").clone()
    }

    pub fn shutdown(&self, deadline: Instant) {
        let current = self.pin();
        // Keep the existing shutdown contract for legacy sessions.
        if current.epoch() != 0 {
            current.retire(deadline);
        }
    }

    pub fn initialize_metrics(&self, metrics: &Metrics) {
        metrics.catalog_epoch.add(self.pin().epoch());
    }

    // Called only from the signal loop after the verification transaction
    // has committed. No asynchronous task can publish on its own.
    pub fn finish(
        &self,
        candidate: Result<Generation, &'static str>,
        drain: Duration,
        metrics: &Metrics,
    ) {
        let status = match candidate {
            Err(reason) => {
                metrics.reload_rejected.inc();
                reason
            }
            Ok(next) => {
                let mut current = self.0.write().expect("generation lock");
                if current.epoch() == next.epoch() {
                    metrics.reload_unchanged.inc();
                    "unchanged"
                } else {
                    current.retire(Instant::now() + drain);
                    *current = Arc::new(next);
                    metrics.catalog_epoch.inc();
                    metrics.reload_published.inc();
                    "published"
                }
            }
        };
        emit_event(format_args!(
            "catalog_reload={status} epoch={}",
            metrics.catalog_epoch.get()
        ));
    }
}

pub struct Reload {
    #[cfg(unix)]
    signal: tokio::signal::unix::Signal,
}

impl Reload {
    // Always install a handler on Unix. With the feature disabled SIGHUP
    // should neither kill the process nor open the configuration file.
    pub fn install() -> io::Result<Self> {
        Ok(Self {
            #[cfg(unix)]
            signal: tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup())?,
        })
    }

    async fn wait(&mut self) {
        #[cfg(unix)]
        if self.signal.recv().await.is_some() {
            return;
        }
        std::future::pending().await
    }

    // One receiver, one candidate and at most one coalesced pending SIGHUP.
    pub async fn next(mut self, gateway: &Gateway) -> (Self, Result<Generation, &'static str>) {
        let result = self.prepare(gateway).await;
        (self, result)
    }

    async fn prepare(&mut self, gateway: &Gateway) -> Result<Generation, &'static str> {
        let Some(path) = gateway.settings.reload_path.clone() else {
            return std::future::pending().await;
        };
        self.wait().await;
        let current = gateway.settings.active.pin();
        let next = tokio::task::spawn_blocking(move || {
            let QuerySurface::Catalog(snapshot) = &current.surface else {
                return Err("disabled");
            };
            let contents = read_catalog(&path).map_err(|_| "file_rejected")?;
            let snapshot = snapshot.reload(&contents).map_err(|_| "mapping_rejected")?;
            Ok(Generation::new(
                QuerySurface::Catalog(Arc::new(snapshot)),
                current.backend.clone(),
            ))
        })
        .await
        .map_err(|_| "loader_failed")??;

        // Reuse the one probe budget. Even an unchanged digest requires
        // a full PG probe. Backend::probe reports success only after COMMIT.
        timeout(Duration::from_secs(5), async {
            let _slot = gateway.probe.acquire().await.map_err(|_| "probe_closed")?;
            next.backend.probe().await.map_err(|_| "probe_rejected")
        })
        .await
        .map_err(|_| "probe_timeout")??;
        Ok(next)
    }
}

#[cfg(test)]
pub fn fixture(surface: QuerySurface) -> Arc<Generation> {
    let mut config = tokio_postgres::Config::new();
    config.host("127.0.0.1");
    Active::new(surface, Backend::new(config, None).unwrap()).pin()
}

#[cfg(test)]
mod tests {
    use super::*;
    use posql_catalog::CatalogSnapshot;

    const LAB: &str = include_str!("../../posql-catalog/src/lab-v2.toml");

    fn candidate(generation: &Generation, document: &str) -> Generation {
        let QuerySurface::Catalog(current) = &generation.surface else {
            unreachable!()
        };
        Generation::new(
            QuerySurface::Catalog(Arc::new(current.reload(document).unwrap())),
            generation.backend.clone(),
        )
    }

    #[tokio::test(start_paused = true)]
    async fn format_three_shutdown_wins_against_a_ready_local_reply_at_deadline() {
        let doc = include_str!("../../posql-catalog/src/lab-v3.toml");
        let catalog = CatalogSnapshot::parse(doc).unwrap();
        assert!(catalog.reload(LAB).is_err());
        let start = fixture(QuerySurface::Catalog(Arc::new(catalog)));
        let active = Active(RwLock::new(start.clone()));
        assert_eq!(start.epoch(), 1);
        let deadline = Instant::now() + Duration::from_secs(2);
        active.shutdown(deadline);
        assert!(!start.admits());
        assert!(start.local_reply(async { Ok(()) }).await.unwrap());
        tokio::time::advance(Duration::from_secs(2)).await;
        active.shutdown(deadline + Duration::from_secs(5));
        assert_eq!(start.retired().await, deadline);
        assert!(!start.local_reply(async { Ok(()) }).await.unwrap());
    }

    #[tokio::test(start_paused = true)]
    async fn rejected_and_noop_keep_sessions_and_each_publication_sets_one_deadline() {
        let start = fixture(QuerySurface::Catalog(Arc::new(
            CatalogSnapshot::parse(LAB).unwrap(),
        )));
        let active = Active(RwLock::new(start.clone()));
        let metrics = Metrics::default();
        active.initialize_metrics(&metrics);
        let drain = Duration::from_secs(2);
        active.finish(Err("probe_rejected"), drain, &metrics);
        active.finish(Ok(candidate(&start, LAB)), drain, &metrics);
        assert!(start.admits() && Arc::ptr_eq(&active.pin(), &start));
        assert_eq!(metrics.catalog_epoch.get(), 1);

        // Construction alone (e.g. a pending PG probe) must not publish.
        let changed = LAB.replace(
            "name = \"Name\"",
            "name = \"Label\", rename_from = \"Name\"",
        );
        let proposed = candidate(&start, &changed);
        assert_eq!(active.pin().epoch(), 1);
        let deadline = Instant::now() + drain;
        active.finish(Ok(proposed), drain, &metrics);
        let second = active.pin();
        assert_eq!(second.epoch(), 2);
        assert!(second.admits() && !start.admits());
        tokio::time::advance(Duration::from_secs(1)).await;
        let changed = changed.replace(
            "name = \"Code\"",
            "name = \"RegionCode\", rename_from = \"Code\"",
        );
        active.finish(Ok(candidate(&second, &changed)), drain, &metrics);
        // Sessions may miss multiple wakeups. A late subscription observes
        // the earliest deadline, even if the newest epoch is already E+2.
        assert_eq!(start.retired().await, deadline);
        assert_eq!(second.retired().await, deadline + Duration::from_secs(1));
        assert_eq!(active.pin().epoch(), 3);
        assert!(active.pin().admits() && !second.admits());
        active.shutdown(Instant::now());
        assert!(!active.pin().admits());
        assert_eq!(start.retired().await, deadline);
        let report = metrics.render(Default::default());
        for expected in [
            "posql_catalog_epoch 3\n",
            "posql_catalog_reload_published_total 2\n",
            "posql_catalog_reload_unchanged_total 1\n",
            "posql_catalog_reload_rejected_total 1\n",
        ] {
            assert!(report.contains(expected), "{expected}");
        }
    }
}
