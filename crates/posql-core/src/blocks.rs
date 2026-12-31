//! Format 8 logical blocks. All indices are zero-based except global bind slots.
//! Physical occurrences are allocated once across the statement in FROM order.
//! Derived fields refer to a child block's exported ordinal, never its label.
use crate::{Column, JoinKind, PageBounds, ReadCmp, ScopeEdge};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockPlan {
    pub tables: Vec<u32>,
    /// The root is always at index zero.
    pub blocks: Vec<SelectBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectBlock {
    pub role: BlockRole,
    pub sources: Vec<BlockSource>,
    pub joins: Vec<BlockJoin>,
    pub outputs: Vec<BlockOutput>,
    /// Local conjuncts. Correlation is carried by the role.
    pub predicates: Vec<BlockPredicate>,
    pub order: Vec<BlockOrder>,
    pub bounds: Option<PageBounds>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockRole {
    Root,
    Parent,
    Filtered,
    Count(ScopeEdge),
    First(ScopeEdge),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockSource {
    Base(u8),
    Derived(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockField {
    Base(u8, u32),
    Derived(u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockJoin {
    pub kind: JoinKind,
    /// Foreign key, possibly exported by a derived source.
    pub from: BlockField,
    pub to: BlockField,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockOrder {
    pub field: BlockField,
    pub descending: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockOutput {
    pub column: Column,
    pub value: BlockValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockValue {
    Field(BlockField),
    Scalar(u8),
    CountStar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockPredicate {
    Compare(ReadCmp, BlockAtom, BlockAtom),
    IsNull { field: BlockField, negated: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockAtom {
    Field(BlockField),
    Slot(usize),
    /// Index into the same global bind list as a named parameter.
    Literal(usize),
}
