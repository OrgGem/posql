//! TDS 7.4 uses TLS 1.2 with a fresh ephemeral key exchange on each connection.
//! The backend keeps its own independent trust configuration.
use openssl::{
    pkcs12::Pkcs12,
    pkey::Id,
    ssl::{Ssl, SslAcceptor, SslMethod, SslOptions, SslSessionCacheMode, SslVersion},
};
use std::{io, pin::Pin};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_openssl::SslStream;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CipherSuite {
    RsaAes128Gcm,
    RsaAes256Gcm,
    EcdsaAes128Gcm,
    EcdsaAes256Gcm,
}

const SUITES: [(&str, CipherSuite); 4] = [
    ("ECDHE-RSA-AES128-GCM-SHA256", CipherSuite::RsaAes128Gcm),
    ("ECDHE-RSA-AES256-GCM-SHA384", CipherSuite::RsaAes256Gcm),
    ("ECDHE-ECDSA-AES128-GCM-SHA256", CipherSuite::EcdsaAes128Gcm),
    ("ECDHE-ECDSA-AES256-GCM-SHA384", CipherSuite::EcdsaAes256Gcm),
];

fn negotiated(
    version: Option<SslVersion>,
    name: Option<&str>,
    resumed: bool,
) -> Option<CipherSuite> {
    if resumed || version != Some(SslVersion::TLS1_2) {
        return None;
    }
    SUITES
        .iter()
        .find_map(|&(allowed, suite)| (name == Some(allowed)).then_some(suite))
}

pub struct TlsAcceptor(SslAcceptor);

impl TlsAcceptor {
    pub fn from_pkcs12(bytes: &[u8], password: &str) -> io::Result<Self> {
        let invalid = || io::Error::other("cannot open PKCS#12 server identity");
        if password.contains('\0') {
            return Err(invalid());
        }
        let id = Pkcs12::from_der(bytes)
            .and_then(|pfx| pfx.parse2(password))
            .map_err(|_| invalid())?;
        let key = id.pkey.ok_or_else(invalid)?;
        let cert = id.cert.ok_or_else(invalid)?;
        if !matches!(key.id(), Id::RSA | Id::RSA_PSS | Id::EC) {
            return Err(invalid());
        }
        let policy = |_| io::Error::other("cannot configure TDS TLS 1.2");
        let mut ctx =
            SslAcceptor::mozilla_intermediate_v5(SslMethod::tls_server()).map_err(policy)?;
        ctx.set_min_proto_version(Some(SslVersion::TLS1_2))
            .map_err(policy)?;
        ctx.set_max_proto_version(Some(SslVersion::TLS1_2))
            .map_err(policy)?;
        ctx.set_cipher_list(&SUITES.map(|(name, _)| name).join(":"))
            .map_err(policy)?;
        ctx.set_options(SslOptions::NO_RENEGOTIATION | SslOptions::NO_TICKET);
        ctx.set_session_cache_mode(SslSessionCacheMode::OFF);
        ctx.set_certificate(&cert).map_err(|_| invalid())?;
        ctx.set_private_key(&key).map_err(|_| invalid())?;
        ctx.check_private_key().map_err(|_| invalid())?;
        // PKCS12_parse supplies the extra certificates in reverse chain order,
        // as in native-tls' OpenSSL adapter.
        for issuer in id.ca.into_iter().flatten().rev() {
            ctx.add_extra_chain_cert(issuer).map_err(|_| invalid())?;
        }
        Ok(Self(ctx.build()))
    }

    pub async fn accept<S: AsyncRead + AsyncWrite + Unpin>(
        &self,
        socket: S,
    ) -> io::Result<(SslStream<S>, CipherSuite)> {
        let failed = || io::Error::other("TLS handshake failed");
        let mut stream = Ssl::new(self.0.context())
            .and_then(|ssl| SslStream::new(ssl, socket))
            .map_err(|_| failed())?;
        Pin::new(&mut stream).accept().await.map_err(|_| failed())?;
        let ssl = stream.ssl();
        let suite = negotiated(
            ssl.version2(),
            ssl.current_cipher().map(|cipher| cipher.name()),
            ssl.session_reused(),
        )
        .ok_or_else(failed)?;
        Ok((stream, suite))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_fresh_tls12_suites_can_proceed_to_login() {
        for (name, suite) in SUITES {
            assert!(name.starts_with("ECDHE-"));
            assert_eq!(
                negotiated(Some(SslVersion::TLS1_2), Some(name), false),
                Some(suite)
            );
            assert_eq!(negotiated(Some(SslVersion::TLS1_2), Some(name), true), None);
            assert_eq!(negotiated(None, Some(name), false), None);
            assert_eq!(
                negotiated(Some(SslVersion::TLS1_1), Some(name), false),
                None
            );
        }
        for unknown in [None, Some(""), Some("OTHER")] {
            assert_eq!(negotiated(Some(SslVersion::TLS1_2), unknown, false), None);
        }
    }

    #[test]
    fn missing_identity_is_rejected_without_library_details() {
        let err = TlsAcceptor::from_pkcs12(&[], "example").err().unwrap();
        assert_eq!(err.to_string(), "cannot open PKCS#12 server identity");
    }
}
