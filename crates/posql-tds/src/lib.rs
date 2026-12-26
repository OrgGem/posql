//! Bounded TDS 7.4 subset for the PoSQL lab client.
mod response;
mod rpc;
mod scalar;
mod tls;
mod transport;
pub use response::{ResponseStats, ResponseWriter, error, login_ack, set_ack};
pub use tls::{CipherSuite, TlsAcceptor};
pub use transport::{Prelogin, Transport, handshake, receive, send};

use subtle::ConstantTimeEq;

/// Internal admission policy distinguishes a structurally valid denial.
/// Both denial cases must produce the same generic response on the wire.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoginStatus {
    Accepted,
    Denied,
    Malformed,
}

pub struct Login {
    user: Vec<u8>,
    password: Vec<u8>,
}

const LOGIN_UNITS: usize = 128;

impl Login {
    pub fn new(user: &str, password: &str) -> Result<Self, &'static str> {
        for value in [user, password] {
            if !(1..=LOGIN_UNITS).contains(&value.encode_utf16().take(LOGIN_UNITS + 1).count()) {
                return Err("LOGIN7 fields require 1 to 128 UTF-16 code units");
            }
        }
        let utf16 = |s: &str| {
            s.encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>()
        };
        // Compare the expected LOGIN7 representation inside TLS only.
        let mut password = utf16(password);
        for b in &mut password {
            *b = b.rotate_left(4) ^ 0xa5;
        }
        Ok(Self {
            user: utf16(user),
            password,
        })
    }

    pub fn accepts(&self, data: &[u8]) -> bool {
        self.check(data) == LoginStatus::Accepted
    }

    pub fn check(&self, data: &[u8]) -> LoginStatus {
        // The fixed TDS 7.4 header precedes variable UTF-16LE fields.
        // SQL authentication only, no user instances or password changes.
        if data.len() < 94
            || data[..4] != (data.len() as u32).to_le_bytes()
            || data[4..8] != [4, 0, 0, 0x74]
            || data[25] & 0x80 != 0
            || data[27] & 0x05 != 0
            || data[80..82] != [0, 0]
            || data[88..90] != [0, 0]
        {
            return LoginStatus::Malformed;
        }
        let mut next = 94;
        let mut field = |index: usize| {
            let word = |i| u16::from_le_bytes([data[i], data[i + 1]]) as usize;
            let offset = word(index);
            let units = word(index + 2);
            if offset < next || !(1..=LOGIN_UNITS).contains(&units) {
                return None;
            }
            next = offset + units * 2;
            data.get(offset..next)
        };
        let (Some(user), Some(password), Some(database)) = (field(40), field(44), field(68)) else {
            return LoginStatus::Malformed;
        };
        let credentials = user.ct_eq(&self.user) & password.ct_eq(&self.password);
        if bool::from(credentials) && database == b"S\0a\0l\0e\0s\0" {
            LoginStatus::Accepted
        } else {
            LoginStatus::Denied
        }
    }
}

pub struct Request<T = Option<i32>> {
    pub sql: String,
    pub params: Vec<(String, T)>,
    pub rpc: bool,
}

pub fn decode(kind: u8, data: &[u8]) -> Result<Request, &'static str> {
    decode_message(kind, data, rpc::decode)
}

/// The catalog profile also admits Tedious' named sp_executesql envelope.
/// The SQL and all arguments still have to pass the catalog compiler.
pub fn decode_catalog(kind: u8, data: &[u8]) -> Result<Request, &'static str> {
    decode_message(kind, data, rpc::decode_catalog)
}

/// Only for catalog format 2. Legacy profiles stay on the int-only path.
pub fn decode_catalog_typed(
    kind: u8,
    data: &[u8],
) -> Result<Request<posql_core::BindValue>, &'static str> {
    decode_message(kind, data, rpc::decode_catalog_typed)
}

/// Format 3 extends both the declaration grammar and value codecs. Callers
/// choose this decoder only for the catalog pinned when the session opened.
pub fn decode_catalog_v3(
    kind: u8,
    data: &[u8],
) -> Result<Request<posql_core::BindValue>, &'static str> {
    decode_message(kind, data, rpc::decode_catalog_v3)
}

/// Exact default preamble emitted by Tedious 18.6.1. The server checks that
/// this is the first SQLBatch on a catalog connection. These settings match
/// that profile's fixed read semantics, including READ COMMITTED on PostgreSQL.
/// Do not recognize individual SETs, alternate values, or extra statements.
pub fn is_catalog_init(sql: &str) -> bool {
    sql.lines().eq([
        "set ansi_nulls on",
        "set ansi_null_dflt_on on",
        "set ansi_padding on",
        "set ansi_warnings on",
        "set arithabort on",
        "set concat_null_yields_null on",
        "set datefirst 7",
        "set dateformat mdy",
        "set implicit_transactions off",
        "set language us_english",
        "set numeric_roundabort off",
        "set quoted_identifier on",
        "set textsize 2147483647",
        "set transaction isolation level read committed",
        "set xact_abort off",
    ])
}

