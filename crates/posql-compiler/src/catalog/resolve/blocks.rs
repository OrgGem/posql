//! Format 8. Assign each base occurrence and each bind once per statement.
//! Local names cease to exist after resolution. Only exported ordinals cross
//! a SELECT boundary, and the same fields feed verification and SQL emission.
mod emit;
mod names;
mod predicates;
mod scalar;

use super::{Bindings, Relation, identifier, paging, relational};
use crate::catalog::{Budget, profile::Profile};
use crate::{Result, UNSUPPORTED, select_shape};
use names::{Field, Input, Scope};
use posql_catalog::{CatalogSnapshot, Table};
use posql_core::{
    BindValue, BlockAtom, BlockField, BlockJoin, BlockOrder, BlockOutput, BlockPlan,
    BlockPredicate, BlockRole, BlockSource, BlockValue, Column, JoinKind, Kind, QueryPlan, ReadCmp,
    ReadField, RelationPlan, ScopeEdge, SelectBlock,
};
use sqlparser::ast::{
    BinaryOperator, Expr, JoinConstraint, JoinOperator, Query, Select, SetExpr, TableAlias,
    TableFactor, TableWithJoins,
};

/// No retry on rejection. A flat join with distinct output names belongs to
/// the existing relational grammars, including their result-level paging.
pub(in crate::catalog) fn applies(query: &Query) -> bool {
    let SetExpr::Select(s) = query.body.as_ref() else {
        return false;
    };
    if query.with.is_some() {
        return false;
    }
    if s.projection.iter().any(|item| {
        matches!(relational::projection(item), Ok((Expr::Subquery(q), _))
            if matches!(q.body.as_ref(),SetExpr::Select(inner) if inner.top.is_some()))
    }) {
        return true;
    }
    if !s.from.iter().any(|t| !t.joins.is_empty()) {
        return false;
    }
    if s.from.iter().any(|t| {
        matches!(t.relation, TableFactor::Derived { .. })
            || t.joins
                .iter()
                .any(|j| matches!(j.relation, TableFactor::Derived { .. }))
    }) {
        return true;
    }
    let mut labels: Vec<&str> = Vec::new();
    for item in &s.projection {
        let Ok((expr, None)) = relational::projection(item) else {
            continue;
        };
        let Expr::CompoundIdentifier(ids) = expr else {
            continue;
        };
        if let Some(label) = ids.last() {
            if labels.iter().any(|n| n.eq_ignore_ascii_case(&label.value)) {
                return true;
            }
            labels.push(&label.value);
        }
    }
    false
}

pub(in crate::catalog) fn compile(
    catalog: &CatalogSnapshot,
    query: &Query,
    params: &[(String, BindValue)],
    timer: Profile,
) -> Result<QueryPlan> {
    let mut resolver = Resolver {
        catalog,
        binds: Bindings::new(params, true),
        tables: Vec::new(),
        children: Vec::new(),
    };
    let root = resolver.root(query)?;
    let params = resolver.binds.finish()?;
    let plan = BlockPlan {
        tables: resolver.tables.iter().map(|t| t.id).collect(),
        blocks: std::iter::once(root).chain(resolver.children).collect(),
    };
    timer.emit(|| emit::query(catalog, &resolver.tables, plan, params))
}

struct Resolver<'a, 'p> {
    catalog: &'a CatalogSnapshot,
    binds: Bindings<'p>,
    tables: Vec<&'a Table>,
    children: Vec<SelectBlock>,
}

