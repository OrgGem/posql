//! Left-deep, bounded scopes. Resolve SELECT against all sources but every
//! ON expression only against the prefix visible when that edge is joined.
use super::{Bindings, ExprScope, Relation, identifier};
use crate::catalog::{
    Comparison, FieldRef,
    expr::{Condition, Scalar, Term},
};
use crate::{Result, UNSUPPORTED};
use posql_catalog::CatalogSnapshot;
use posql_core::{JoinKind, RelationJoin, RelationPlan};
use sqlparser::ast::{Expr, JoinConstraint, JoinOperator, TableWithJoins};

pub(super) struct Sources<'a, 'q> {
    pub list: Vec<Relation<'a, 'q>>,
    pub offset: u8,
    // Each entry describes the join introducing that source, excluding root.
    pub joins: Vec<(JoinKind, &'q Expr)>,
}

impl<'a, 'q> Sources<'a, 'q> {
    pub fn parse(
        catalog: &'a CatalogSnapshot,
        from: &'q [TableWithJoins],
        offset: u8,
    ) -> Result<Self> {
        let [TableWithJoins { relation, joins }] = from else {
            return Err(UNSUPPORTED);
        };
        if joins.len() >= RelationPlan::MAX_SOURCES {
            return Err(UNSUPPORTED);
        }
        let mut sources = Self {
            list: vec![Relation::parse(catalog, relation)?],
            offset,
            joins: Vec::with_capacity(joins.len()),
        };
        for join in joins {
            let (kind, constraint) = match &join.join_operator {
                JoinOperator::Join(c) | JoinOperator::Inner(c) => (JoinKind::Inner, c),
                JoinOperator::Left(c) | JoinOperator::LeftOuter(c) => (JoinKind::Left, c),
                JoinOperator::Right(c) | JoinOperator::RightOuter(c) => (JoinKind::Right, c),
                JoinOperator::FullOuter(c) => (JoinKind::Full, c),
                _ => return Err(UNSUPPORTED),
            };
            let JoinConstraint::On(on) = constraint else {
                return Err(UNSUPPORTED);
            };
            let next = Relation::parse(catalog, &join.relation)?;
            if join.global
                || sources.list.iter().any(|r| {
                    r.qualifier().eq_ignore_ascii_case(next.qualifier())
                        || (r.table.id == next.table.id
                            && (r.alias.is_none() || next.alias.is_none()))
                })
            {
                return Err(UNSUPPORTED);
            }
            sources.list.push(next);
            sources.joins.push((kind, on));
        }
        Ok(sources)
    }

    pub fn scope(&self) -> Visible<'_, 'a, 'q> {
        Visible {
            list: &self.list,
            offset: self.offset,
            prior: &self.joins,
        }
    }

    pub fn bind(
        &self,
        catalog: &CatalogSnapshot,
        binds: &mut Bindings<'_>,
    ) -> Result<Vec<(RelationJoin, Condition<'a>)>> {
        let mut result = Vec::with_capacity(self.joins.len());
        for (i, &(kind, expr)) in self.joins.iter().enumerate() {
            let scope = Visible {
                list: &self.list[..i + 2],
                prior: &self.joins[..i],
                offset: self.offset,
            };
            let on = scope.condition(expr, binds, 1)?;
            let mut edge = None;
            scope.edge(&on, catalog, kind, &mut edge)?;
            result.push((edge.ok_or(UNSUPPORTED)?, on));
        }
        Ok(result)
    }
}

pub(super) struct Visible<'s, 'a, 'q> {
    pub list: &'s [Relation<'a, 'q>],
    offset: u8,
    prior: &'s [(JoinKind, &'q Expr)],
}

impl<'a> ExprScope<'a> for Visible<'_, 'a, '_> {
    fn field(&self, expr: &Expr) -> Result<FieldRef<'a>> {
        let (schema, qualifier, name) = match expr {
            Expr::Identifier(id) => (None, None, identifier(id)?),
            Expr::CompoundIdentifier(ids) => match ids.as_slice() {
                [q, id] => (None, Some(identifier(q)?), identifier(id)?),
                [s, q, id] => (Some(identifier(s)?), Some(identifier(q)?), identifier(id)?),
                _ => return Err(UNSUPPORTED),
            },
            _ => return Err(UNSUPPORTED),
        };
        let mut fields = self.list.iter().enumerate().filter_map(|(i, r)| {
            if schema
                .is_some_and(|s| r.alias.is_some() || !r.table.logical[0].eq_ignore_ascii_case(s))
                || qualifier.is_some_and(|q| !r.qualifier().eq_ignore_ascii_case(q))
            {
                return None;
            }
            r.table.column(name).map(|column| FieldRef {
                occurrence: self.offset + i as u8,
                column,
            })
        });
        let field = fields.next().ok_or(UNSUPPORTED)?;
        if fields.next().is_some() {
            return Err("Ambiguous column");
        }
        Ok(field)
    }

    fn extended(&self, occurrence: u8) -> bool {
        let col = (occurrence - self.offset) as usize;
        self.prior.iter().enumerate().any(|(i, (kind, _))| {
            (col == i + 1 && matches!(kind, JoinKind::Left | JoinKind::Full))
                || (col <= i && matches!(kind, JoinKind::Right | JoinKind::Full))
        })
    }
}

impl Visible<'_, '_, '_> {
    // Only top-level conjuncts can prove a mandatory edge. In particular the
    // same equality nested below NOT or OR is never a proof of adjacency.
    fn edge(
        &self,
        condition: &Condition<'_>,
        catalog: &CatalogSnapshot,
        kind: JoinKind,
        found: &mut Option<RelationJoin>,
    ) -> Result<()> {
        if let Condition::And(a, b) = condition {
            if kind == JoinKind::Full {
                return Err(UNSUPPORTED);
            }
            self.edge(a, catalog, kind, found)?;
            return self.edge(b, catalog, kind, found);
        }
        if let Condition::Compare(
            Scalar {
                term: Term::Column(a),
                ..
            },
            Comparison::Eq,
            Scalar {
                term: Term::Column(b),
                ..
            },
        ) = condition
        {
            let index = |field: FieldRef| (field.occurrence - self.offset) as usize;
            let reference = |field: FieldRef| [self.list[index(field)].table.id, field.column.id];
            if index(*a) != index(*b) && index(*a).max(index(*b)) + 1 == self.list.len() {
                for (&from, &to) in [(a, b), (b, a)] {
                    if catalog.joins().contains(&(reference(from), reference(to))) {
                        if found.is_some() {
                            return Err(UNSUPPORTED);
                        }
                        *found = Some(RelationJoin {
                            kind,
                            from: from.id(),
                            to: to.id(),
                        });
                    }
                }
            }
        }
        Ok(())
    }
}
