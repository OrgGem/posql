//! Bounded TDS 7.4 subset for the PoSQL lab client.
mod response;
mod rpc;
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

pub struct Request {
    pub sql: String,
    pub params: Vec<(String, Option<i32>)>,
    pub rpc: bool,
}

pub fn decode(kind: u8, data: &[u8]) -> Result<Request, &'static str> {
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
        3 => rpc::decode(body)?,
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
