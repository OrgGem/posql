//! Binary adapters for typed PostgreSQL values. Storage, bind and result
//! types are chosen from the logical plan, never inferred from a row.
mod numeric;
#[cfg(test)]
mod tests;

use super::{MISMATCH, charge};
use bytes::{BufMut, BytesMut};
use posql_core::{BindValue, Column, Kind, Value};
use std::error::Error;
use tokio_postgres::{
    Row,
    types::{FromSql, IsNull, ToSql, Type, to_sql_checked},
};

const PG_EPOCH: i64 = 730_119; // 2000-01-01, counted from 0001-01-01
const DAY_MICROS: i64 = 86_400_000_000;

pub(super) fn physical_type(kind: Kind) -> (Type, i32) {
    match kind {
        Kind::Int => (Type::INT4, -1),
        Kind::TinyInt | Kind::SmallInt => (Type::INT2, -1),
        Kind::BigInt => (Type::INT8, -1),
        Kind::Bit => (Type::BOOL, -1),
        Kind::NVarChar | Kind::NVarCharN(_) => {
            // PostgreSQL varchar typmod includes its four-byte varlena header.
            (Type::VARCHAR, i32::from(kind.units().unwrap()) + 4)
        }
        Kind::Decimal { precision, scale } => (
            Type::NUMERIC,
            4 + (i32::from(precision) << 16) + i32::from(scale),
        ),
        Kind::Date => (Type::DATE, -1),
        Kind::DateTime2(scale) => (Type::TIMESTAMP, i32::from(scale)),
        Kind::Guid => (Type::UUID, -1),
        Kind::VarBinary(_) => (Type::BYTEA, -1),
        Kind::Real => (Type::FLOAT4, -1),
        Kind::Float => (Type::FLOAT8, -1),
    }
}

pub(super) fn bind_type(kind: Kind) -> Type {
    match kind {
        Kind::NVarChar | Kind::NVarCharN(_) => Type::TEXT,
        _ => physical_type(kind).0,
    }
}

type EncodingError = Box<dyn Error + Sync + Send>;

#[derive(Debug)]
pub(super) struct Param<'a>(pub &'a BindValue);

impl ToSql for Param<'_> {
    fn accepts(ty: &Type) -> bool {
        matches!(
            *ty,
            Type::INT2
                | Type::INT4
                | Type::INT8
                | Type::BOOL
                | Type::TEXT
                | Type::NUMERIC
                | Type::UUID
                | Type::BYTEA
                | Type::DATE
                | Type::TIMESTAMP
                | Type::FLOAT4
                | Type::FLOAT8
        )
    }

    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, EncodingError> {
        if !self.0.valid() || *ty != bind_type(self.0.kind()) {
            return Err(MISMATCH.into());
        }
        let value = match self.0 {
            BindValue::Int(n) => return n.to_sql(ty, out),
            BindValue::NVarChar { value, .. } => return value.to_sql(ty, out),
            BindValue::Typed(v) => v,
        };
        // TypedValue's constructor proves the sign, scale, size and time ranges.
        match (value.kind(), value.value()) {
            (_, Value::Null) => return Ok(IsNull::Yes),
            (_, Value::TinyInt(n)) => out.put_i16(i16::from(*n)),
            (_, Value::SmallInt(n)) => out.put_i16(*n),
            (_, Value::BigInt(n)) => out.put_i64(*n),
            (_, Value::Bit(b)) => out.put_u8(u8::from(*b)),
            (Kind::Decimal { scale, .. }, Value::Decimal(n)) => numeric::encode(out, *n, scale),
            (_, Value::Date(days)) => out.put_i32((i64::from(*days) - PG_EPOCH) as i32),
            (Kind::DateTime2(scale), Value::DateTime2 { days, ticks }) => {
                out.put_i64(
                    (i64::from(*days) - PG_EPOCH) * DAY_MICROS
                        + *ticks as i64 * micros_per_tick(scale),
                );
            }
            (_, Value::Guid(bytes)) => out.extend_from_slice(bytes),
            (_, Value::Binary(bytes)) => out.extend_from_slice(bytes),
            (_, Value::Real(bits)) => out.put_u32(*bits),
            (_, Value::Float(bits)) => out.put_u64(*bits),
            _ => return Err(MISMATCH.into()),
        }
        Ok(IsNull::No)
    }

    to_sql_checked!();
}

fn micros_per_tick(scale: u8) -> i64 {
    10i64.pow((6 - scale).into())
}

// read_rows has already checked physical_type and every column origin against
// the prepared statement, even if the response is empty.
struct Raw<'a>(&'a [u8]);

