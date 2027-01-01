//! MS-TDS 2.2.7 token streams. All lengths below count bytes, except
//! B_VARCHAR/US_VARCHAR which count UTF-16 code units.
use super::transport::{HEADER, PACKET, header};
use bytes::BufMut;
#[cfg(test)]
use posql_core::Kind;
use posql_core::{Column, MAX_COLUMNS, Value};
use std::borrow::Cow;
use std::io::{self, Error, ErrorKind};
use std::time::{Duration, Instant};
use tokio::io::{AsyncWrite, AsyncWriteExt};

const COLLATION: [u8; 5] = [0x09, 0x04, 0xd0, 0, 0x34];
const DONE: u8 = 0xfd;
const DONEPROC: u8 = 0xfe;
const DONEINPROC: u8 = 0xff;
const MORE: u16 = 1;
const FAILED: u16 = 2;
const COUNT: u16 = 0x10;
const ATTENTION: u16 = 0x20;
const SELECT: u16 = 0xc1;

fn unicode(out: &mut Vec<u8>, s: &str) {
    out.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
}

fn short_string(out: &mut Vec<u8>, s: &str) {
    let at = out.len();
    out.put_u8(0);
    unicode(out, s);
    out[at] = ((out.len() - at - 1) / 2) as u8;
}

fn token(out: &mut Vec<u8>, code: u8, body: impl FnOnce(&mut Vec<u8>)) {
    out.put_u8(code);
    let at = out.len();
    out.put_u16_le(0);
    body(out);
    let len = (out.len() - at - 2) as u16;
    out[at..at + 2].copy_from_slice(&len.to_le_bytes());
}

fn done(out: &mut Vec<u8>, kind: u8, flags: u16, command: u16, rows: usize) {
    out.put_u8(kind);
    out.put_u16_le(flags);
    out.put_u16_le(command);
    out.put_u64_le(rows as u64);
}

/// A SET statement has no result set, even when switching NOCOUNT off.
pub fn set_ack() -> Vec<u8> {
    let mut out = Vec::with_capacity(13);
    done(&mut out, DONE, 0, 0, 0);
    out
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
    done(&mut out, DONE, 0, 0, 0);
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
    done(&mut out, if rpc { DONEPROC } else { DONE }, FAILED, 0, 0);
    out
}

fn metadata(out: &mut Vec<u8>, columns: &[Column]) {
    out.put_u8(0x81); // COLMETADATA
    out.put_u16_le(columns.len() as u16);
    for col in columns {
        out.put_u32_le(0);
        out.put_u16_le(u16::from(col.nullable));
        crate::scalar::type_info(out, col, &COLLATION);
        short_string(out, &col.name);
    }
}

fn encode_row(out: &mut Vec<u8>, columns: &[Column], row: &[Value]) -> Result<(), &'static str> {
    out.put_u8(0xd1); // ROW
    if row.len() != columns.len() {
        return Err("unexpected row width");
    }
    for (col, val) in columns.iter().zip(row) {
        crate::scalar::encode(out, col, val)?;
    }
    Ok(())
}

/// Per-response counters at the TDS boundary, before TLS framing.
/// Each packet is passed to write_all once. TLS may split or combine writes.
#[derive(Default)]
pub struct ResponseStats {
    pub packets: usize,
    pub bytes: usize,
    pub encode: Duration,
    pub write: Duration,
}

/// One response per request. Buffer at most one incomplete packet and one
/// bounded metadata or row token. On I/O error the caller must close the
/// transport. A terminal method consumes the writer, preventing double DONE.
pub struct ResponseWriter<'a, W> {
    profile: Option<&'a mut ResponseStats>,
    stream: W,
    rpc: bool,
    no_count: bool,
    packet_id: u8,
    buffer: Vec<u8>,
    columns: Cow<'a, [Column]>,
    rows: usize,
}

enum Flush {
    FullPackets,
    FirstRow,
    End,
}

impl<'a, W: AsyncWrite + Unpin> ResponseWriter<'a, W> {
    pub fn new(stream: W, rpc: bool) -> Self {
        // Allow one typical row to cross the packet boundary without
        // reallocating the packet. Wider tokens can still grow the buffer.
        let mut buffer = Vec::with_capacity(PACKET + 128);
        buffer.extend([0; HEADER]);
        Self {
            profile: None,
            stream,
            rpc,
            no_count: false,
            packet_id: 1,
            buffer,
            columns: Cow::Borrowed(&[]),
            rows: 0,
        }
    }

