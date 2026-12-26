//! Decode format 3 RPC values using the verified declaration as the schema.
use super::{NVARCHAR, Reader, Result, utf16};
use crate::scalar::{decimal_bytes, fixed, guid, time_bytes};
use posql_core::{BindValue, Kind, Value};

const MISMATCH: &str = "RPC TYPE_INFO disagrees with declaration";
const INVALID: &str = "Invalid RPC scalar";

impl Reader<'_> {
    pub(super) fn data(&mut self, kind: Kind) -> Result<BindValue> {
        let token = self.byte()?;
        let value = match (kind, token) {
            (Kind::NVarCharN(units), NVARCHAR) => self.variable(true, units * 2)?,
            (Kind::VarBinary(n), 0xa5) => self.variable(false, n)?,
            _ => self.scalar(kind, token)?,
        };
        BindValue::new(kind, value).ok_or(INVALID)
    }

    // N in a declaration and the wire maximum can differ. Each independently
    // bounds the byte count. A data parameter can never use PLP.
    fn variable(&mut self, text: bool, limit: u16) -> Result<Value> {
        let max = self.word()?;
        if !(1..=8000).contains(&max) || (text && max % 2 != 0) {
            return Err(MISMATCH);
        }
        if text {
            self.take(5)?; // COLLATION. Never reused as a comparison policy.
        }
        let size = self.word()?;
        if size == u16::MAX {
            return Ok(Value::Null);
        }
        if size > max || size > limit {
            return Err(INVALID);
        }
        let bytes = self.take(usize::from(size))?;
        if text {
            Ok(Value::Text(utf16(bytes)?))
        } else {
            Ok(Value::Binary(bytes.to_vec()))
        }
    }

    fn scalar(&mut self, kind: Kind, token: u8) -> Result<Value> {
        let width = match (kind, token) {
            (Kind::Date, 0x28) => 3,
            (Kind::DateTime2(scale), 0x2a) if self.byte()? == scale => time_bytes(scale) + 3,
            (Kind::Guid, 0x24) if self.byte()? == 16 => 16,
            (Kind::Decimal { precision, scale }, 0x6a | 0x6c) => {
                let width = self.byte()?;
                // SqlClient emits a full 16-byte magnitude for NUMERICN.
                // Still validate the declared precision on the coefficient.
                if (width != decimal_bytes(precision) && !(token == 0x6c && width == 17))
                    || self.byte()? != precision
                    || self.byte()? != scale
                {
                    return Err(MISMATCH);
                }
                width
            }
            _ => {
                let layout = fixed(kind).ok_or(MISMATCH)?;
                if token == layout.token {
                    return self.fixed_value(kind);
                }
                if token != layout.nullable_token || self.byte()? != layout.width {
                    return Err(MISMATCH);
                }
                layout.width
            }
        };
        match self.byte()? {
            0 => return Ok(Value::Null),
            n if n == width => (),
            _ => return Err(INVALID),
        }
        Ok(match kind {
            Kind::Guid => Value::Guid(guid(self.fixed()?)),
            Kind::Date => Value::Date(self.days()?),
            Kind::DateTime2(scale) => {
                let n = usize::from(time_bytes(scale));
                let mut ticks = [0; 8];
                ticks[..n].copy_from_slice(self.take(n)?);
                Value::DateTime2 {
                    days: self.days()?,
                    ticks: u64::from_le_bytes(ticks),
                }
            }
            Kind::Decimal { .. } => {
                let sign = self.byte()?;
                let n = usize::from(width - 1);
                let mut magnitude = [0; 16];
                magnitude[..n].copy_from_slice(self.take(n)?);
                let coefficient =
                    i128::try_from(u128::from_le_bytes(magnitude)).map_err(|_| INVALID)?;
                Value::Decimal(match sign {
                    0 => -coefficient,
                    1 => coefficient,
                    _ => return Err(INVALID),
                })
            }
            _ => return self.fixed_value(kind),
        })
    }

    fn days(&mut self) -> Result<u32> {
        let [a, b, c] = self.fixed()?;
        Ok(u32::from_le_bytes([a, b, c, 0]))
    }

    fn fixed_value(&mut self, kind: Kind) -> Result<Value> {
        Ok(match kind {
            Kind::TinyInt => Value::TinyInt(self.byte()?),
            Kind::SmallInt => Value::SmallInt(i16::from_le_bytes(self.fixed()?)),
            Kind::Int => Value::Int(i32::from_le_bytes(self.fixed()?)),
            Kind::BigInt => Value::BigInt(i64::from_le_bytes(self.fixed()?)),
            Kind::Bit => Value::Bit(match self.byte()? {
                0 => false,
                1 => true,
                _ => return Err(INVALID),
            }),
            Kind::Real => Value::Real(u32::from_le_bytes(self.fixed()?)),
            Kind::Float => Value::Float(u64::from_le_bytes(self.fixed()?)),
            _ => return Err(MISMATCH),
        })
    }
}
