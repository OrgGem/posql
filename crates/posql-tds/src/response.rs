//! MS-TDS 2.2.7 token streams. All lengths below count bytes, except
//! B_VARCHAR/US_VARCHAR which count UTF-16 code units.
use super::transport::{HEADER, PACKET, header};
use bytes::BufMut;
use posql_core::{Column, Kind, MAX_COLUMNS, Value};
use std::io::{self, Error, ErrorKind};
use tokio::io::{AsyncWrite, AsyncWriteExt};

const COLLATION: [u8; 5] = [0x09, 0x04, 0xd0, 0, 0x34];
const DONE: u8 = 0xfd;
const DONEPROC: u8 = 0xfe;
const DONEINPROC: u8 = 0xff;
const MORE: u16 = 1;
const FAILED: u16 = 2;
const COUNT: u16 = 0x10;
const ATTENTION: u16 = 0x20;

fn unicode(out: &mut Vec<u8>, s: &str) {
    out.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
}

fn short_string(out: &mut Vec<u8>, s: &str) {
    out.put_u8(s.encode_utf16().count() as u8);
    unicode(out, s);
}

fn token(out: &mut Vec<u8>, code: u8, body: impl FnOnce(&mut Vec<u8>)) {
    out.put_u8(code);
    let at = out.len();
    out.put_u16_le(0);
    body(out);
    let len = (out.len() - at - 2) as u16;
    out[at..at + 2].copy_from_slice(&len.to_le_bytes());
}

fn done(out: &mut Vec<u8>, kind: u8, flags: u16, rows: usize) {
    out.put_u8(kind);
    out.put_u16_le(flags);
    out.put_u16_le(if flags & COUNT != 0 { 0xc1 } else { 0 });
    out.put_u64_le(rows as u64);
}

pub fn login_ack() -> Vec<u8> {
    let mut out = Vec::new();
    for (id, new, old) in [(1, "Sales", ""), (2, "us_english", ""), (4, "4096", "4096")] {
        token(&mut out, 0xe3, |b| {
            b.put_u8(id);
            short_string(b, new);
            short_string(b, old);
        });
    }
    token(&mut out, 0xe3, |b| {
        b.extend([7, 5]);
        b.extend(COLLATION);
        b.put_u8(0);
    });
    token(&mut out, 0xad, |b| {
        b.put_u8(1);
        b.put_u32(0x74000004);
        short_string(b, "PoSQL");
        b.extend([15, 0, 0, 1]);
    });
    done(&mut out, DONE, 0, 0);
    out
}

pub fn error(number: u32, rpc: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let msg = match number {
        18456 => "Login failed",
        50001 => "Unsupported query or parameter in PoSQL read-only profile",
        _ => "PoSQL backend or result unavailable",
    };
    token(&mut out, 0xaa, |b| {
        b.put_u32_le(number);
        b.put_u8(1);
        b.put_u8(if number == 18456 { 14 } else { 16 });
        b.put_u16_le(msg.encode_utf16().count() as u16);
        unicode(b, msg);
        short_string(b, "PoSQL");
        short_string(b, "");
        b.put_u32_le(1);
    });
    done(&mut out, if rpc { DONEPROC } else { DONE }, FAILED, 0);
    out
}

fn metadata(out: &mut Vec<u8>, columns: &[Column]) {
    out.put_u8(0x81); // COLMETADATA
    out.put_u16_le(columns.len() as u16);
    for col in columns {
        out.put_u32_le(0);
        out.put_u16_le(u16::from(col.nullable));
        match col.kind {
            Kind::Int if !col.nullable => out.put_u8(0x38), // INT4
            Kind::Int => out.extend([0x26, 4]),             // INTN
            Kind::NVarChar => {
                out.put_u8(0xe7);
                out.put_u16_le(100);
                out.extend(COLLATION);
            }
        }
        short_string(out, &col.name);
    }
}

fn encode_row(out: &mut Vec<u8>, columns: &[Column], row: &[Value]) -> Result<(), &'static str> {
    out.put_u8(0xd1); // ROW
    if row.len() != columns.len() {
        return Err("unexpected row width");
    }
    for (col, val) in columns.iter().zip(row) {
        match (col.kind, val) {
            (Kind::Int, Value::Int(i)) => {
                if col.nullable {
                    out.put_u8(4);
                }
                out.put_i32_le(*i);
            }
            (Kind::Int, Value::Null) if col.nullable => out.put_u8(0),
            (Kind::NVarChar, Value::Text(s)) => {
                let size = s.encode_utf16().take(51).count() * 2;
                if size > 100 {
                    return Err("nvarchar(50) overflow");
                }
                out.put_u16_le(size as u16);
                unicode(out, s);
            }
            (Kind::NVarChar, Value::Null) if col.nullable => out.put_u16_le(0xffff),
            _ => return Err("unexpected column value"),
        }
    }
    Ok(())
}

