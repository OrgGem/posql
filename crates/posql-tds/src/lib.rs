//! Bounded TDS 7.4 subset for the PoSQL lab client.
mod response;
mod rpc;
mod transport;
pub use response::{ResponseWriter, error, login_ack};
pub use transport::{Transport, handshake, receive, send};

use subtle::ConstantTimeEq;

pub struct Login {
    user: Vec<u8>,
    password: Vec<u8>,
}

impl Login {
    pub fn new(user: &str, password: &str) -> Self {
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
        Self {
            user: utf16(user),
            password,
        }
    }

    pub fn accepts(&self, data: &[u8]) -> bool {
        if data.len() < 94
            || data[..4] != (data.len() as u32).to_le_bytes()
            || data[4..8] != [4, 0, 0, 0x74]
            || data[25] & 0x80 != 0
            || data[27] & 1 != 0
        {
            return false;
        }
        let field = |index: usize| {
            let word = |i| u16::from_le_bytes([data[i], data[i + 1]]) as usize;
            let offset = word(index);
            if offset < 94 {
                return None;
            }
            data.get(offset..offset + word(index + 2) * 2)
        };
        matches!(field(40),Some(u) if u==self.user)
            && matches!(field(44),Some(p) if bool::from(p.ct_eq(&self.password)))
            && matches!(field(68),Some(db) if db==b"S\0a\0l\0e\0s\0")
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
    fn reject_unsupported_headers_and_truncated_login() {
        assert!(decode(1, &[0; 22]).is_err());
        let login = Login::new("demo", "test");
        for n in 0..94 {
            assert!(!login.accepts(&vec![0; n]));
        }
    }
}
