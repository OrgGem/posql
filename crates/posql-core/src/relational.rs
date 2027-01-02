//! Format 4 dependencies. Physical table IDs are never used as alias ordinals.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JoinKind {
    Inner,
    Left,
    Right,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SetOp {
    Union,
    UnionAll,
    Except,
    Intersect,
}

/// One FK from a referencing occurrence/column to its target. Direction
/// does not depend on which side of the SQL equality contains the FK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RelationJoin {
    pub kind: JoinKind,
    pub from: (u8, u32),
    pub to: (u8, u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RelationPlan {
    /// Format 9 scalar route, including a computed WHERE with only mapped outputs.
    /// The adapter also checks this discriminator against the read proof.
    pub expression_read: bool,
    /// Format 10 extended list or array predicate, including filter-only reads.
    pub collection_read: bool,
    /// Index = occurrence. Self joins and set operands can repeat a table.
    pub tables: Vec<u32>,
    /// Each edge introduces the next occurrence in logical order.
    pub joins: Vec<RelationJoin>,
    pub set: Option<SetOp>,
    pub grouped: bool,
    pub distinct: bool,
}

impl RelationPlan {
    pub const MAX_SOURCES: usize = 6;

    /// Check topology before indexing or expanding the physical lock set.
    /// The catalog owner still validates the referenced tables and columns.
    pub fn valid_shape(&self) -> bool {
        if self.set.is_some() {
            return self.tables.len() == 2
                && self.joins.is_empty()
                && !self.grouped
                && !self.distinct;
        }
        (1..=Self::MAX_SOURCES).contains(&self.tables.len())
            && self.joins.len() + 1 == self.tables.len()
            && !(self.grouped && self.distinct)
            && self.joins.iter().enumerate().all(|(i, edge)| {
                let (a, b) = (edge.from.0 as usize, edge.to.0 as usize);
                a.min(b) <= i && a.max(b) == i + 1
            })
    }

    /// Outer joins null-extend earlier sources even across intervening joins.
    pub fn null_extended(&self, occurrence: u8) -> bool {
        self.joins.iter().enumerate().any(|(i, edge)| {
            let right = i + 1;
            let col = occurrence as usize;
            (right == col && matches!(edge.kind, JoinKind::Left | JoinKind::Full))
                || (col < right && matches!(edge.kind, JoinKind::Right | JoinKind::Full))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_join_uses_occurrence_and_a_later_right_join_extends_the_prefix() {
        let mut root = RelationPlan {
            expression_read: false,
            collection_read: false,
            tables: vec![40, 40],
            joins: vec![RelationJoin {
                kind: JoinKind::Left,
                from: (0, 403),
                to: (1, 401),
            }],
            set: None,
            grouped: false,
            distinct: false,
        };
        assert!(root.valid_shape());
        assert!(!root.null_extended(0));
        assert!(root.null_extended(1));
        root.tables.push(50);
        root.joins.push(RelationJoin {
            kind: JoinKind::Right,
            from: (2, 501),
            to: (0, 401),
        });
        assert!(root.valid_shape());
        assert!(root.null_extended(0) && root.null_extended(1) && !root.null_extended(2));
        root.joins[0].to.0 = 2;
        assert!(!root.valid_shape());
        root.set = Some(SetOp::Except);
        assert!(!root.valid_shape());
        root.joins.clear();
        root.tables.pop();
        assert!(root.valid_shape());
    }
}