/// One response per request. Buffer at most one incomplete packet and one
/// bounded metadata or row token. On I/O error the caller must close the
/// transport. A terminal method consumes the writer, preventing double DONE.
pub struct ResponseWriter<W> {
    stream: W,
    rpc: bool,
    packet_id: u8,
    buffer: Vec<u8>,
    columns: Vec<Column>,
    rows: usize,
}

enum Flush {
    FullPackets,
    FirstRow,
    End,
}

impl<W: AsyncWrite + Unpin> ResponseWriter<W> {
    pub fn new(stream: W, rpc: bool) -> Self {
        let mut buffer = Vec::with_capacity(PACKET);
        buffer.extend([0; HEADER]);
        Self {
            stream,
            rpc,
            packet_id: 1,
            buffer,
            columns: vec![],
            rows: 0,
        }
    }

    pub async fn start(&mut self, columns: &[Column]) -> io::Result<()> {
        if !self.columns.is_empty()
            || !(1..=MAX_COLUMNS).contains(&columns.len())
            || columns
                .iter()
                .any(|c| c.name.encode_utf16().take(129).count() > 128)
        {
            return Err(Error::new(ErrorKind::InvalidData, "invalid result schema"));
        }
        self.columns.extend_from_slice(columns);
        metadata(&mut self.buffer, columns);
        self.flush(Flush::FullPackets).await
    }

