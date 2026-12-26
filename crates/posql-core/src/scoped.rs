//! Format 5 SELECT dependencies. Indices are zero-based except bind slots.
//! Compiler expressions remain private. The adapter independently checks origins.
use crate::{Column, MAX_COLUMNS, RelationPlan};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopedPlan {
    /// Logical base occurrences, in scope order. No entry for a CTE reference.
    pub tables: Vec<u32>,
    /// CTE chain ends at Root. For subqueries Root is first, then children preorder.
    pub scopes: Vec<SelectScope>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectScope {
    pub usage: ScopeUse,
    pub source: ScopeSource,
    pub outputs: Vec<ScopeOutput>,
    /// Referenced columns of this source (including predicates and ordering).
    pub inputs: Vec<ScopeField>,
    /// Local slot positions, excluding slots used inside child SELECTs.
    pub slots: Vec<usize>,
    pub group: Option<ScopeField>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeUse {
    Root,
    Cte,
    Child {
        parent: u8,
        op: SubqueryOp,
        edge: ScopeEdge,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeSource {
    Table(u8), // occurrence in tables
    Cte(u8),   // scope index
}

/// FK -> PK, each endpoint is (physical occurrence, catalog column ID).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopeEdge {
    pub from: (u8, u32),
    pub to: (u8, u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubqueryOp {
    Exists,
    NotExists,
    In,
    NotIn,
    ScalarSelect,
    ScalarWhere,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeField {
    Base(u32), // column ID of this scope's base table
    Cte(u8),   // output ordinal of the referenced CTE
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeOutput {
    pub column: Column,
    pub value: ScopeValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeValue {
    Field(ScopeField),
    CountStar,
    Max(ScopeField),
    Scalar(u8), // child scope
    One(usize), // EXISTS constant, one-based bind slot
}

impl ScopedPlan {
    pub const MAX_SCOPES: usize = 6;
    pub const MAX_DEPTH: usize = 2;
    pub const MAX_CTES: usize = 2;

    pub fn root(&self) -> Option<&SelectScope> {
        self.scopes.iter().find(|s| s.usage == ScopeUse::Root)
    }

    /// Check the complete graph before walking any references. No catalogue
    /// lookups here. Base column IDs, FK membership and types belong to PG.
    pub fn valid_shape(&self) -> bool {
        if !(2..=Self::MAX_SCOPES).contains(&self.scopes.len())
            || !(1..=RelationPlan::MAX_SOURCES).contains(&self.tables.len())
            || self.tables.contains(&0)
            || self.scopes.iter().any(|s| {
                !(1..=MAX_COLUMNS).contains(&s.outputs.len())
                    || s.inputs.len() > 256
                    || s.slots.len() > 32
            })
        {
            return false;
        }
        if self.scopes[0].usage == ScopeUse::Cte {
            // A single physical leaf, one use per CTE and no back edges.
            let last = self.scopes.len() - 1;
            return last <= Self::MAX_CTES
                && self.tables.len() == 1
                && self.scopes.iter().enumerate().all(|(i, s)| {
                    s.usage
                        == if i == last {
                            ScopeUse::Root
                        } else {
                            ScopeUse::Cte
                        }
                        && s.source
                            == if i == 0 {
                                ScopeSource::Table(0)
                            } else {
                                ScopeSource::Cte((i - 1) as u8)
                            }
                        && s.outputs
                            .iter()
                            .all(|o| !matches!(o.value, ScopeValue::Scalar(_) | ScopeValue::One(_)))
                });
        }
        if self.tables.len() != self.scopes.len() || self.scopes[0].usage != ScopeUse::Root {
            return false;
        }
        let mut path = [0usize; Self::MAX_DEPTH + 1];
        let mut depth = 0;
        for (i, s) in self.scopes.iter().enumerate() {
            if s.source != ScopeSource::Table(i as u8) || s.group.is_some() {
                return false;
            }
            if i == 0 {
                continue;
            }
            let ScopeUse::Child { parent, op, edge } = s.usage else {
                return false;
            };
            let p = usize::from(parent);
            let Some(d) = path[..=depth].iter().position(|k| *k == p) else {
                return false;
            };
            depth = d + 1;
            let endpoints = (edge.from.0, edge.to.0);
            if depth > Self::MAX_DEPTH
                || s.outputs.len() != 1
                || (endpoints != (i as u8, parent) && endpoints != (parent, i as u8))
            {
                return false;
            }
            if depth > 1
                && (!matches!(op, SubqueryOp::Exists | SubqueryOp::NotExists)
                    || !matches!(
                        self.scopes[p].usage,
                        ScopeUse::Child {
                            op: SubqueryOp::Exists | SubqueryOp::NotExists,
                            ..
                        }
                    ))
            {
                return false;
            }
            path[depth] = i;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;
    fn node(usage: ScopeUse, source: ScopeSource) -> SelectScope {
        SelectScope {
            usage,
            source,
            inputs: vec![],
            slots: vec![],
            group: None,
            outputs: vec![ScopeOutput {
                column: Column {
                    name: "x".into(),
                    kind: Kind::Int,
                    nullable: false,
                },
                value: ScopeValue::Field(ScopeField::Base(1)),
            }],
        }
    }

    #[test]
    fn cte_must_reference_immediate_predecessor_and_have_one_root() {
        let mut p = ScopedPlan {
            tables: vec![70],
            scopes: vec![
                node(ScopeUse::Cte, ScopeSource::Table(0)),
                node(ScopeUse::Cte, ScopeSource::Cte(0)),
                node(ScopeUse::Root, ScopeSource::Cte(1)),
            ],
        };
        assert!(p.valid_shape());
        for source in [
            ScopeSource::Table(0),
            ScopeSource::Cte(0),
            ScopeSource::Cte(2),
            ScopeSource::Cte(255),
        ] {
            p.scopes[2].source = source;
            assert!(!p.valid_shape());
        }
    }

    #[test]
    fn child_can_only_link_to_an_open_ancestor_in_preorder() {
        let child = |i, parent| {
            node(
                ScopeUse::Child {
                    parent,
                    op: SubqueryOp::Exists,
                    edge: ScopeEdge {
                        from: (i, 2),
                        to: (parent, 1),
                    },
                },
                ScopeSource::Table(i),
            )
        };
        let mut p = ScopedPlan {
            tables: vec![1, 2, 3, 2],
            scopes: vec![
                node(ScopeUse::Root, ScopeSource::Table(0)),
                child(1, 0),
                child(2, 1),
                child(3, 0),
            ],
        };
        assert!(p.valid_shape());
        for parent in [2, 3, 255] {
            p.scopes[3] = child(3, parent);
            assert!(!p.valid_shape());
        }
        p.scopes[2] = child(2, 0);
        p.scopes[3] = child(3, 1);
        assert!(!p.valid_shape());
    }
}