impl<'a> FromSql<'a> for Raw<'a> {
    fn accepts(ty: &Type) -> bool {
        *ty == Type::VARCHAR || <Param as ToSql>::accepts(ty)
    }

    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, EncodingError> {
        Ok(Self(raw))
    }
}

fn decode(kind: Kind, bytes: &[u8]) -> Option<Value> {
    if !kind.valid() {
        return None;
    }
    let result = match kind {
        Kind::TinyInt => {
            Value::TinyInt(i16::from_be_bytes(bytes.try_into().ok()?).try_into().ok()?)
        }
        Kind::SmallInt => Value::SmallInt(i16::from_be_bytes(bytes.try_into().ok()?)),
        Kind::Int => Value::Int(i32::from_be_bytes(bytes.try_into().ok()?)),
        Kind::BigInt => Value::BigInt(i64::from_be_bytes(bytes.try_into().ok()?)),
        Kind::Bit => Value::Bit(match bytes {
            [0] => false,
            [1] => true,
            _ => return None,
        }),
        Kind::Decimal { precision, scale } => {
            Value::Decimal(numeric::decode(bytes, precision, scale)?)
        }
        Kind::Guid => Value::Guid(bytes.try_into().ok()?),
        Kind::VarBinary(n) => {
            if bytes.len() > usize::from(n) {
                return None;
            }
            Value::Binary(bytes.to_owned())
        }
        Kind::Date => {
            let pg_days = i32::from_be_bytes(bytes.try_into().ok()?);
            Value::Date((i64::from(pg_days) + PG_EPOCH).try_into().ok()?)
        }
        Kind::DateTime2(scale) => {
            let us = i64::from_be_bytes(bytes.try_into().ok()?);
            let factor = micros_per_tick(scale);
            if us % factor != 0 {
                return None;
            }
            Value::DateTime2 {
                days: (us.div_euclid(DAY_MICROS) + PG_EPOCH).try_into().ok()?,
                ticks: (us.rem_euclid(DAY_MICROS) / factor) as u64,
            }
        }
        Kind::NVarChar | Kind::NVarCharN(_) => {
            if bytes.len() > 3 * usize::from(kind.units()?) {
                return None;
            }
            Value::Text(std::str::from_utf8(bytes).ok()?.to_owned())
        }
        Kind::Real => Value::Real(u32::from_be_bytes(bytes.try_into().ok()?)),
        Kind::Float => Value::Float(u64::from_be_bytes(bytes.try_into().ok()?)),
    };
    kind.accepts(&result).then_some(result)
}

/// Format 3 charges exactly one TDS ROW token plus the encoded non-PLP fields.
/// This includes nullable length markers but no length for fixed INT/BIT/FLT.
fn field_bytes(column: &Column, value: &Value) -> Result<usize, &'static str> {
    let fixed_prefix = usize::from(column.nullable);
    Ok(match value {
        Value::Null if !column.nullable => return Err(MISMATCH),
        Value::Null => match column.kind {
            Kind::NVarChar | Kind::NVarCharN(_) | Kind::VarBinary(_) => 2,
            _ => 1,
        },
        Value::Text(s) => 2 + 2 * s.encode_utf16().count(),
        Value::Binary(b) => 2 + b.len(),
        Value::TinyInt(_) | Value::Bit(_) => fixed_prefix + 1,
        Value::SmallInt(_) => fixed_prefix + 2,
        Value::Int(_) | Value::Real(_) => fixed_prefix + 4,
        Value::BigInt(_) | Value::Float(_) => fixed_prefix + 8,
        Value::Guid(_) => 17,
        Value::Date(_) => 4,
        Value::DateTime2 { .. } => match column.kind {
            Kind::DateTime2(0..=2) => 7,
            Kind::DateTime2(3..=4) => 8,
            Kind::DateTime2(5..=6) => 9,
            _ => return Err(MISMATCH),
        },
        Value::Decimal(_) => match column.kind {
            Kind::Decimal { precision, .. } => match precision {
                1..=9 => 6,
                10..=19 => 10,
                20..=28 => 14,
                29..=38 => 18,
                _ => return Err(MISMATCH),
            },
            _ => return Err(MISMATCH),
        },
    })
}

pub(super) fn decode_row(
    row: &Row,
    columns: &[Column],
    budget: &mut usize,
) -> Result<Vec<Value>, &'static str> {
    charge(budget, 1)?;
    let mut values = Vec::with_capacity(columns.len());
    for (i, column) in columns.iter().enumerate() {
        let value = match row.try_get::<_, Option<Raw>>(i).map_err(|_| MISMATCH)? {
            None => Value::Null,
            Some(raw) => decode(column.kind, raw.0).ok_or(MISMATCH)?,
        };
        charge(budget, field_bytes(column, &value)?)?;
        values.push(value);
    }
    Ok(values)
}