    pub async fn row(&mut self, columns: &[Column], row: &[Value]) -> io::Result<()> {
        if self.columns.is_empty() || self.columns != columns {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "unexpected result schema",
            ));
        }
        let mark = self.buffer.len();
        if let Err(reason) = encode_row(&mut self.buffer, columns, row) {
            // Never leave the peer waiting for the rest of a malformed row.
            self.buffer.truncate(mark);
            return Err(Error::new(ErrorKind::InvalidData, reason));
        }
        self.rows += 1;
        self.flush(if self.rows == 1 {
            Flush::FirstRow
        } else {
            Flush::FullPackets
        })
        .await
    }

    pub async fn finish(mut self, count: usize) -> io::Result<()> {
        if self.columns.is_empty() || count != self.rows {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "unexpected result count",
            ));
        }
        if self.rpc {
            done(&mut self.buffer, DONEINPROC, COUNT | MORE, count);
            self.buffer.put_u8(0x79); // RETURNSTATUS
            self.buffer.put_i32_le(0);
            done(&mut self.buffer, DONEPROC, 0, 0);
        } else {
            done(&mut self.buffer, DONE, COUNT, count);
        }
        self.flush(Flush::End).await
    }

    pub async fn fail(mut self, number: u32) -> io::Result<()> {
        self.buffer.extend(error(number, self.rpc));
        self.flush(Flush::End).await
    }

    pub async fn attention(mut self) -> io::Result<()> {
        // ATTENTION is acknowledged with a final DONE, even inside an RPC.
        done(&mut self.buffer, DONE, ATTENTION, 0);
        self.flush(Flush::End).await
    }

    async fn flush(&mut self, mode: Flush) -> io::Result<()> {
        // The first HEADER bytes are reserved for the next outgoing packet.
        // Keep a partial payload between rows, even if a row spans packets.
        while self.buffer.len() > HEADER {
            if self.buffer.len() < PACKET && matches!(mode, Flush::FullPackets) {
                return Ok(());
            }
            let size = self.buffer.len().min(PACKET);
            let last = matches!(mode, Flush::End) && size == self.buffer.len();
            self.buffer[..HEADER].copy_from_slice(&header(size - HEADER, self.packet_id, last));
            self.stream.write_all(&self.buffer[..size]).await?;
            self.packet_id = self.packet_id.wrapping_add(1);
            self.buffer.drain(HEADER..size);
        }
        self.stream.flush().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns() -> [Column; 1] {
        [Column {
            name: "Name".into(),
            kind: Kind::NVarChar,
            nullable: true,
        }]
    }

    fn packets(mut wire: &[u8]) -> Vec<&[u8]> {
        let mut parts = vec![];
        while !wire.is_empty() {
            let size = u16::from_be_bytes([wire[2], wire[3]]) as usize;
            assert!((HEADER + 1..=PACKET).contains(&size));
            assert_eq!(wire[0], 4);
            assert_eq!(wire[1], u8::from(wire.len() == size));
            assert_eq!(wire[6], (parts.len() + 1) as u8);
            parts.push(&wire[HEADER..size]);
            wire = &wire[size..];
        }
        parts
    }

    #[tokio::test]
    async fn rejects_excess_columns_before_any_output() {
        let mut wire = vec![];
        let mut writer = ResponseWriter::new(&mut wire, false);
        let cols = vec![columns()[0].clone(); MAX_COLUMNS + 1];
        assert!(writer.start(&cols).await.is_err());
        assert!(writer.stream.is_empty());
        writer.start(&cols[..MAX_COLUMNS]).await.unwrap();
        writer.finish(0).await.unwrap();
    }

    #[tokio::test]
    async fn empty_result_includes_metadata_and_correct_completion() {
        for rpc in [false, true] {
            let mut wire = vec![];
            let mut writer = ResponseWriter::new(&mut wire, rpc);
            writer.start(&columns()).await.unwrap();
            writer.finish(0).await.unwrap();
            let body = packets(&wire).concat();
            assert_eq!(body[..3], [0x81, 1, 0]);
            let end = body.len() - 13;
            if rpc {
                assert_eq!(body[end - 18..end - 15], [DONEINPROC, 0x11, 0]);
                assert_eq!(body[end - 5..end], [0x79, 0, 0, 0, 0]);
                assert_eq!(body[end..end + 3], [DONEPROC, 0, 0]);
            } else {
                assert_eq!(body[end..end + 3], [DONE, 0x10, 0]);
            }
        }
    }

    #[tokio::test]
    async fn first_row_flushed_then_later_rows_coalesce_and_span_packets() {
        let cols = columns();
        let row = [Value::Text("ế".repeat(50))];
        let mut wire = vec![];
        let mut writer = ResponseWriter::new(&mut wire, false);
        writer.start(&cols).await.unwrap();
        writer.row(&cols, &row).await.unwrap();
        let first_size = writer.stream.len();
        assert!(first_size > HEADER);
        assert_eq!(writer.stream[1], 0);
        for _ in 1..100 {
            writer.row(&cols, &row).await.unwrap();
            assert!(writer.buffer.len() < PACKET);
        }
        writer.finish(100).await.unwrap();
        let parts = packets(&wire);
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0].len() + HEADER, first_size);
        assert_eq!(parts[1].len() + HEADER, PACKET);
        let rows = parts.concat();
        let payload = &rows[parts[0].len() - 103..rows.len() - 13];
        assert_eq!(payload.len(), 100 * 103);
        for encoded in payload.chunks_exact(103) {
            assert_eq!(encoded[..3], [0xd1, 100, 0]);
            assert_eq!(encoded[3..], [0xbf, 0x1e].repeat(50));
        }
        assert_eq!(rows[rows.len() - 8..], 100_u64.to_le_bytes());
    }

    #[tokio::test]
    async fn attention_always_ends_in_a_single_done_attn() {
        for rpc in [false, true] {
            for started in [false, true] {
                let mut wire = vec![];
                let mut writer = ResponseWriter::new(&mut wire, rpc);
                if started {
                    writer.start(&columns()).await.unwrap();
                    writer.row(&columns(), &[Value::Null]).await.unwrap();
                }
                writer.attention().await.unwrap();
                let parts = packets(&wire);
                assert_eq!(parts.len(), 1 + usize::from(started));
                assert_eq!(
                    *parts.last().unwrap(),
                    [DONE, 0x20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
                );
            }
        }
    }

    #[tokio::test]
    async fn error_instead_of_success_before_and_after_first_row() {
        for rpc in [false, true] {
            let mut wire = vec![];
            ResponseWriter::new(&mut wire, rpc)
                .fail(50001)
                .await
                .unwrap();
            assert_eq!(packets(&wire).concat(), error(50001, rpc));
            wire.clear();

            let mut writer = ResponseWriter::new(&mut wire, rpc);
            writer.start(&columns()).await.unwrap();
            writer.row(&columns(), &[Value::Null]).await.unwrap();
            for value in [Value::Text("x".repeat(51)), Value::Int(3)] {
                assert!(writer.row(&columns(), &[value]).await.is_err());
            }
            writer.fail(50002).await.unwrap();
            let parts = packets(&wire);
            assert!(parts[0].ends_with(&[0xd1, 255, 255]));
            assert_eq!(parts[1], error(50002, rpc));
            assert_eq!(parts[1][0], 0xaa);
            let end = parts[1].len() - 13;
            assert_eq!(parts[1][end], if rpc { DONEPROC } else { DONE });
            assert_eq!(parts[1][end + 1], 2);
        }
    }

    #[tokio::test]
    async fn write_failure_surfaces_before_requesting_more_rows() {
        let (socket, peer) = tokio::io::duplex(1);
        drop(peer);
        let mut writer = ResponseWriter::new(socket, false);
        writer.start(&columns()).await.unwrap();
        let err = writer.row(&columns(), &[Value::Null]).await.unwrap_err();
        assert_eq!(err.kind(), ErrorKind::BrokenPipe);
    }
}