impl<'a> Resolver<'a, '_> {
    fn root(&mut self, query: &Query) -> Result<SelectBlock> {
        let select = select_shape(query)?;
        let [TableWithJoins { relation, joins }] = select.from.as_slice() else {
            return Err(UNSUPPORTED);
        };
        if select.top.is_some()
            || query.fetch.is_some()
            || query.limit_clause.is_some()
            || joins.len() > 2
        {
            return Err(UNSUPPORTED);
        }
        let mut scope = Scope::new(if joins.is_empty() {
            self.base(relation)?
        } else {
            self.input(relation, BlockRole::Parent)?
        });
        for join in joins {
            let (kind, constraint) = match &join.join_operator {
                JoinOperator::Join(c) | JoinOperator::Inner(c) => (JoinKind::Inner, c),
                JoinOperator::Left(c) | JoinOperator::LeftOuter(c) => (JoinKind::Left, c),
                _ => return Err(UNSUPPORTED),
            };
            let JoinConstraint::On(Expr::BinaryOp {
                left,
                op: BinaryOperator::Eq,
                right,
            }) = constraint
            else {
                return Err(UNSUPPORTED);
            };
            let input = if kind == JoinKind::Left {
                self.input(&join.relation, BlockRole::Filtered)?
            } else {
                self.base(&join.relation)?
            };
            if join.global || scope.inputs.iter().any(|old| old.conflicts(&input)) {
                return Err(UNSUPPORTED);
            }
            // Each ON sees just the prefix through its newly introduced input.
            let next = input.occurrence;
            scope.inputs.push(input);
            self.binds.budget.clauses(0, None, true)?;
            let a = scope.field(left)?;
            let b = scope.field(right)?;
            if a.base.0.max(b.base.0) != next || a.base.0 == b.base.0 {
                return Err(UNSUPPORTED);
            }
            let (from, to) = match (self.fk(&a, &b), self.fk(&b, &a)) {
                (true, false) => (a.key, b.key),
                (false, true) => (b.key, a.key),
                _ => return Err(UNSUPPORTED),
            };
            scope.joins.push(BlockJoin { kind, from, to });
        }
        let block = self.local(query, select, &scope, BlockRole::Root)?;
        scope.check_order(&block, &self.children)?;
        Ok(block)
    }

    fn base(&mut self, factor: &TableFactor) -> Result<Input<'a>> {
        if self.tables.len() >= RelationPlan::MAX_SOURCES {
            return Err(UNSUPPORTED);
        }
        let relation = Relation::parse(self.catalog, factor)?;
        let occurrence = self.tables.len() as u8;
        self.tables.push(relation.table);
        Ok(Input {
            table: relation.table,
            qualifier: relation.qualifier().to_owned(),
            aliased: relation.alias.is_some(),
            occurrence,
            source: BlockSource::Base(occurrence),
            exports: Vec::new(),
        })
    }

    fn input(&mut self, factor: &TableFactor, role: BlockRole) -> Result<Input<'a>> {
        let TableFactor::Derived {
            lateral: false,
            subquery,
            sample: None,
            alias:
                Some(TableAlias {
                    name,
                    columns,
                    at: None,
                    ..
                }),
        } = factor
        else {
            return self.base(factor);
        };
        let alias = identifier(name)?;
        let select = select_shape(subquery)?;
        let [TableWithJoins { relation, joins }] = select.from.as_slice() else {
            return Err(UNSUPPORTED);
        };
        if !columns.is_empty()
            || !joins.is_empty()
            || self.children.len() == 2
            || self.children.iter().any(|b| b.role == role)
        {
            return Err(UNSUPPORTED);
        }
        let mut scope = Scope::new(self.base(relation)?);
        // TOP precedes local predicates, OFFSET/FETCH follow them. Resolve the
        // entire child before entering the next input or the outer WHERE.
        let top = paging::begin(self.catalog, subquery, select, &mut self.binds)?;
        let mut child = self.local(subquery, select, &scope, role)?;
        child.bounds = paging::bounds(subquery, top, &mut self.binds)?;
        match role {
            BlockRole::Parent
                if child.bounds.is_some()
                    && child.order.iter().all(|o| {
                        child
                            .outputs
                            .iter()
                            .any(|v| v.value == BlockValue::Field(o.field))
                    }) =>
            {
                scope.check_order(&child, &[])?;
            }
            BlockRole::Filtered
                if child.bounds.is_none()
                    && child.order.is_empty()
                    && !child.predicates.is_empty() => {}
            _ => return Err(UNSUPPORTED),
        }
        let mut input = scope.inputs.remove(0);
        input.qualifier = alias.to_owned();
        input.aliased = true;
        input.exports = child.outputs.clone();
        self.children.push(child);
        input.source = BlockSource::Derived(self.children.len() as u8);
        Ok(input)
    }

    fn fk(&self, a: &Field, b: &Field) -> bool {
        let id = |f: &Field| [self.tables[f.base.0 as usize].id, f.base.1];
        self.catalog.joins().contains(&(id(a), id(b)))
    }

    fn local(
        &mut self,
        query: &Query,
        select: &Select,
        scope: &Scope<'_>,
        role: BlockRole,
    ) -> Result<SelectBlock> {
        let mut outputs: Vec<BlockOutput> = Vec::new();
        let mut implicit = Vec::new();
        let depth = if role == BlockRole::Root { 1 } else { 2 };
        for item in &select.projection {
            self.binds.budget.charge(depth)?;
            let (expr, alias) = relational::projection(item)?;
            let (output, origin) = if let Expr::Subquery(child) = expr {
                if role != BlockRole::Root || !scope.joins.is_empty() {
                    return Err(UNSUPPORTED);
                }
                (self.scalar(child, scope, alias.ok_or(UNSUPPORTED)?)?, None)
            } else {
                let Field {
                    key,
                    base,
                    mut column,
                } = scope.field(expr)?;
                if let Some(label) = alias {
                    column.name = label.to_owned();
                }
                let origin = (role == BlockRole::Root
                    && alias.is_none()
                    && matches!(expr, Expr::CompoundIdentifier(_)))
                .then_some(base.0);
                (
                    BlockOutput {
                        column,
                        value: BlockValue::Field(key),
                    },
                    origin,
                )
            };
            for (prior, old) in outputs.iter().zip(&implicit) {
                if output.column.name.eq_ignore_ascii_case(&prior.column.name)
                    && !matches!((origin, old), (Some(a), Some(b)) if a != *b)
                {
                    return Err("Ambiguous output label");
                }
            }
            implicit.push(origin);
            outputs.push(output);
        }
        let mut predicates = Vec::new();
        if let Some(filter) = &select.selection {
            predicates::resolve(scope, None, filter, &mut self.binds, &mut predicates, depth)?;
        }
        let order = scope.order(query, &outputs, &mut self.binds)?;
        Ok(SelectBlock {
            role,
            sources: scope.inputs.iter().map(|input| input.source).collect(),
            joins: scope.joins.clone(),
            outputs,
            predicates,
            order,
            bounds: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_allocator_shares_names_but_never_values_or_top_literals() {
        let params = (0..32)
            .map(|i| (format!("@p{i}"), BindValue::Int(Some(1))))
            .collect::<Vec<_>>();
        let mut all = Bindings::new(&params, true);
        for i in 0..32 {
            assert_eq!(all.named(&format!("@P{i}")).unwrap().0, i + 1);
        }
        assert_eq!(all.named("@p1").unwrap().0, 2);
        assert!(all.push(BindValue::Int(Some(1))).is_err());
        assert_eq!(all.finish().unwrap().len(), 32);

        let mut mixed = Bindings::new(&params[..31], true);
        assert_eq!(mixed.push(BindValue::Int(Some(1))).unwrap().0, 1);
        for (i, (name, _)) in params[..31].iter().enumerate() {
            assert_eq!(mixed.named(name).unwrap().0, i + 2);
        }
        assert!(mixed.push(BindValue::Int(Some(1))).is_err());
        assert_eq!(mixed.finish().unwrap().len(), 32);
    }
}
