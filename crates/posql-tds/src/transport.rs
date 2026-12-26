//! TDS 7.4 wraps TLS *handshake* bytes inside TDS. After acceptance,
//! the nesting reverses: TLS carries ordinary TDS packets.
use crate::{CipherSuite, TlsAcceptor};
use std::{
    io::{self, Error, ErrorKind},
    pin::Pin,
    task::{Context, Poll, ready},
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio_openssl::SslStream;

pub(super) const HEADER: usize = 8;
pub(super) const PACKET: usize = 4096;
const RESPONSE: u8 = 4;
const PRELOGIN: u8 = 0x12;
const MAX_REQUEST: usize = 128 * 1024;
const MAX_HANDSHAKE: usize = 64 * 1024;

fn invalid() -> Error {
    Error::new(ErrorKind::InvalidData, "invalid TDS framing")
}

pub(super) fn header(len: usize, seq: u8, last: bool) -> [u8; HEADER] {
    packet_header(RESPONSE, len, seq, last)
}

fn packet_header(kind: u8, len: usize, seq: u8, last: bool) -> [u8; HEADER] {
    let [hi, lo] = ((len + HEADER) as u16).to_be_bytes();
    [kind, u8::from(last), hi, lo, 0, 0, seq, 0]
}

pub async fn send(stream: &mut (impl AsyncWrite + Unpin), data: &[u8]) -> io::Result<()> {
    let chunks = data.chunks(PACKET - HEADER);
    let count = chunks.len();
    let mut packet = Vec::with_capacity(PACKET);
    for (idx, chunk) in chunks.enumerate() {
        packet.clear();
        packet.extend(header(chunk.len(), (idx + 1) as u8, idx + 1 == count));
        packet.extend(chunk);
        stream.write_all(&packet).await?;
    }
    stream.flush().await
}

pub async fn receive(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<(u8, Vec<u8>)> {
    let mut data = Vec::new();
    let mut kind = None;
    for _ in 0..256 {
        let mut h = [0; HEADER];
        stream.read_exact(&mut h).await?;
        let len = u16::from_be_bytes([h[2], h[3]]) as usize;
        // SqlClient uses 0x04 (ST_BATCH) for non-final fragments.
        // Reject RESETCONNECTION, IGNORE and unsupported packet flags.
        if !(HEADER..=PACKET).contains(&len)
            || (h[0] == 6 && len != HEADER)
            || (len == HEADER && h[1] != 1)
            || !matches!(h[1], 0 | 1 | 4)
            || *kind.get_or_insert(h[0]) != h[0]
        {
            return Err(invalid());
        }
        let start = data.len();
        let end = start + len - HEADER;
        if end > MAX_REQUEST {
            return Err(invalid());
        }
        data.resize(end, 0);
        stream.read_exact(&mut data[start..]).await?;
        if h[1] == 1 {
            return Ok((h[0], data));
        }
    }
    Err(invalid())
}

pub struct Transport<S> {
    inner: S,
    handshake: bool,
    header: [u8; HEADER],
    filled: usize,
    remaining: usize,
    handshake_budget: usize,
    output: Vec<u8>,
    sent: usize,
}

impl<S> Transport<S> {
    fn new(inner: S) -> Self {
        Self {
            inner,
            handshake: true,
            header: [0; HEADER],
            filled: 0,
            remaining: 0,
            handshake_budget: MAX_HANDSHAKE,
            output: vec![],
            sent: 0,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Transport<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        out: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if !this.handshake {
            return Pin::new(&mut this.inner).poll_read(cx, out);
        }
        if out.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        if this.remaining == 0 {
            while this.filled < HEADER {
                let mut buf = ReadBuf::new(&mut this.header[this.filled..]);
                ready!(Pin::new(&mut this.inner).poll_read(cx, &mut buf))?;
                if buf.filled().is_empty() {
                    return Poll::Ready(Err(ErrorKind::UnexpectedEof.into()));
                }
                this.filled += buf.filled().len();
            }
            let len = u16::from_be_bytes([this.header[2], this.header[3]]) as usize;
            if this.header[0] != PRELOGIN
                || !matches!(this.header[1], 0 | 1 | 4)
                || !(HEADER + 1..=PACKET).contains(&len)
                || len > this.handshake_budget
            {
                return Poll::Ready(Err(invalid()));
            }
            this.handshake_budget -= len;
            this.remaining = len - HEADER;
            this.filled = 0;
        }
        let mut buf = ReadBuf::new(out.initialize_unfilled_to(out.remaining().min(this.remaining)));
        ready!(Pin::new(&mut this.inner).poll_read(cx, &mut buf))?;
        let n = buf.filled().len();
        if n == 0 {
            return Poll::Ready(Err(ErrorKind::UnexpectedEof.into()));
        }
        this.remaining -= n;
        out.advance(n);
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Transport<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if !this.handshake {
            return Pin::new(&mut this.inner).poll_write(cx, data);
        }
        if this.output.is_empty() {
            let chunks = data.chunks(PACKET - HEADER);
            let count = chunks.len();
            for (i, bytes) in chunks.enumerate() {
                // TDS 7.4 wraps TLS records in PRELOGIN, unlike the initial options reply.
                this.output.extend(packet_header(
                    PRELOGIN,
                    bytes.len(),
                    (i + 1) as u8,
                    i + 1 == count,
                ));
                this.output.extend(bytes);
            }
        }
        while this.sent < this.output.len() {
            let n = ready!(Pin::new(&mut this.inner).poll_write(cx, &this.output[this.sent..]))?;
            if n == 0 {
                return Poll::Ready(Err(ErrorKind::WriteZero.into()));
            }
            this.sent += n;
        }
        this.sent = 0;
        this.output.clear();
        Poll::Ready(Ok(data.len()))
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_flush(cx)
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_shutdown(cx)
    }
}

// VERSION, ENCRYPTION=ON, MARS=OFF and terminator, followed by option values.
const PRELOGIN_REPLY: &[u8] = &[
    0, 0, 16, 0, 6, 1, 0, 22, 0, 1, 4, 0, 23, 0, 1, 0xff, 15, 0, 0, 1, 0, 0, 1, 0,
];

fn check_prelogin(data: &[u8]) -> io::Result<()> {
    // PRELOGIN starts with VERSION and a directory of distinct options.
    // No option payload may overlap the directory or point outside the frame.
    if data.first() != Some(&0) {
        return Err(invalid());
    }
    let mut first_data = data.len();
    let mut seen = [false; 256];
    let mut pos = 0;
    while let Some(&token) = data.get(pos) {
        if token == 0xff {
            return if seen[1] && pos < first_data {
                Ok(())
            } else {
                Err(invalid())
            };
        }
        let &[_, a, b, c, d] = data.get(pos..pos + 5).ok_or_else(invalid)? else {
            return Err(invalid());
        };
        if std::mem::replace(&mut seen[token as usize], true) {
            return Err(invalid());
        }
        let offset = u16::from_be_bytes([a, b]) as usize;
        let len = u16::from_be_bytes([c, d]) as usize;
        first_data = first_data.min(offset);
        let opt = data.get(offset..offset + len).ok_or_else(invalid)?;
        match token {
            0 if len != 6 => return Err(invalid()),
            1 if !matches!(opt, [1 | 3]) => return Err(invalid()), // TLS required
            4 if opt != [0] => return Err(invalid()),              // MARS disabled
            _ => (),
        }
        pos += 5;
    }
    Err(invalid())
}

/// Only a fully received and validated options message can advance to TLS.
/// This boundary lets the caller enforce a separate first-message deadline.
pub struct Prelogin<S>(S);

impl<S: AsyncRead + AsyncWrite + Unpin> Prelogin<S> {
    pub async fn read(mut socket: S) -> io::Result<Self> {
        let (kind, data) = receive(&mut socket).await?;
        if kind != PRELOGIN {
            return Err(invalid());
        }
        check_prelogin(&data)?;
        Ok(Self(socket))
    }

    pub async fn accept(
        mut self,
        tls: &TlsAcceptor,
    ) -> io::Result<(SslStream<Transport<S>>, CipherSuite)> {
        send(&mut self.0, PRELOGIN_REPLY).await?;
        let (mut stream, suite) = tls.accept(Transport::new(self.0)).await?;
        let adapter = stream.get_mut();
        if adapter.remaining != 0 || adapter.filled != 0 || !adapter.output.is_empty() {
            return Err(invalid());
        }
        adapter.handshake = false;
        Ok((stream, suite))
    }
}

pub async fn handshake<S: AsyncRead + AsyncWrite + Unpin>(
    socket: S,
    tls: &TlsAcceptor,
) -> io::Result<SslStream<Transport<S>>> {
    let (stream, _) = Prelogin::read(socket).await?.accept(tls).await?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn fragmented_rpc_message_limit_includes_all_headers() {
        for bytes in [MAX_REQUEST, MAX_REQUEST + 1] {
            let mut wire = Vec::new();
            let mut remaining = bytes;
            let mut seq = 1;
            while remaining > 0 {
                let n = remaining.min(PACKET - HEADER);
                remaining -= n;
                wire.extend(packet_header(3, n, seq, remaining == 0));
                wire.resize(wire.len() + n, 0x17);
                seq += 1;
            }
            let decoded = receive(&mut wire.as_slice()).await;
            if bytes == MAX_REQUEST {
                assert_eq!(decoded.unwrap(), (3, vec![0x17; bytes]));
            } else {
                assert_eq!(decoded.unwrap_err().kind(), ErrorKind::InvalidData);
            }
        }
    }

    #[tokio::test]
    async fn prelogin_requires_complete_options_before_reply() {
        let (mut peer, socket) = tokio::io::duplex(128);
        peer.write_all(&packet_header(PRELOGIN, 10, 1, false))
            .await
            .unwrap();
        peer.write_all(&PRELOGIN_REPLY[..10]).await.unwrap();
        let mut read = Box::pin(Prelogin::read(socket));
        tokio::select! {
            biased;
            _ = &mut read => panic!("not at EOM"),
            _ = std::future::ready(()) => (),
        }
        peer.write_all(&packet_header(PRELOGIN, PRELOGIN_REPLY.len() - 10, 2, true))
            .await
            .unwrap();
        peer.write_all(&PRELOGIN_REPLY[10..]).await.unwrap();
        drop(read.await.unwrap());
        assert_eq!(peer.read(&mut [0; 1]).await.unwrap(), 0);
        let (mut peer, socket) = tokio::io::duplex(128);
        send(&mut peer, PRELOGIN_REPLY).await.unwrap();
        assert!(Prelogin::read(socket).await.is_err());
    }

    #[tokio::test]
    async fn only_tls_handshake_records_use_prelogin_framing() {
        let mut wire = Transport::new(Vec::new());
        let data = vec![42; PACKET + 1];
        wire.write_all(&data).await.unwrap();
        assert_eq!(
            receive(&mut &wire.inner[..]).await.unwrap(),
            (PRELOGIN, data)
        );
        wire.inner.clear();
        wire.handshake = false;
        wire.write_all(b"tls").await.unwrap();
        assert_eq!(wire.inner, b"tls");
    }

    #[tokio::test]
    async fn split_response() {
        let mut buffer = vec![];
        let data = vec![42; 9000];
        send(&mut buffer, &data).await.unwrap();
        assert_eq!(receive(&mut &buffer[..]).await.unwrap(), (4, data));
        buffer[1] = 4;
        buffer[4097] = 4;
        assert_eq!(receive(&mut &buffer[..]).await.unwrap().1.len(), 9000);
        buffer[4096] = 1;
        assert!(receive(&mut &buffer[..]).await.is_err());
    }

    #[tokio::test]
    async fn truncated_packet_is_rejected() {
        assert!(
            receive(&mut &[1u8, 1, 0, 10, 0, 0, 1, 0, 0][..])
                .await
                .is_err()
        );
        assert!(receive(&mut &[1u8, 1, 0, 3, 0, 0, 1, 0][..]).await.is_err());
    }

    #[tokio::test]
    async fn reject_invalid_packet_sizes_and_fragmented_attention() {
        for mut h in [
            header(PACKET - HEADER + 1, 1, true),
            header(0, 1, false),
            header(1, 1, true),
        ] {
            if h[2] == 0 {
                h[0] = 6;
            }
            assert_eq!(
                receive(&mut &h[..]).await.unwrap_err().kind(),
                ErrorKind::InvalidData
            );
        }
    }

    #[test]
    fn reject_ambiguous_prelogin_and_mars() {
        for (index, value) in [(0, 2), (5, 0), (7, 3), (23, 1)] {
            let mut data = PRELOGIN_REPLY.to_vec();
            data[index] = value;
            assert!(check_prelogin(&data).is_err());
        }
    }

    #[test]
    fn require_encryption() {
        assert!(check_prelogin(PRELOGIN_REPLY).is_ok());
        let mut data = PRELOGIN_REPLY.to_vec();
        for value in [0, 2] {
            data[22] = value;
            assert!(check_prelogin(&data).is_err());
        }
        assert!(check_prelogin(&data[..10]).is_err());
    }
}