    pub fn with_no_count(mut self, enabled: bool) -> Self {
        self.no_count = enabled;
        self
    }

    pub fn profile(&mut self, stats: &'a mut ResponseStats) {
        self.profile = Some(stats);
    }

    pub async fn start(&mut self, columns: &[Column]) -> io::Result<()> {
        self.check_schema(columns)?;
        self.columns = Cow::Owned(columns.to_vec());
        self.send_metadata().await
    }

    /// Reuse a plan's immutable schema for the entire response.
    pub async fn start_borrowed(&mut self, columns: &'a [Column]) -> io::Result<()> {
        self.check_schema(columns)?;
        self.columns = Cow::Borrowed(columns);
        self.send_metadata().await
    }

    fn check_schema(&self, columns: &[Column]) -> io::Result<()> {
        if !self.columns.is_empty()
            || !(1..=MAX_COLUMNS).contains(&columns.len())
            || columns.iter().any(|c| {
                !c.kind.valid()
                    || c.name.len() > 128 && c.name.encode_utf16().take(129).count() > 128
            })
        {
            return Err(Error::new(ErrorKind::InvalidData, "invalid result schema"));
        }
        Ok(())
    }

    async fn send_metadata(&mut self) -> io::Result<()> {
        metadata(&mut self.buffer, &self.columns);
        self.flush(Flush::FullPackets).await
    }

    pub async fn row(&mut self, columns: &[Column], row: &[Value]) -> io::Result<()> {
        self.write_batch(columns, &[row]).await
    }

