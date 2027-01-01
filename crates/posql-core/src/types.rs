//! Logical values have no dependence on either driver or a session time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Int,
    /// Historical result columns always carry 50 UTF-16 units.
    NVarChar,
    Bit,
    TinyInt,
    SmallInt,
    BigInt,
    Decimal {
        precision: u8,
        scale: u8,
    },
    Date,
    DateTime2(u8),
    Guid,
    VarBinary(u16),
    NVarCharN(u16),
    Real,
    Float,
}

pub type TypeSpec = Kind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Int(i32),
    Text(String),
    Bit(bool),
    Null,
    TinyInt(u8),
    SmallInt(i16),
    BigInt(i64),
    /// Signed coefficient in units of 10^-scale.
    Decimal(i128),
    /// Days since 0001-01-01.
    Date(u32),
    /// Whole days and the fractional day in ticks of 10^-scale seconds.
    DateTime2 {
        days: u32,
        ticks: u64,
    },
    /// Canonical UUID order, independent of the mixed-endian TDS encoding.
    Guid([u8; 16]),
    Binary(Vec<u8>),
    Real(u32),
    Float(u64),
}

impl Kind {
    pub fn valid(self) -> bool {
        match self {
            Self::Decimal { precision, scale } => {
                (1..=38).contains(&precision) && scale <= precision
            }
            Self::DateTime2(s) => s <= 6,
            Self::VarBinary(n) => (1..=8000).contains(&n),
            Self::NVarCharN(n) => (1..=4000).contains(&n),
            _ => true,
        }
    }

    pub fn units(self) -> Option<u16> {
        match self {
            Self::NVarChar => Some(50),
            Self::NVarCharN(n) => Some(n),
            _ => None,
        }
    }

    /// NULL is typed independently of whether a result column allows it.
    pub fn accepts(self, value: &Value) -> bool {
        if !self.valid() {
            return false;
        }
        match (self, value) {
            (_, Value::Null)
            | (Self::Int, Value::Int(_))
            | (Self::Bit, Value::Bit(_))
            | (Self::TinyInt, Value::TinyInt(_))
            | (Self::SmallInt, Value::SmallInt(_))
            | (Self::BigInt, Value::BigInt(_))
            | (Self::Guid, Value::Guid(_)) => true,
            (Self::Decimal { precision, .. }, Value::Decimal(v)) => {
                v.unsigned_abs() < 10u128.pow(precision.into())
            }
            (Self::Date, Value::Date(d)) => *d <= 3_652_058,
            (Self::DateTime2(s), Value::DateTime2 { days, ticks }) => {
                *days <= 3_652_058 && *ticks < 86_400 * 10u64.pow(s.into())
            }
            (Self::VarBinary(n), Value::Binary(b)) => b.len() <= usize::from(n),
            (Self::Real, Value::Real(bits)) => f32::from_bits(*bits).is_finite(),
            (Self::Float, Value::Float(bits)) => f64::from_bits(*bits).is_finite(),
            (kind, Value::Text(s)) => kind.units().is_some_and(|n| valid_text(n, s)),
            _ => false,
        }
    }
}

fn valid_text(units: u16, text: &str) -> bool {
    let n = usize::from(units);
    text.len() <= 3 * n && !text.contains('\0') && text.encode_utf16().count() <= n
}

/// Payload and logical type cannot be mutated independently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedValue {
    kind: Kind,
    value: Value,
}

