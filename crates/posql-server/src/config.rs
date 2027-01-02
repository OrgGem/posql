//! Lab stays local by default. Enabling remote access is an explicit TLS-only profile.
use crate::reload::Active;
use posql_catalog::CatalogSnapshot;
use posql_core::{CATALOG_MAPPING_VERSION, MAPPING_VERSION, SALES_MAPPING_VERSION, SqlProfile};
use posql_postgres::Backend;
use posql_tds::{Login, TlsAcceptor};
use std::{
    env, fs,
    io::{self, Read},
    net::{Ipv4Addr, SocketAddrV4},
    sync::Arc,
    time::Duration,
};
use tokio_postgres::Config;

pub struct Settings {
    pub listen: SocketAddrV4,
    pub health_port: Option<u16>,
    pub limits: Limits,
    pub auth: Login,
    pub tls: TlsAcceptor,
    pub active: Active,
    pub reload_path: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub sessions: usize,
    pub preauth: usize,
    pub per_ip: usize,
    pub prelogin: Duration,
    pub failure_limit: u16,
    pub cooldown: Duration,
    pub drain: Duration,
}

impl Limits {
    pub fn load(read: impl Fn(&str) -> io::Result<Option<String>>) -> io::Result<Self> {
        let bounded = |key: &str, default: u16, upper: u16| -> io::Result<u16> {
            let Some(value) = read(key)? else {
                return Ok(default);
            };
            if !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid(key));
            }
            let n = value.parse().map_err(|_| invalid(key))?;
            if !(1..=upper).contains(&n) {
                return Err(invalid(key));
            }
            Ok(n)
        };
        let preauth = bounded("POSQL_MAX_PREAUTH", 32, 128)?;
        Ok(Self {
            sessions: bounded("POSQL_MAX_SESSIONS", 16, 16)?.into(),
            preauth: preauth.into(),
            per_ip: bounded("POSQL_MAX_PREAUTH_PER_IP", preauth.min(16), preauth)?.into(),
            prelogin: Duration::from_secs(bounded("POSQL_PRELOGIN_SECONDS", 3, 9)?.into()),
            failure_limit: bounded("POSQL_LOGIN_FAILURE_LIMIT", 5, 100)?,
            cooldown: Duration::from_secs(bounded("POSQL_LOGIN_COOLDOWN_SECONDS", 30, 300)?.into()),
            drain: Duration::from_secs(bounded("POSQL_DRAIN_SECONDS", 10, 300)?.into()),
        })
    }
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
) -> io::Result<()> {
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

#[derive(Clone)]
pub enum QuerySurface {
    Legacy(SqlProfile),
    Catalog(Arc<CatalogSnapshot>),
}

pub fn read_catalog(path: &str) -> io::Result<String> {
    let invalid_file = || invalid("POSQL_CATALOG_FILE");
    let limit = posql_catalog::MAX_BYTES as u64;
    // Reject devices and pipes before opening, then recheck the open file.
    // Read a bounded extra byte in case it grows after the metadata check.
    if !fs::metadata(path).map_err(|_| invalid_file())?.is_file() {
        return Err(invalid_file());
    }
    let file = fs::File::open(path).map_err(|_| invalid_file())?;
    let metadata = file.metadata().map_err(|_| invalid_file())?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(invalid_file());
    }
    let mut contents = String::new();
    file.take(limit + 1)
        .read_to_string(&mut contents)
        .map_err(|_| invalid_file())?;
    if contents.len() > posql_catalog::MAX_BYTES {
        return Err(invalid_file());
    }
    Ok(contents)
}

fn reload_enabled(value: Option<&str>, surface: &QuerySurface) -> io::Result<bool> {
    match value {
        None | Some("0") => Ok(false),
        Some("1") if cfg!(unix) && surface.uses_typed_binds() => Ok(true),
        _ => Err(invalid("POSQL_CATALOG_RELOAD")),
    }
}

impl QuerySurface {
    pub fn uses_typed_binds(&self) -> bool {
        matches!(self, Self::Catalog(snapshot) if matches!(snapshot.format(), 2..=10))
    }

    fn load(profile: Option<&str>, path: Option<&str>) -> io::Result<Self> {
        match (profile, path) {
            (Some(CATALOG_MAPPING_VERSION), Some(path)) => {
                let contents = read_catalog(path)?;
                let catalog = CatalogSnapshot::parse(&contents).map_err(io::Error::other)?;
                Ok(Self::Catalog(Arc::new(catalog)))
            }
            (Some(CATALOG_MAPPING_VERSION), None) | (_, Some(_)) => {
                Err(invalid("POSQL_CATALOG_FILE"))
            }
            (_, None) => sql_profile(profile).map(Self::Legacy),
        }
    }
}

