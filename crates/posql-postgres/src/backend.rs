//! Database transport policy shared by queries, health checks and cancellation.

use posql_catalog::CatalogSnapshot;
use posql_core::SqlProfile;
use postgres_native_tls::MakeTlsConnector;
use std::sync::Arc;
use tokio::task::JoinHandle;
use tokio_native_tls::native_tls::{Certificate, Protocol, TlsConnector};
use tokio_postgres::{
    Client, Config, NoTls, Socket,
    config::{Host, SslMode},
    tls::MakeTlsConnect,
};

use crate::Session;

#[derive(Clone)]
pub struct Backend {
    config: Config,
    pub(crate) tls: Option<MakeTlsConnector>,
    pub(crate) sql_profile: SqlProfile,
    pub(crate) catalog: Option<Arc<CatalogSnapshot>>,
}

impl Backend {
    /// A missing CA is only valid for a single, literal loopback lab backend.
    /// Once a CA is supplied, SSL refusal must fail even for a local server.
    pub fn new(mut config: Config, ca_pem: Option<&[u8]>) -> Result<Self, &'static str> {
        let [Host::Tcp(host)] = config.get_hosts() else {
            return Err("PostgreSQL requires one TCP host");
        };
        if host.trim().is_empty() || host.contains('\0') || !config.get_hostaddrs().is_empty() {
            return Err("Invalid PostgreSQL host or hostaddr override");
        }

        let tls = match ca_pem {
            Some(pem) => {
                let connector = trusted_roots(pem)?;
                config.ssl_mode(SslMode::Require);
                Some(connector)
            }
            None if host == "127.0.0.1" && config.get_ssl_mode() != SslMode::Require => {
                config.ssl_mode(SslMode::Disable);
                None
            }
            None => return Err("PostgreSQL requires a trusted CA"),
        };
        Ok(Self {
            config,
            tls,
            sql_profile: SqlProfile::CustomersV1,
            catalog: None,
        })
    }

    pub fn with_sql_profile(mut self, profile: SqlProfile) -> Self {
        self.sql_profile = profile;
        self.catalog = None;
        self
    }

    /// Pin this immutable mapping for the lifetime of each new PG connection.
    /// A configured catalog replaces, rather than extends, the legacy profiles.
    pub fn with_catalog(mut self, catalog: Arc<CatalogSnapshot>) -> Self {
        self.catalog = Some(catalog);
        self
    }

    /// Use the same credentials, transport, read-only transaction and catalog
    /// validation as a regular session. The caller limits frequency and duration.
    pub async fn probe(&self) -> Result<(), &'static str> {
        let mut probe = self.clone();
        probe.config.application_name("posql-probe");
        let mut session = Session::connect(&probe).await?;
        if let Some(snapshot) = self.catalog.as_deref() {
            return crate::catalog::probe(&mut session, snapshot).await;
        }
        let (tx, _) = session
            .checked_tables(None, &mut None, &mut crate::profile::Profile::default())
            .await?;
        let result = tx
            .client()
            .query_one("SELECT 1", &[])
            .await
            .and_then(|row| row.try_get::<_, i32>(0));
        tx.finish(match result {
            Ok(1) => Ok(()),
            _ => Err("PostgreSQL probe failed"),
        })
        .await
    }

    pub(crate) async fn open(&self) -> Result<(Client, JoinHandle<()>), &'static str> {
        let require_utf8 = self.catalog.as_ref().is_some_and(|s| s.format() >= 2);
        match &self.tls {
            Some(tls) => open(&self.config, tls.clone(), require_utf8).await,
            None => open(&self.config, NoTls, require_utf8).await,
        }
    }
}

fn trusted_roots(pem: &[u8]) -> Result<MakeTlsConnector, &'static str> {
    let roots = Certificate::stack_from_pem(pem).map_err(|_| "Invalid PostgreSQL CA")?;
    if roots.is_empty() {
        return Err("Empty PostgreSQL CA");
    }
    let mut builder = TlsConnector::builder();
    builder
        .disable_built_in_roots(true)
        .min_protocol_version(Some(Protocol::Tlsv12));
    for root in roots {
        builder.add_root_certificate(root);
    }
    builder
        .build()
        .map(MakeTlsConnector::new)
        .map_err(|_| "Cannot initialize PostgreSQL TLS")
}

async fn open<T: MakeTlsConnect<Socket>>(
    config: &Config,
    tls: T,
    require_utf8: bool,
) -> Result<(Client, JoinHandle<()>), &'static str>
where
    T::Stream: Send + 'static,
{
    let (client, connection) = config
        .connect(tls)
        .await
        .map_err(|_| "PostgreSQL connection failed")?;
    // Database encoding cannot change during a session. Check the startup
    // ParameterStatus once on every connection (including health probes),
    // before it can execute a query. Missing evidence also fails closed.
    if require_utf8 && connection.parameter("server_encoding") != Some("UTF8") {
        return Err("PostgreSQL catalog requires UTF8");
    }
    let driver = tokio::spawn(async move {
        // Failures surface via Client. Do not forward raw PostgreSQL errors.
        let _ = connection.await;
    });
    Ok((client, driver))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configured(host: &str) -> Config {
        let mut config = Config::new();
        config.host(host);
        config
    }

    #[test]
    fn plaintext_requires_a_single_literal_lab_endpoint() {
        let lab = Backend::new(configured("127.0.0.1"), None).unwrap();
        assert_eq!(lab.config.get_ssl_mode(), SslMode::Disable);
        assert!(lab.tls.is_none());
        for host in ["", "localhost", "::1", "db.example.org", "/tmp"] {
            assert!(Backend::new(configured(host), None).is_err());
        }
        let mut multi = configured("127.0.0.1");
        multi.host("db.example.org");
        assert!(Backend::new(multi, None).is_err());
        let mut redirect = configured("127.0.0.1");
        redirect.hostaddr([192, 0, 2, 1].into());
        assert!(Backend::new(redirect, None).is_err());
    }

    #[test]
    fn missing_or_broken_tls_roots_never_fall_back() {
        let mut required = configured("127.0.0.1");
        required.ssl_mode(SslMode::Require);
        assert!(Backend::new(required, None).is_err());
        for pem in [b"".as_slice(), b"not a certificate"] {
            assert!(Backend::new(configured("127.0.0.1"), Some(pem)).is_err());
        }
    }
}