impl TypedValue {
    pub fn new(kind: Kind, value: Value) -> Option<Self> {
        kind.accepts(&value).then_some(Self { kind, value })
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn value(&self) -> &Value {
        &self.value
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindValue {
    Int(Option<i32>),
    NVarChar { units: u16, value: Option<String> },
    Typed(TypedValue),
}

impl BindValue {
    /// Keep pre-existing profiles on their original bind representations.
    pub fn new(kind: Kind, value: Value) -> Option<Self> {
        if !kind.accepts(&value) {
            return None;
        }
        Some(match (kind, value) {
            (Kind::Int, Value::Int(n)) => Self::Int(Some(n)),
            (Kind::Int, Value::Null) => Self::Int(None),
            (k, Value::Text(s)) => Self::NVarChar {
                units: k.units()?,
                value: Some(s),
            },
            (k, Value::Null) if k.units().is_some() => Self::NVarChar {
                units: k.units()?,
                value: None,
            },
            (kind, value) => Self::Typed(TypedValue { kind, value }),
        })
    }

    pub fn kind(&self) -> Kind {
        match self {
            Self::Int(_) => Kind::Int,
            Self::NVarChar { units, .. } => Kind::NVarCharN(*units),
            Self::Typed(v) => v.kind(),
        }
    }

    pub fn valid(&self) -> bool {
        match self {
            Self::Int(_) => true,
            Self::NVarChar { units, value } => {
                self.kind().valid() && value.as_ref().is_none_or(|s| valid_text(*units, s))
            }
            Self::Typed(v) => {
                !matches!(v.kind(), Kind::Int | Kind::NVarChar | Kind::NVarCharN(_))
                    && v.kind().accepts(v.value())
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComputeOp {
    DatePart(crate::DateUnit),
    ToDate,
    DateDiffDay,
    ToDecimal,
    DecimalAdd,
    DecimalSub,
    DecimalMul,
    DecimalCoalesce,
    Cast,
    Case,
    Coalesce,
    IsNull,
    Add,
    Subtract,
    Sum,
    Avg,
    Min,
    Max,
    Count,
    SumOrZero,
    Set,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_has_a_checked_type_and_legacy_binds_keep_their_shape() {
        for kind in [
            Kind::TinyInt,
            Kind::SmallInt,
            Kind::Int,
            Kind::BigInt,
            Kind::Bit,
            Kind::Decimal {
                precision: 38,
                scale: 38,
            },
            Kind::Date,
            Kind::DateTime2(6),
            Kind::VarBinary(8000),
            Kind::Guid,
            Kind::NVarCharN(4000),
            Kind::Real,
            Kind::Float,
        ] {
            let b = BindValue::new(kind, Value::Null).unwrap();
            assert_eq!(b.kind(), kind);
            assert!(b.valid());
        }
        assert_eq!(
            BindValue::new(Kind::Int, Value::Int(-10)),
            Some(BindValue::Int(Some(-10)))
        );
        assert_eq!(
            BindValue::new(Kind::NVarChar, Value::Null),
            Some(BindValue::NVarChar {
                units: 50,
                value: None
            })
        );
        for kind in [
            Kind::Decimal {
                precision: 39,
                scale: 0,
            },
            Kind::Decimal {
                precision: 0,
                scale: 0,
            },
            Kind::Decimal {
                precision: 5,
                scale: 6,
            },
            Kind::DateTime2(7),
            Kind::VarBinary(0),
            Kind::VarBinary(8001),
            Kind::NVarCharN(4001),
            Kind::NVarCharN(0),
        ] {
            assert!(TypedValue::new(kind, Value::Null).is_none());
        }
        assert!(!BindValue::Typed(TypedValue::new(Kind::Int, Value::Int(0)).unwrap()).valid());
    }

    #[test]
    fn decimal_coefficient_is_bounded_even_at_the_signed_minimum() {
        for precision in 1..=38 {
            for scale in [0, precision] {
                let k = Kind::Decimal { precision, scale };
                let limit = 10i128.pow(precision.into());
                for sign in [1, -1] {
                    assert!(k.accepts(&Value::Decimal(sign * (limit - 1))));
                    assert!(!k.accepts(&Value::Decimal(sign * limit)));
                }
                assert!(!k.accepts(&Value::Decimal(i128::MIN)));
            }
        }
    }

    #[test]
    fn clock_bounds_are_independent_of_epoch_and_timezone() {
        assert!(Kind::Date.accepts(&Value::Date(3_652_058)));
        assert!(!Kind::Date.accepts(&Value::Date(3_652_059)));
        for s in 0..=6 {
            let kind = Kind::DateTime2(s);
            let day = 86_400 * 10u64.pow(s.into());
            assert!(kind.accepts(&Value::DateTime2 {
                days: 3_652_058,
                ticks: day - 1
            }));
            assert!(!kind.accepts(&Value::DateTime2 {
                days: 0,
                ticks: day
            }));
            assert!(!kind.accepts(&Value::DateTime2 {
                days: 3_652_059,
                ticks: 0
            }));
        }
    }

    #[test]
    fn checked_values_keep_bytes_utf16_and_float_width_separate() {
        assert!(Kind::NVarCharN(80).accepts(&Value::Text("😀".repeat(40))));
        assert!(!Kind::NVarCharN(80).accepts(&Value::Text("😀".repeat(41))));
        assert!(!Kind::NVarCharN(80).accepts(&Value::Text("a\0b".into())));
        assert!(Kind::VarBinary(1).accepts(&Value::Binary(vec![])));
        assert!(!Kind::VarBinary(1).accepts(&Value::Binary(vec![1, 2])));
        assert!(!Kind::SmallInt.accepts(&Value::TinyInt(255)));
        assert!(!Kind::Float.accepts(&Value::Real(0)));
        assert!(!Kind::Real.accepts(&Value::Real(f32::NAN.to_bits())));
        assert!(!Kind::Float.accepts(&Value::Float(f64::INFINITY.to_bits())));
        assert!(Kind::Float.accepts(&Value::Float(f64::MAX.to_bits())));
    }
}