impl Settings {
    pub fn load() -> io::Result<Self> {
        let path = optional("POSQL_CATALOG_FILE")?;
        let surface =
            QuerySurface::load(optional("POSQL_SQL_PROFILE")?.as_deref(), path.as_deref())?;
        let reload_path = if reload_enabled(optional("POSQL_CATALOG_RELOAD")?.as_deref(), &surface)?
        {
            path
        } else {
            None
        };
        let bind = optional("POSQL_BIND")?.map_or(Ok(Ipv4Addr::LOCALHOST), |s| {
            s.parse().map_err(|_| invalid("POSQL_BIND"))
        })?;
        let host = optional("PGHOST")?;
        let ca = optional("POSQL_PG_CA")?;
        let limits = Limits::load(optional)?;
        validate_profile(
            optional("POSQL_MODE")?.as_deref().unwrap_or("lab"),
            bind,
            host.as_deref(),
            ca.as_deref(),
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
        let tls = TlsAcceptor::from_pkcs12(&pfx, &secret("POSQL_PFX_PASSWORD")?)?;
        Ok(Self {
            listen: SocketAddrV4::new(bind, number("POSQL_PORT")?.unwrap_or(1433)),
            health_port: number("POSQL_HEALTH_PORT")?,
            limits,
            auth: Login::new(&required("POSQL_USER")?, &secret("POSQL_PASSWORD")?)
                .map_err(io::Error::other)?,
            tls,
            active: Active::new(surface, backend),
            reload_path,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_is_opt_in_for_versioned_catalogs_on_unix() {
        let profile = Some(CATALOG_MAPPING_VERSION);
        let v1 = QuerySurface::load(profile, Some("../posql-catalog/src/lab.toml")).unwrap();
        let v2 = QuerySurface::load(profile, Some("../posql-catalog/src/lab-v2.toml")).unwrap();
        for old in [v1, QuerySurface::Legacy(SqlProfile::SalesV2)] {
            assert!(reload_enabled(Some("1"), &old).is_err());
            assert!(!reload_enabled(None, &old).unwrap());
        }
        let v3 = QuerySurface::load(profile, Some("../posql-catalog/src/lab-v3.toml")).unwrap();
        let v4 = QuerySurface::load(profile, Some("../posql-catalog/src/lab-v4.toml")).unwrap();
        let v5 = QuerySurface::load(profile, Some("../posql-catalog/src/lab-v5.toml")).unwrap();
        let v6 = QuerySurface::load(profile, Some("../posql-catalog/src/lab-v6.toml")).unwrap();
        let v7 = QuerySurface::load(profile, Some("../posql-catalog/src/lab-v7.toml")).unwrap();
        let v8 = QuerySurface::load(profile, Some("../posql-catalog/src/lab-v8.toml")).unwrap();
        let v9 = QuerySurface::load(profile, Some("../posql-catalog/src/lab-v9.toml")).unwrap();
        let v10 = QuerySurface::load(profile, Some("../posql-catalog/src/lab-v10.toml")).unwrap();
        for current in [v2, v3, v4, v5, v6, v7, v8, v9, v10] {
            assert!(current.uses_typed_binds());
            assert_eq!(reload_enabled(Some("1"), &current).is_ok(), cfg!(unix));
            assert!(!reload_enabled(None, &current).unwrap());
            assert!(!reload_enabled(Some("0"), &current).unwrap());
            assert!(reload_enabled(Some("yes"), &current).is_err());
        }
        assert!(read_catalog(".").is_err());
    }

    #[test]
    fn admission_limits_are_checked_before_binding() {
        let read = |key: &str, value: &str| {
            Limits::load(|name| Ok((name == key).then(|| value.to_owned())))
        };
        assert_eq!(
            Limits::load(|_| Ok(None)).unwrap(),
            Limits {
                sessions: 16,
                preauth: 32,
                per_ip: 16,
                prelogin: Duration::from_secs(3),
                failure_limit: 5,
                cooldown: Duration::from_secs(30),
                drain: Duration::from_secs(10),
            }
        );
        assert_eq!(read("POSQL_MAX_PREAUTH", "2").unwrap().per_ip, 2);
        for (key, upper) in [
            ("POSQL_MAX_SESSIONS", 16),
            ("POSQL_MAX_PREAUTH", 128),
            ("POSQL_MAX_PREAUTH_PER_IP", 32),
            ("POSQL_PRELOGIN_SECONDS", 9),
            ("POSQL_LOGIN_FAILURE_LIMIT", 100),
            ("POSQL_LOGIN_COOLDOWN_SECONDS", 300),
            ("POSQL_DRAIN_SECONDS", 300),
        ] {
            assert!(read(key, "1").is_ok());
            assert!(read(key, &upper.to_string()).is_ok());
            for bad in [
                "",
                "+1",
                "-1",
                "0",
                "1 ",
                "0.1",
                "65536",
                "secret",
                &(upper + 1).to_string(),
            ] {
                let err = read(key, bad).unwrap_err();
                assert_eq!(err.to_string(), format!("missing or invalid {key}"));
            }
        }
    }

    #[test]
    fn catalog_configuration_is_explicit_and_never_falls_back() {
        let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/../posql-catalog/src/lab.toml");
        assert!(QuerySurface::load(None, Some(fixture)).is_err());
        assert!(QuerySurface::load(Some("sales-v2"), Some(fixture)).is_err());
        assert!(QuerySurface::load(Some("catalog-v1"), None).is_err());
        assert!(QuerySurface::load(Some("catalog-v1"), Some("Cargo.toml")).is_err());
        assert!(matches!(
            QuerySurface::load(Some("catalog-v1"), Some(fixture)),
            Ok(QuerySurface::Catalog(_))
        ));
    }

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
        assert!(validate_profile("lab", local, None, None).is_ok());
        assert!(validate_profile("lab", Ipv4Addr::UNSPECIFIED, None, None).is_err());
        assert!(validate_profile("lab", local, Some("db"), None).is_err());
        assert!(validate_profile("lab", local, None, Some("ca")).is_err());
    }

    #[test]
    fn staging_needs_verified_pg() {
        let bind = Ipv4Addr::UNSPECIFIED;
        let valid = |mode, host, ca| validate_profile(mode, bind, host, ca).is_ok();
        assert!(valid("staging", Some("db"), Some("ca")));
        assert!(!valid("staging", None, Some("ca")));
        assert!(!valid("staging", Some("db"), None));
        assert!(!valid("stage", Some("db"), Some("ca")));
    }
}