    /// Reuse one schema check for the available rows. Packet boundaries and
    /// first-row delivery are independent of the size of the input slice.
    pub async fn write_batch(
        &mut self,
        columns: &[Column],
        rows: &[impl AsRef<[Value]>],
    ) -> io::Result<()> {
        let schema = self.columns.as_ref();
        if schema.is_empty() || (!std::ptr::eq(schema, columns) && schema != columns) {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "unexpected result schema",
            ));
        }
        for row in rows {
            let tick = self.profile.is_some().then(Instant::now);
            let mark = self.buffer.len();
            if let Err(reason) = encode_row(&mut self.buffer, columns, row.as_ref()) {
                // Never leave the peer waiting for the rest of a malformed row.
                self.buffer.truncate(mark);
                return Err(Error::new(ErrorKind::InvalidData, reason));
            }
            if let (Some(t), Some(stats)) = (tick, self.profile.as_deref_mut()) {
                stats.encode += t.elapsed();
            }
            self.rows += 1;
            if self.rows == 1 {
                self.flush(Flush::FirstRow).await?;
            } else if self.buffer.len() >= PACKET {
                self.flush(Flush::FullPackets).await?;
            }
        }
        Ok(())
    }

    pub async fn finish(mut self, count: usize) -> io::Result<()> {
        if self.columns.is_empty() || count != self.rows {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "unexpected result count",
            ));
        }
        // NOCOUNT controls only the reported count. The SELECT command,
        // completion tokens, and actual row-count validation are unchanged.
        let (kind, more) = if self.rpc {
            (DONEINPROC, MORE)
        } else {
            (DONE, 0)
        };
        let (flags, reported) = if self.no_count {
            (more, 0)
        } else {
            (more | COUNT, count)
        };
        done(&mut self.buffer, kind, flags, SELECT, reported);
        if self.rpc {
            self.buffer.put_u8(0x79); // RETURNSTATUS
            self.buffer.put_i32_le(0);
            done(&mut self.buffer, DONEPROC, 0, 0, 0);
        }
        self.flush(Flush::End).await
    }

    pub async fn fail(mut self, number: u32) -> io::Result<()> {
        self.buffer.extend(error(number, self.rpc));
        self.flush(Flush::End).await
    }

    pub async fn attention(mut self) -> io::Result<()> {
        // ATTENTION is acknowledged with a final DONE, even inside an RPC.
        done(&mut self.buffer, DONE, ATTENTION, 0, 0);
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
            let tick = self.profile.is_some().then(Instant::now);
            self.stream.write_all(&self.buffer[..size]).await?;
            if let (Some(t), Some(stats)) = (tick, self.profile.as_deref_mut()) {
                stats.write += t.elapsed();
                stats.bytes += size;
                stats.packets += 1;
            }
            self.packet_id = self.packet_id.wrapping_add(1);
            self.buffer.drain(HEADER..size);
        }
        let tick = self.profile.is_some().then(Instant::now);
        self.stream.flush().await?;
        if let (Some(t), Some(stats)) = (tick, self.profile.as_deref_mut()) {
            stats.write += t.elapsed();
        }
        Ok(())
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
            assert_eq!(&wire[4..8], &[0, 0, (parts.len() + 1) as u8, 0]);
            parts.push(&wire[HEADER..size]);
            wire = &wire[size..];
        }
        parts
    }

    #[tokio::test]
    async fn customers_256_matches_fixture_bytes_and_packet_boundaries() {
        check_page(1, 256, &[53, 4096, 3606]).await;
    }

    #[tokio::test]
    async fn batch_writes_keep_first_packet_and_utf16_bytes_across_windows() {
        let cols = columns();
        let mut wire = Vec::new();
        let mut writer = ResponseWriter::new(&mut wire, false);
        writer.start_borrowed(&cols).await.unwrap();
        let initial_capacity = writer.buffer.capacity();
        let rows: Vec<_> = (0..131)
            .map(|i| {
                let text = match i % 5 {
                    0 => "\0\u{7f}".repeat(25),
                    1 => "😀".repeat(25),
                    2 => String::new(),
                    3 => "ế".repeat(50),
                    _ => "A".repeat(50),
                };
                vec![Value::Text(text)]
            })
            .collect();
        let mut expected = vec![];
        metadata(&mut expected, &cols);
        let mut first_len = 0;
        for window in rows.chunks(8) {
            writer.write_batch(&cols, window).await.unwrap();
            for row in window {
                let Value::Text(text) = &row[0] else {
                    unreachable!()
                };
                let bytes: Vec<_> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
                expected.push(0xd1);
                expected.extend((bytes.len() as u16).to_le_bytes());
                expected.extend(bytes);
                if first_len == 0 {
                    first_len = expected.len();
                    assert_eq!(writer.stream.len(), HEADER + first_len);
                }
            }
            assert!(writer.buffer.len() < PACKET);
        }
        assert_eq!(writer.buffer.capacity(), initial_capacity);
        writer.finish(rows.len()).await.unwrap();
        expected.extend(expected_end(false, false, rows.len() as u64));
        let parts = packets(&wire);
        assert_eq!(parts[0].len(), first_len);
        assert_eq!(parts[1].len(), PACKET - HEADER);
        assert_eq!(parts.concat(), expected);
    }

    #[tokio::test]
    async fn borrowed_schema_checks_utf16_units_and_accepts_equivalent_slices() {
        let mut valid = columns();
        valid[0].name = "ế".repeat(128);
        let mut invalid = valid.clone();
        invalid[0].name = "😀".repeat(65);
        let mut wire = vec![];
        let mut writer = ResponseWriter::new(&mut wire, false);
        assert!(writer.start_borrowed(&invalid).await.is_err());
        assert!(writer.stream.is_empty());
        writer.start_borrowed(&valid).await.unwrap();
        assert!(std::ptr::eq(writer.columns.as_ref(), &valid[..]));
        assert!(writer.start(&valid).await.is_err());
        assert!(writer.row(&invalid, &[Value::Null]).await.is_err());
        writer.row(&valid.clone(), &[Value::Null]).await.unwrap();
        writer.finish(1).await.unwrap();
        let parts = packets(&wire);
        assert_eq!(parts[0][17], 128);
        assert_eq!(&parts[0][18..274], [0xbf, 0x1e].repeat(128));
        assert_eq!(&parts[0][274..], &[0xd1, 255, 255]);
    }

    #[tokio::test]
    async fn batch_checks_schema_and_discards_only_malformed_token() {
        let cols = columns();
        let mut wire = Vec::new();
        let mut writer = ResponseWriter::new(&mut wire, true);
        writer.start(&cols).await.unwrap();
        let mut wrong = cols.clone();
        wrong[0].nullable = false;
        assert!(writer.write_batch(&wrong, &[[Value::Null]]).await.is_err());
        assert_eq!(writer.rows, 0);
        let rows = [
            [Value::Null],
            [Value::Text("ok".to_owned())],
            [Value::Text("X".repeat(51))],
            [Value::Null],
        ];
        assert!(writer.write_batch(&cols, &rows).await.is_err());
        assert_eq!(writer.rows, 2);
        writer.fail(50002).await.unwrap();
        let parts = packets(&wire);
        let mut end = vec![0xd1, 4, 0, b'o', 0, b'k', 0];
        end.extend(error(50002, true));
        assert_eq!(parts[1], end);
    }

    fn expected_end(rpc: bool, no_count: bool, rows: u64) -> Vec<u8> {
        let mut bytes = match (rpc, no_count) {
            (false, false) => vec![0xfd, 0x10],
            (false, true) => vec![0xfd, 0],
            (true, false) => vec![0xff, 0x11],
            (true, true) => vec![0xff, 1],
        };
        bytes.extend([0, 0xc1, 0]);
        bytes.extend(if no_count { 0 } else { rows }.to_le_bytes());
        if rpc {
            bytes.extend([0x79, 0, 0, 0, 0, 0xfe]);
            bytes.extend([0; 12]);
        }
        bytes
    }

    #[tokio::test]
    async fn sales_pages_preserve_metadata_and_bitn_across_packets_and_nocount() {
        let columns = [
            ("OrderId", Kind::Int, false),
            ("CustomerId", Kind::Int, false),
            ("Name", Kind::NVarChar, true),
            ("RankKey", Kind::Int, false),
            ("Paid", Kind::Bit, true),
        ]
        .map(|(name, kind, nullable)| Column {
            name: name.into(),
            kind,
            nullable,
        });
        let mut schema = vec![0x81, 5, 0];
        for (name, ty) in [
            ("OrderId", &[0, 0, 0x38][..]),
            ("CustomerId", &[0, 0, 0x38]),
            ("Name", &[1, 0, 0xe7, 100, 0, 9, 4, 0xd0, 0, 0x34]),
            ("RankKey", &[0, 0, 0x38]),
            ("Paid", &[1, 0, 0x68, 1]),
        ] {
            schema.extend([0; 4]);
            schema.extend(ty);
            schema.push(name.len() as u8);
            schema.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
        }
        for (rpc, no_count) in [(false, false), (false, true), (true, false), (true, true)] {
            for n in [0, 3, 1000] {
                let mut wire = vec![];
                let mut expected = schema.clone();
                let mut writer = ResponseWriter::new(&mut wire, rpc).with_no_count(no_count);
                writer.start(&columns).await.unwrap();
                for id in 1..=n {
                    let (paid, bytes) = match id % 3 {
                        1 => (Value::Bit(true), &[1, 1][..]),
                        2 => (Value::Bit(false), &[1, 0][..]),
                        _ => (Value::Null, &[0][..]),
                    };
                    let row = [
                        Value::Int(id),
                        Value::Int(1),
                        Value::Null,
                        Value::Int(-2),
                        paid,
                    ];
                    writer.row(&columns, &row).await.unwrap();
                    expected.push(0xd1);
                    expected.extend(id.to_le_bytes());
                    expected.extend([1, 0, 0, 0, 0xff, 0xff, 0xfe, 0xff, 0xff, 0xff]);
                    expected.extend(bytes);
                }
                writer.finish(n as usize).await.unwrap();
                expected.extend(expected_end(rpc, no_count, n as u64));
                let parts = packets(&wire);
                if n == 1000 {
                    assert!(parts.len() > 2);
                }
                assert_eq!(parts.concat(), expected);
            }
        }
    }

    #[tokio::test]
    async fn catalog_rpc_aliases_and_nullable_int_keep_metadata_for_empty_pages() {
        let columns = [
            Column {
                name: "Region".into(),
                kind: Kind::Int,
                nullable: true,
            },
            Column {
                name: "Active".into(),
                kind: Kind::Bit,
                nullable: false,
            },
        ];
        let rows = [
            [Value::Null, Value::Bit(false)],
            [Value::Int(i32::MIN), Value::Bit(true)],
            [Value::Int(i32::MAX), Value::Bit(false)],
        ];
        for n in [0, rows.len()] {
            let mut wire = vec![];
            let mut writer = ResponseWriter::new(&mut wire, true);
            writer.start_borrowed(&columns).await.unwrap();
            for row in rows.iter().take(n) {
                writer.row(&columns, row).await.unwrap();
            }
            writer.finish(n).await.unwrap();

            let mut expected = vec![0x81, 2, 0];
            expected.extend([0, 0, 0, 0, 1, 0, 0x26, 4, 6]);
            expected.extend("Region".encode_utf16().flat_map(u16::to_le_bytes));
            expected.extend([0, 0, 0, 0, 0, 0, 0x32, 6]);
            expected.extend("Active".encode_utf16().flat_map(u16::to_le_bytes));
            if n != 0 {
                expected.extend([0xd1, 0, 0]);
                expected.extend([0xd1, 4, 0, 0, 0, 0x80, 1]);
                expected.extend([0xd1, 4, 0xff, 0xff, 0xff, 0x7f, 0]);
            }
            expected.extend(expected_end(true, false, n as u64));
            assert_eq!(packets(&wire).concat(), expected);
        }
    }

    #[tokio::test]
    async fn unnamed_count_and_null_extended_join_have_exact_intn_metadata() {
        for (label, row, bytes) in [
            ("", Value::Int(0), &[4, 0, 0, 0, 0][..]),
            ("Joined", Value::Null, &[0][..]),
        ] {
            let columns = [Column {
                name: label.into(),
                kind: Kind::Int,
                nullable: true,
            }];
            let mut wire = vec![];
            let mut writer = ResponseWriter::new(&mut wire, true);
            writer.start_borrowed(&columns).await.unwrap();
            writer.row(&columns, &[row]).await.unwrap();
            writer.finish(1).await.unwrap();
            let mut expected = vec![0x81, 1, 0, 0, 0, 0, 0, 1, 0, 0x26, 4, label.len() as u8];
            expected.extend(label.encode_utf16().flat_map(u16::to_le_bytes));
            expected.push(0xd1);
            expected.extend(bytes);
            expected.extend(expected_end(true, false, 1));
            assert_eq!(packets(&wire).concat(), expected);
        }
    }

    #[tokio::test]
    async fn aggregate_decimal38_tokens_are_stable_for_empty_null_negative_and_maximum() {
        let columns = [
            Column {
                name: "Total".into(),
                kind: Kind::Decimal {
                    precision: 38,
                    scale: 2,
                },
                nullable: false,
            },
            Column {
                name: "Mean".into(),
                kind: Kind::Decimal {
                    precision: 38,
                    scale: 6,
                },
                nullable: true,
            },
        ];
        let rows = [
            [Value::Decimal(-1020), Value::Decimal(3_336_667)],
            [Value::Decimal(10_i128.pow(38) - 1), Value::Null],
        ];
        for (rpc, no_count) in [(false, false), (false, true), (true, false), (true, true)] {
            for count in [0, 2] {
                let mut wire = vec![];
                let mut writer = ResponseWriter::new(&mut wire, rpc).with_no_count(no_count);
                writer.start_borrowed(&columns).await.unwrap();
                for row in &rows[..count] {
                    writer.row(&columns, row).await.unwrap();
                }
                writer.finish(count).await.unwrap();
                let mut expected = vec![0x81, 2, 0];
                expected.extend([0, 0, 0, 0, 0, 0, 0x6a, 17, 38, 2, 5]);
                expected.extend("Total".encode_utf16().flat_map(u16::to_le_bytes));
                expected.extend([0, 0, 0, 0, 1, 0, 0x6a, 17, 38, 6, 4]);
                expected.extend("Mean".encode_utf16().flat_map(u16::to_le_bytes));
                if count != 0 {
                    // Independent TDS sign + 16-byte LE magnitudes, not a codec round trip.
                    expected.extend([0xd1, 17, 0, 252, 3]);
                    expected.extend([0; 14]);
                    expected.extend([17, 1, 219, 233, 50]);
                    expected.extend([0; 13]);
                    expected.extend([
                        0xd1, 17, 1, 255, 255, 255, 255, 63, 34, 138, 9, 122, 196, 134, 90, 168,
                        76, 59, 75, 0,
                    ]);
                }
                expected.extend(expected_end(rpc, no_count, count as u64));
                assert_eq!(packets(&wire).concat(), expected);
            }
        }
    }

    #[tokio::test]
    async fn count_result_always_reports_one_row_unless_suppressed() {
        let columns = [Column {
            name: "Total".into(),
            kind: Kind::Int,
            nullable: true,
        }];
        for (rpc, no_count) in [(false, false), (false, true), (true, false), (true, true)] {
            for total in [0, 2501, i32::MAX] {
                let mut wire = vec![];
                let mut writer = ResponseWriter::new(&mut wire, rpc).with_no_count(no_count);
                writer.start(&columns).await.unwrap();
                writer.row(&columns, &[Value::Int(total)]).await.unwrap();
                writer.finish(1).await.unwrap();
                let mut expected = vec![
                    0x81, 1, 0, 0, 0, 0, 0, 1, 0, 0x26, 4, 5, b'T', 0, b'o', 0, b't', 0, b'a', 0,
                    b'l', 0, 0xd1, 4,
                ];
                expected.extend(total.to_le_bytes());
                expected.extend(expected_end(rpc, no_count, 1));
                assert_eq!(packets(&wire).concat(), expected);
            }
        }
    }

    #[tokio::test]
    async fn nocount_still_checks_rows_and_rejects_invalid_bitn_values_atomically() {
        let cols = [Column {
            name: "Paid".into(),
            kind: Kind::Bit,
            nullable: false,
        }];
        let mut wire = vec![];
        let mut writer = ResponseWriter::new(&mut wire, true).with_no_count(true);
        writer.start(&cols).await.unwrap();
        writer.row(&cols, &[Value::Bit(false)]).await.unwrap();
        let mark = writer.buffer.clone();
        for value in [Value::Null, Value::Int(0), Value::Text("true".into())] {
            assert!(writer.row(&cols, &[value]).await.is_err());
            assert_eq!(writer.buffer, mark);
        }
        assert!(writer.finish(0).await.is_err());
        assert_eq!(wire[1], 0); // The incomplete result never received an EOM.
    }

    #[tokio::test]
    async fn keyset_pages_match_fixture_bytes_and_packet_boundaries() {
        // The same columns and token sequence apply to fixed and parameterized TOP.
        // Packet sizes include the header. Only the final RPC trailer is longer.
        check_page(1, 0, &[59]).await;
        check_page(1, 1, &[53, 21]).await;
        check_page(257, 256, &[77, 4096, 3838]).await;
        check_page(2305, 197, &[79, 4096, 2401]).await;
        check_page(
            1,
            1000,
            &[53, 4096, 4096, 4096, 4096, 4096, 4096, 4096, 2144],
        )
        .await;
        check_page(
            1001,
            1000,
            &[79, 4096, 4096, 4096, 4096, 4096, 4096, 4096, 4096, 284],
        )
        .await;
        check_page(2001, 501, &[79, 4096, 4096, 4096, 4096, 169]).await;
    }

    async fn check_page(first: i32, count: usize, packet_sizes: &[usize]) {
        let cols = [
            Column {
                name: "Id".into(),
                kind: Kind::Int,
                nullable: false,
            },
            columns()[0].clone(),
        ];
        for rpc in [false, true] {
            let mut expected = vec![
                0x81, 2, 0, 0, 0, 0, 0, 0, 0, 0x38, 2, b'I', 0, b'd', 0, 0, 0, 0, 0, 1, 0, 0xe7,
                100, 0, 9, 4, 0xd0, 0, 0x34, 4, b'N', 0, b'a', 0, b'm', 0, b'e', 0,
            ];
            let mut wire = vec![];
            let mut writer = ResponseWriter::new(&mut wire, rpc);
            let mut stats = ResponseStats::default();
            writer.profile(&mut stats);
            writer.start(&cols).await.unwrap();
            for id in (first..).take(count) {
                expected.push(0xd1);
                expected.extend(id.to_le_bytes());
                let name = match id {
                    1 => Value::Null,
                    2 => Value::Text("Huế".into()),
                    3 => Value::Text("Đà Nẵng".into()),
                    _ => Value::Text(format!("customer-{id}")),
                };
                if let Value::Text(s) = &name {
                    let utf16: Vec<_> = s.encode_utf16().collect();
                    expected.extend(((utf16.len() * 2) as u16).to_le_bytes());
                    expected.extend(utf16.into_iter().flat_map(u16::to_le_bytes));
                } else {
                    expected.extend([255, 255]);
                }
                writer.row(&cols, &[Value::Int(id), name]).await.unwrap();
                if id == first {
                    assert_eq!(writer.stream.len(), packet_sizes[0]);
                }
            }
            writer.finish(count).await.unwrap();
            expected.extend(if rpc { [0xff, 0x11] } else { [0xfd, 0x10] });
            expected.extend([0, 0xc1, 0]);
            expected.extend((count as u64).to_le_bytes());
            if rpc {
                expected.extend([0x79, 0, 0, 0, 0, 0xfe]);
                expected.extend([0; 12]);
            }
            let mut sizes = packet_sizes.to_vec();
            if rpc {
                *sizes.last_mut().unwrap() += 18;
            }
            let parts = packets(&wire);
            assert_eq!(stats.packets, parts.len());
            assert_eq!(stats.bytes, wire.len());
            assert_eq!(
                parts
                    .iter()
                    .map(|part| part.len() + HEADER)
                    .collect::<Vec<_>>(),
                sizes
            );
            assert_eq!(parts.concat(), expected);
        }
    }

    #[tokio::test]
    async fn supplementary_characters_count_two_units_and_invalid_rows_are_atomic() {
        let cols = columns();
        let mut wire = vec![];
        let mut writer = ResponseWriter::new(&mut wire, false);
        writer.start(&cols).await.unwrap();
        writer
            .row(&cols, &[Value::Text("😀".repeat(25))])
            .await
            .unwrap();
        writer.row(&cols, &[Value::Text("".into())]).await.unwrap();
        let buffered = writer.buffer.clone();
        for overflow in [
            "😀".repeat(26),
            format!("{}😀", "x".repeat(49)),
            "a".repeat(51),
        ] {
            assert!(writer.row(&cols, &[Value::Text(overflow)]).await.is_err());
            assert_eq!(writer.buffer, buffered);
        }
        writer.finish(2).await.unwrap();
        let parts = packets(&wire);
        let first = &parts[0][parts[0].len() - 103..];
        assert_eq!(&first[..3], &[0xd1, 100, 0]);
        assert_eq!(&first[3..], [0x3d, 0xd8, 0x00, 0xde].repeat(25));
        assert_eq!(&parts[1][..3], &[0xd1, 0, 0]);
        assert_eq!(&parts[1][parts[1].len() - 8..], &2_u64.to_le_bytes());
    }

    #[tokio::test]
    async fn invalid_catalog_type_never_reaches_an_empty_result() {
        let mut wire = Vec::new();
        let mut writer = ResponseWriter::new(&mut wire, true);
        let mut cols = columns();
        for kind in [
            Kind::DateTime2(7),
            Kind::Decimal {
                precision: 12,
                scale: 13,
            },
            Kind::Decimal {
                precision: 39,
                scale: 0,
            },
            Kind::VarBinary(0),
            Kind::VarBinary(8001),
            Kind::NVarCharN(4001),
        ] {
            cols[0].kind = kind;
            assert!(writer.start(&cols).await.is_err());
            assert!(writer.stream.is_empty());
        }
        writer.fail(50002).await.unwrap();
        assert_eq!(packets(&wire).concat(), error(50002, true));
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
    async fn attention_with_all_bytes_written_but_failed_flush_is_not_success() {
        use std::{
            pin::Pin,
            task::{Context, Poll},
        };

        struct BrokenFlush(Vec<u8>);
        impl AsyncWrite for BrokenFlush {
            fn poll_write(
                mut self: Pin<&mut Self>,
                _: &mut Context<'_>,
                bytes: &[u8],
            ) -> Poll<io::Result<usize>> {
                self.0.extend_from_slice(bytes);
                Poll::Ready(Ok(bytes.len()))
            }
            fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
                Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()))
            }
            fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
                panic!("unexpected shutdown")
            }
        }
        let mut writer = BrokenFlush(Vec::new());
        let err = ResponseWriter::new(&mut writer, true)
            .attention()
            .await
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(
            packets(&writer.0).concat(),
            [DONE, 0x20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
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
