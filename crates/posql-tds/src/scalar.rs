//! Shared TDS scalar layouts for input TYPE_INFO and output COLMETADATA.
//! Wire order is little-endian except for the last eight bytes of a GUID,
//! which retain their canonical order.

use bytes::BufMut;
use posql_core::{Column, Kind, Value};

pub(super) struct Fixed {
    pub token: u8,
    pub nullable_token: u8,
    pub width: u8,
}

pub(super) fn fixed(kind: Kind) -> Option<Fixed> {
    let (token, nullable_token, width) = match kind {
        Kind::TinyInt => (0x30, 0x26, 1),
        Kind::SmallInt => (0x34, 0x26, 2),
        Kind::Int => (0x38, 0x26, 4),
        Kind::BigInt => (0x7f, 0x26, 8),
        Kind::Bit => (0x32, 0x68, 1),
        Kind::Real => (0x3b, 0x6d, 4),
        Kind::Float => (0x3e, 0x6d, 8),
        _ => return None,
    };
    Some(Fixed {
        token,
        nullable_token,
        width,
    })
}

// The first byte is the sign, the rest is a little-endian magnitude.
pub(super) fn decimal_bytes(precision: u8) -> u8 {
    match precision {
        1..=9 => 5,
        10..=19 => 9,
        20..=28 => 13,
        _ => 17,
    }
}

pub(super) fn time_bytes(scale: u8) -> u8 {
    match scale {
        0..=2 => 3,
        3..=4 => 4,
        _ => 5,
    }
}

// This permutation is its own inverse. Apply exactly once per wire boundary.
pub(super) fn guid(mut bytes: [u8; 16]) -> [u8; 16] {
    bytes[..4].reverse();
    bytes[4..6].reverse();
    bytes[6..8].reverse();
    bytes
}

pub(super) fn type_info(out: &mut Vec<u8>, column: &Column, collation: &[u8; 5]) {
    match column.kind {
        Kind::Decimal { precision, scale } => {
            out.extend([0x6a, decimal_bytes(precision), precision, scale])
        }
        Kind::Date => out.push(0x28),
        Kind::DateTime2(scale) => out.extend([0x2a, scale]),
        Kind::Guid => out.extend([0x24, 16]),
        Kind::VarBinary(n) => {
            out.push(0xa5);
            out.put_u16_le(n);
        }
        Kind::NVarChar | Kind::NVarCharN(_) => {
            out.push(0xe7);
            out.put_u16_le(2 * column.kind.units().expect("nvarchar width"));
            out.extend(collation);
        }
        kind => {
            let layout = fixed(kind).expect("fixed scalar");
            if column.nullable {
                out.extend([layout.nullable_token, layout.width]);
            } else {
                out.push(layout.token);
            }
        }
    }
}

pub(super) fn encode(out: &mut Vec<u8>, col: &Column, val: &Value) -> Result<(), &'static str> {
    let kind = col.kind;
    if matches!(val, Value::Null) {
        if !col.nullable {
            return Err("required column is null");
        }
        if matches!(
            kind,
            Kind::VarBinary(_) | Kind::NVarChar | Kind::NVarCharN(_)
        ) {
            out.put_u16_le(u16::MAX);
        } else {
            out.push(0);
        }
        return Ok(());
    }
    if let (Some(units), Value::Text(s)) = (kind.units(), val) {
        return encode_text(out, usize::from(units), s);
    }
    if !kind.accepts(val) {
        return Err("unexpected column value");
    }
    if col.nullable
        && let Some(layout) = fixed(kind)
    {
        out.push(layout.width);
    }
    match (kind, val) {
        (Kind::TinyInt, Value::TinyInt(n)) => out.push(*n),
        (Kind::SmallInt, Value::SmallInt(n)) => out.put_i16_le(*n),
        (Kind::Int, Value::Int(n)) => out.put_i32_le(*n),
        (Kind::BigInt, Value::BigInt(n)) => out.put_i64_le(*n),
        (Kind::Bit, Value::Bit(bit)) => out.push(u8::from(*bit)),
        (Kind::Real, Value::Real(bits)) => out.put_u32_le(*bits),
        (Kind::Float, Value::Float(bits)) => out.put_u64_le(*bits),
        (Kind::Decimal { precision, .. }, Value::Decimal(coefficient)) => {
            let width = decimal_bytes(precision);
            out.extend([width, u8::from(*coefficient >= 0)]);
            out.extend_from_slice(
                &coefficient.unsigned_abs().to_le_bytes()[..usize::from(width - 1)],
            );
        }
        (Kind::Date, Value::Date(days)) => {
            out.push(3);
            out.extend_from_slice(&days.to_le_bytes()[..3]);
        }
        (Kind::DateTime2(scale), Value::DateTime2 { days, ticks }) => {
            let width = time_bytes(scale);
            out.push(width + 3);
            out.extend_from_slice(&ticks.to_le_bytes()[..usize::from(width)]);
            out.extend_from_slice(&days.to_le_bytes()[..3]);
        }
        (Kind::Guid, Value::Guid(bytes)) => {
            out.push(16);
            out.extend(guid(*bytes));
        }
        (Kind::VarBinary(_), Value::Binary(bytes)) => {
            out.put_u16_le(bytes.len() as u16);
            out.extend_from_slice(bytes);
        }
        _ => return Err("unexpected column value"),
    }
    Ok(())
}

// The TDS output accepts all UTF-16 code units, including U+0000. A PG
// text *input* has a stricter domain, validated by BindValue::new instead.
fn encode_text(out: &mut Vec<u8>, units: usize, text: &str) -> Result<(), &'static str> {
    if text.len() <= units && text.is_ascii() {
        out.put_u16_le((text.len() * 2) as u16);
        out.extend(text.bytes().flat_map(|b| [b, 0]));
        return Ok(());
    }
    let mark = out.len();
    out.put_u16_le(0);
    for unit in text.encode_utf16().take(units + 1) {
        out.put_u16_le(unit);
    }
    let size = out.len() - mark - 2;
    if size > units * 2 {
        return Err("nvarchar overflow");
    }
    out[mark..mark + 2].copy_from_slice(&(size as u16).to_le_bytes());
    Ok(())
}
