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
    Cast,
    Case,
    Coalesce,
    IsNull,
    Add,
    Subtract,
}