fn decode_message<T>(
    kind: u8,
    data: &[u8],
    decode_rpc: impl FnOnce(&[u8]) -> Result<rpc::Rpc<T>, &'static str>,
) -> Result<Request<T>, &'static str> {
    // ALL_HEADERS with a single transaction descriptor, no transaction,
    // one outstanding request. Do not silently ignore other session state.
    const HEADERS: [u8; 22] = [
        22, 0, 0, 0, 18, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0,
    ];
    let body = data
        .strip_prefix(&HEADERS)
        .ok_or("unsupported ALL_HEADERS")?;
    let (sql, params) = match kind {
        1 if body.len().is_multiple_of(2) => {
            let units = body
                .chunks_exact(2)
                .map(|x| u16::from_le_bytes([x[0], x[1]]));
            let sql = char::decode_utf16(units)
                .collect::<Result<String, _>>()
                .map_err(|_| "invalid UTF16")?;
            (sql, Vec::new())
        }
        3 => decode_rpc(body)?,
        _ => return Err("unsupported request"),
    };
    Ok(Request {
        sql,
        params,
        rpc: kind == 3,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_complete_tedious_default_batch_is_catalog_initialization() {
        let batch = "set ansi_nulls on\nset ansi_null_dflt_on on\nset ansi_padding on\n\
                     set ansi_warnings on\nset arithabort on\nset concat_null_yields_null on\n\
                     set datefirst 7\nset dateformat mdy\nset implicit_transactions off\n\
                     set language us_english\nset numeric_roundabort off\nset quoted_identifier on\n\
                     set textsize 2147483647\nset transaction isolation level read committed\n\
                     set xact_abort off";
        assert!(is_catalog_init(batch));
        for invalid in [
            batch.replace("implicit_transactions off", "implicit_transactions on"),
            batch.replace("ansi_nulls on", "ansi_nulls off"),
            batch.replace("read committed", "serializable"),
            batch.replace("set datefirst 7\n", ""),
            batch.replace("set datefirst 7", "set datefirst 7\nset datefirst 7"),
            format!("{batch}\nSELECT 1"),
            format!("{batch}; SET NOCOUNT ON"),
            "set ansi_nulls on".to_owned(),
        ] {
            assert!(!is_catalog_init(&invalid));
        }
    }

    #[test]
    fn tedious_exec_sql_uses_the_catalog_decoder_and_validates_all_headers() {
        // Tedious 18.6.1 execSql('SELECT @id') with @id int 42. Includes
        // ALL_HEADERS, ProcID 10 and exact NVARCHAR byte lengths.
        let wire = b"\x16\0\0\0\x12\0\0\0\x02\0\0\0\0\0\0\0\0\0\x01\0\0\0\
                     \xff\xff\x0a\0\0\0\
                     \x0a@\0s\0t\0a\0t\0e\0m\0e\0n\0t\0\0\
                     \xe7\x14\0\0\0\0\0\0\x14\0S\0E\0L\0E\0C\0T\0 \0@\0i\0d\0\
                     \x07@\0p\0a\0r\0a\0m\0s\0\0\
                     \xe7\x0e\0\0\0\0\0\0\x0e\0@\0i\0d\0 \0i\0n\0t\0\
                     \x03@\0i\0d\0\0\x26\x04\x04\x2a\0\0\0";
        let request = decode_catalog(3, wire).unwrap();
        assert!(request.rpc);
        assert_eq!(request.sql, "SELECT @id");
        assert_eq!(request.params, [("@id".into(), Some(42))]);
        assert!(decode(3, wire).is_err());
        for index in [0, 10, 18, 26, 49, 95, wire.len() - 8, wire.len() - 6] {
            let mut invalid = *wire;
            invalid[index] ^= 1;
            assert!(decode_catalog(3, &invalid).is_err(), "offset {index}");
        }
    }

    #[test]
    fn configured_login_must_fit_on_the_wire() {
        let full = "🌏".repeat(64);
        let excess = format!("{full}a");
        assert!(Login::new(&full, &full).is_ok());
        for invalid in ["", &excess] {
            assert!(Login::new(invalid, "test").is_err());
            assert!(Login::new("test", invalid).is_err());
        }
    }

    #[test]
    fn sql_login_checks_authentication_and_nonoverlapping_fields() {
        let login = Login::new("demo", "test").unwrap();
        let mut packet = vec![0u8; 94];
        packet[4..8].copy_from_slice(&[4, 0, 0, 0x74]);
        for (field, bytes) in [
            (40, login.user.as_slice()),
            (44, login.password.as_slice()),
            (68, b"S\0a\0l\0e\0s\0"),
        ] {
            let offset = packet.len() as u16;
            packet[field..field + 2].copy_from_slice(&offset.to_le_bytes());
            packet[field + 2..field + 4].copy_from_slice(&((bytes.len() / 2) as u16).to_le_bytes());
            packet.extend_from_slice(bytes);
        }
        let size = packet.len() as u32;
        packet[..4].copy_from_slice(&size.to_le_bytes());
        assert!(login.accepts(&packet));
        for (index, value) in [
            (25, 0x80),
            (27, 1),
            (27, 4),
            (42, 129),
            (44, 94),
            (80, 1),
            (88, 1),
            (102, 0),
            (110, 0),
        ] {
            let mut invalid = packet.clone();
            invalid[index] = value;
            assert!(!login.accepts(&invalid));
            let expected = if index >= 94 {
                LoginStatus::Denied
            } else {
                LoginStatus::Malformed
            };
            assert_eq!(login.check(&invalid), expected);
        }
    }

    #[test]
    fn reject_unsupported_headers_and_truncated_login() {
        assert!(decode(1, &[0; 22]).is_err());
        let login = Login::new("demo", "test").unwrap();
        for n in 0..94 {
            assert!(!login.accepts(&vec![0; n]));
        }
    }
}
