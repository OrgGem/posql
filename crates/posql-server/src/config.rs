//! Lab stays local by default. Enabling remote access is an explicit TLS-only profile.
use posql_core::{MAPPING_VERSION, SALES_MAPPING_VERSION, SqlProfile};
use posql_postgres::Backend;
use posql_tds::Login;
use std::{
    env, fs, io,
    net::{Ipv4Addr, SocketAddrV4},
    time::Duration,
};
use tokio_native_tls::{
    TlsAcceptor,
    native_tls::{self, Identity, Protocol},
};
use tokio_postgres::Config;

pub struct Settings {
    pub listen: SocketAddrV4,
    pub health_port: Option<u16>,
    pub max_sessions: usize,
    pub drain: Duration,
    pub auth: Login,
    pub tls: TlsAcceptor,
    pub backend: Backend,
    pub sql_profile: SqlProfile,
}

fn invalid(key: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("missing or invalid {key}"),
    )
}

fn optional(key: &str) -> io::Result<Option<String>> {
    match env::var(key) {
        Ok(value) if !value.is_empty() => Ok(Some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        _ => Err(invalid(key)),
    }
}

fn required(key: &str) -> io::Result<String> {
    optional(key)?.ok_or_else(|| invalid(key))
}

fn number(key: &str) -> io::Result<Option<u16>> {
    optional(key)?
        .map(|s| s.parse().map_err(|_| invalid(key)))
        .transpose()
}

fn secret(key: &str) -> io::Result<String> {
    let file_key = format!("{key}_FILE");
    match (optional(key)?, optional(&file_key)?) {
        (Some(value), None) => Ok(value),
        (None, Some(path)) => {
            let mut value = fs::read_to_string(path).map_err(|_| invalid(&file_key))?;
            if value.ends_with('\n') {
                value.pop();
                if value.ends_with('\r') {
                    value.pop();
                }
            }
            if value.is_empty() || value.contains(['\n', '\r', '\0']) {
                return Err(invalid(&file_key));
            }
            Ok(value)
        }
        _ => Err(io::Error::other(format!(
            "set exactly one of {key} or {file_key}"
        ))),
    }
}

fn validate_profile(
    mode: &str,
    bind: Ipv4Addr,
    host: Option<&str>,
    ca: Option<&str>,
    limit: u16,
    drain: u16,
) -> io::Result<()> {
    if !(1..=16).contains(&limit) {
        return Err(invalid("POSQL_MAX_SESSIONS"));
    }
    if !(1..=300).contains(&drain) {
        return Err(invalid("POSQL_DRAIN_SECONDS"));
    }
    match mode {
        "lab"
            if bind.is_loopback() && host.unwrap_or("127.0.0.1") == "127.0.0.1" && ca.is_none() =>
        {
            Ok(())
        }
        "staging" if host.is_some_and(|s| !s.trim().is_empty()) && ca.is_some() => Ok(()),
        "lab" => Err(io::Error::other(
            "lab requires loopback, PGHOST=127.0.0.1 and no POSQL_PG_CA",
        )),
        "staging" => Err(io::Error::other("staging requires PGHOST and POSQL_PG_CA")),
        _ => Err(invalid("POSQL_MODE")),
    }
}

fn sql_profile(value: Option<&str>) -> io::Result<SqlProfile> {
    match value {
        None | Some(MAPPING_VERSION) => Ok(SqlProfile::CustomersV1),
        Some(SALES_MAPPING_VERSION) => Ok(SqlProfile::SalesV2),
        _ => Err(invalid("POSQL_SQL_PROFILE")),
    }
}

impl Settings {
    pub fn load() -> io::Result<Self> {
        let sql_profile = sql_profile(optional("POSQL_SQL_PROFILE")?.as_deref())?;
        let bind = optional("POSQL_BIND")?.map_or(Ok(Ipv4Addr::LOCALHOST), |s| {
            s.parse().map_err(|_| invalid("POSQL_BIND"))
        })?;
        let host = optional("PGHOST")?;
        let ca = optional("POSQL_PG_CA")?;
        let max = number("POSQL_MAX_SESSIONS")?.unwrap_or(16);
        let drain = number("POSQL_DRAIN_SECONDS")?.unwrap_or(10);
        validate_profile(
            optional("POSQL_MODE")?.as_deref().unwrap_or("lab"),
            bind,
            host.as_deref(),
            ca.as_deref(),
            max,
            drain,
        )?;
        let ca = ca
            .map(|p| fs::read(p).map_err(|_| invalid("POSQL_PG_CA")))
            .transpose()?;
        let mut pg = Config::new();
        let pg_port = number("PGPORT")?.unwrap_or(5432);
        if pg_port == 0 {
            return Err(invalid("PGPORT"));
        }
        pg.host(host.as_deref().unwrap_or("127.0.0.1"))
            .port(pg_port)
            .application_name("posql-poc")
            .dbname(&required("PGDATABASE")?)
            .user(&required("PGUSER")?)
            .password(secret("PGPASSWORD")?)
            .connect_timeout(Duration::from_secs(4));
        let backend = Backend::new(pg, ca.as_deref()).map_err(io::Error::other)?;
        let pfx = fs::read(required("POSQL_PFX")?).map_err(|_| invalid("POSQL_PFX"))?;
        let id = Identity::from_pkcs12(&pfx, &secret("POSQL_PFX_PASSWORD")?)
            .map_err(|_| io::Error::other("cannot open PKCS#12 server identity"))?;
        let tls = native_tls::TlsAcceptor::builder(id)
            .min_protocol_version(Some(Protocol::Tlsv12))
            .max_protocol_version(Some(Protocol::Tlsv12))
            .build()
            .map_err(|_| io::Error::other("cannot configure TLS 1.2"))?;
        Ok(Self {
            listen: SocketAddrV4::new(bind, number("POSQL_PORT")?.unwrap_or(1433)),
            health_port: number("POSQL_HEALTH_PORT")?,
            max_sessions: max.into(),
            drain: Duration::from_secs(drain.into()),
            auth: Login::new(&required("POSQL_USER")?, &secret("POSQL_PASSWORD")?)
                .map_err(io::Error::other)?,
            tls: tls.into(),
            backend: backend.with_sql_profile(sql_profile),
            sql_profile,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_sql_surface_requires_explicit_opt_in() {
        for value in [None, Some("customers-v1")] {
            assert_eq!(sql_profile(value).unwrap(), SqlProfile::CustomersV1);
        }
        assert_eq!(sql_profile(Some("sales-v2")).unwrap(), SqlProfile::SalesV2);
        for bad in ["", "1", "staging", "SALES-V2", "sales-v2 "] {
            assert!(sql_profile(Some(bad)).is_err());
        }
    }

    #[test]
    fn lab_never_exposes_plain_pg_to_remote_endpoints() {
        let local = Ipv4Addr::LOCALHOST;
        assert!(validate_profile("lab", local, None, None, 16, 10).is_ok());
        assert!(validate_profile("lab", Ipv4Addr::UNSPECIFIED, None, None, 16, 10).is_err());
        assert!(validate_profile("lab", local, Some("db"), None, 16, 10).is_err());
        assert!(validate_profile("lab", local, None, Some("ca"), 16, 10).is_err());
    }

    #[test]
    fn staging_needs_verified_pg_and_bounded_capacity() {
        let bind = Ipv4Addr::UNSPECIFIED;
        let valid =
            |mode, host, ca, max, drain| validate_profile(mode, bind, host, ca, max, drain).is_ok();
        assert!(valid("staging", Some("db"), Some("ca"), 1, 3));
        assert!(!valid("staging", None, Some("ca"), 1, 3));
        assert!(!valid("staging", Some("db"), None, 1, 3));
        assert!(!valid("stage", Some("db"), Some("ca"), 1, 3));
        for (max, drain) in [(0, 1), (17, 1), (1, 0), (1, 301)] {
            assert!(!valid("staging", Some("db"), Some("ca"), max, drain));
        }
    }
}
