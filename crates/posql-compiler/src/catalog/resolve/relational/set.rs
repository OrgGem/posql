//! Each operand owns its name scope. Occurrences, bind slots and both
//! expression budgets are statement-wide even when the aliases coincide.
use super::super::typed::same_or_wider;
use super::{
    Bindings, Emitter, ExprScope, FieldRef, Sort, SortBy, Sources, identifier, order_terms,
    orderable, projection,
};
use crate::catalog::expr::{Condition, pg_type};
use crate::{Result, UNSUPPORTED};
use posql_catalog::{CatalogSnapshot, Table};
use posql_core::{BindValue, Column, ComputeOp, OutputOrigin, QueryPlan, RelationPlan, SetOp};
use sqlparser::ast::{Expr, OrderBy, SetExpr, SetOperator, SetQuantifier};
use std::fmt::Write;

struct Branch<'a> {
    table: &'a Table,
    fields: Vec<(FieldRef<'a>, String)>,
    filter: Option<Condition<'a>>,
}

impl<'a> Branch<'a> {
    fn resolve(
        catalog: &'a CatalogSnapshot,
        expr: &SetExpr,
        index: u8,
        binds: &mut Bindings<'_>,
    ) -> Result<Self> {
        let SetExpr::Select(select) = expr else {
            return Err(UNSUPPORTED);
        };
        if select.top.is_some()
            || select.distinct.is_some()
            || select.having.is_some()
            || !crate::validate_select(select)?.is_empty()
        {
            return Err(UNSUPPORTED);
        }
        let sources = Sources::parse(catalog, &select.from, index)?;
        let [source] = sources.list.as_slice() else {
            return Err(UNSUPPORTED);
        };
        let scope = sources.scope();
        let mut fields: Vec<(FieldRef, String)> = Vec::with_capacity(select.projection.len());
        for item in &select.projection {
            binds.budget.charge(1)?;
            let (expr, alias) = projection(item)?;
            let field = scope.field(expr)?;
            let label = alias.unwrap_or(&field.column.name);
            if !orderable(field.column.kind)
                || fields
                    .iter()
                    .any(|(_, name)| name.eq_ignore_ascii_case(label))
            {
                return Err(UNSUPPORTED);
            }
            fields.push((field, label.to_owned()));
        }
        let filter = select
            .selection
            .as_ref()
            .map(|e| scope.condition(e, binds, 1))
            .transpose()?;
        Ok(Self {
            table: source.table,
            fields,
            filter,
        })
    }

    fn emit(&self, out: &mut Emitter, index: u8) -> Result<()> {
        out.sql.push_str("SELECT ");
        for (i, ((field, _), column)) in self.fields.iter().zip(&out.columns).enumerate() {
            if i > 0 {
                out.sql.push_str(", ");
            }
            let widen = field.column.kind != column.kind;
            if widen {
                out.budget.charge(1)?;
            }
            out.budget.charge(if widen { 2 } else { 1 })?;
            field.emit(&mut out.sql, &mut out.inputs);
            if widen {
                out.sql.push_str("::");
                pg_type(&mut out.sql, column.kind);
            }
            write!(out.sql, r#" AS "v{i}""#).unwrap();
        }
        write!(out.sql, " FROM ONLY {} AS t{index}", self.table.quoted()).unwrap();
        out.filter(self.filter.as_ref())
    }
}

pub(super) struct BoundSet<'a> {
    left: Branch<'a>,
    right: Branch<'a>,
    op: SetOp,
    columns: Vec<Column>,
    order: Vec<Sort<'a>>,
}

impl<'a> BoundSet<'a> {
    pub fn resolve(
        catalog: &'a CatalogSnapshot,
        expr: &SetExpr,
        order: Option<&OrderBy>,
        binds: &mut Bindings<'_>,
    ) -> Result<Self> {
        let SetExpr::SetOperation {
            op,
            set_quantifier,
            left,
            right,
        } = expr
        else {
            return Err(UNSUPPORTED);
        };
        let op = match (op, set_quantifier) {
            (SetOperator::Union, SetQuantifier::None) => SetOp::Union,
            (SetOperator::Union, SetQuantifier::All) => SetOp::UnionAll,
            (SetOperator::Except, SetQuantifier::None) => SetOp::Except,
            (SetOperator::Intersect, SetQuantifier::None) => SetOp::Intersect,
            _ => return Err(UNSUPPORTED),
        };
        let left = Branch::resolve(catalog, left, 0, binds)?;
        let right = Branch::resolve(catalog, right, 1, binds)?;
        if left.fields.len() != right.fields.len() {
            return Err(UNSUPPORTED);
        }
        let mut columns = Vec::with_capacity(left.fields.len());
        for ((l, name), (r, _)) in left.fields.iter().zip(&right.fields) {
            let kind = same_or_wider(l.column.kind, r.column.kind)?;
            let nullable = l.column.nullable
                || (matches!(op, SetOp::Union | SetOp::UnionAll) && r.column.nullable);
            columns.push(Column {
                name: name.to_owned(),
                kind,
                nullable,
            });
        }
        let mut sorts: Vec<Sort> = Vec::new();
        for (expr, descending) in order_terms(order, binds)? {
            let Expr::Identifier(name) = expr else {
                return Err(UNSUPPORTED);
            };
            let label = identifier(name)?;
            let i = columns
                .iter()
                .position(|c| c.name.eq_ignore_ascii_case(label))
                .ok_or(UNSUPPORTED)?;
            if sorts
                .iter()
                .any(|s| matches!(s.key,SortBy::Projection(j) if i==j))
            {
                return Err(UNSUPPORTED);
            }
            sorts.push(Sort {
                key: SortBy::Projection(i),
                descending,
                nullable: columns[i].nullable,
            });
        }
        Ok(Self {
            left,
            right,
            op,
            columns,
            order: sorts,
        })
    }

    pub fn emit(
        self,
        catalog: &CatalogSnapshot,
        params: Vec<BindValue>,
    ) -> Result<(QueryPlan, super::Budget)> {
        let relation = RelationPlan {
            expression_read: false,
            collection_read: false,
            tables: vec![self.left.table.id, self.right.table.id],
            joins: Vec::new(),
            set: Some(self.op),
            grouped: false,
            distinct: false,
        };
        let mut out = Emitter {
            columns: self.columns,
            ..Emitter::default()
        };
        for ((l, _), (r, _)) in self.left.fields.iter().zip(&self.right.fields) {
            let col = &out.columns[out.outputs.len()];
            out.outputs.push(OutputOrigin::Computed {
                op: ComputeOp::Set,
                kind: col.kind,
                nullable: col.nullable,
                columns: vec![l.id(), r.id()],
                slots: Vec::new(),
            });
        }
        self.left.emit(&mut out, 0)?;
        out.sql.push_str(match self.op {
            SetOp::Union => " UNION ",
            SetOp::UnionAll => " UNION ALL ",
            SetOp::Except => " EXCEPT ",
            SetOp::Intersect => " INTERSECT ",
        });
        self.right.emit(&mut out, 1)?;
        out.order(&self.order)?;
        out.finish(catalog, relation, params, None)
    }
}
