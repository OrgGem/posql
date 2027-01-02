//! Format 7 and later. A bounded postorder arena, no SQL, aliases or bound values.
//! Node IDs start at zero. Parameter slots start at one, as in PageBounds.
use crate::Kind;

pub type ReadId = usize;
pub type ReadField = (u8, u32);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReadProof {
    pub nodes: Vec<ReadNode>,
    /// Node per output in projection order. For Exists the filter is inside its child.
    pub outputs: Vec<ReadId>,
    pub filter: Option<ReadId>,
    pub groups: Vec<ReadField>,
    pub having: Option<ReadId>,
    /// Unpaged ORDER BY only. PageSpec carries all order terms for paged roots.
    pub order: Vec<crate::PageOrder>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReadNode {
    pub op: ReadOp,
    pub kind: Kind,
    pub nullable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReadCmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// Closed DATEPART unit, never emitted from client text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DateUnit {
    Year,
    Month,
    Day,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReadOp {
    Field(ReadField),
    // Format 9. Child order matches T-SQL, even for end - start in PG.
    DatePart(DateUnit, ReadId),
    ToDate(ReadId),
    DateDiffDay(ReadId, ReadId),
    ToDecimal(ReadId),
    DecimalAdd(ReadId, ReadId),
    DecimalSub(ReadId, ReadId),
    DecimalMul(ReadId, ReadId),
    DecimalCoalesce(ReadId, ReadId),
    /// A separate, non-null numeric(1,1) zero slot for each 0.0 fallback.
    DecimalZero(usize),
    /// Named RPC parameter. Nullable regardless of the current value.
    Slot(usize),
    /// Non-null int literal, still passed to PostgreSQL as a 1-based bind.
    Literal(usize),
    Compare(ReadCmp, ReadId, ReadId),
    And(ReadId, ReadId),
    Or(ReadId, ReadId),
    Not(ReadId),
    IsNull(ReadId),
    IsNotNull(ReadId),
    In(ReadId, Vec<ReadId>),
    /// A typed NULL literal in an expanded list.
    NullInt(usize),
    /// A JSON array slot. A separate SELECT 1 slot marks NULL-safe EXISTS.
    IntList {
        field: ReadId,
        slot: usize,
        one: Option<usize>,
    },
    /// Logical string field and 1-based slot for a decoded literal prefix.
    Prefix(ReadField, usize),
    Case {
        arms: Vec<(ReadId, ReadId)>,
        otherwise: ReadId,
    },
    CountStar,
    /// COUNT(CASE WHEN field IS NOT NULL THEN 1 END), with a 1-based slot for one.
    CountIf(ReadField, usize),
    /// Three 1-based slots for SELECT 1, CAST(1 AS bit) and CAST(0 AS bit).
    Exists {
        one: usize,
        yes: usize,
        no: usize,
    },
}
