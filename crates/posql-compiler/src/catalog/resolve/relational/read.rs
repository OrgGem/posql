//! Format 7 composable reads. AST enters the resolver only. PostgreSQL text
//! and typed output provenance are both derived from the same bounded arena.
mod emit;
mod expressions;

use super::{Bindings, ExprScope, Sources, Visible, identifier, order_terms, projection};
use crate::catalog::{Budget, profile::Profile};
use crate::{Result, UNSUPPORTED};
use posql_catalog::{CatalogSnapshot, Table};
use posql_core::{
    BindValue, Column, JoinKind, Kind, PageOrder, QueryPlan, ReadField, ReadId, ReadNode, ReadOp,
    ReadProof, RelationPlan,
};
use sqlparser::ast::{BinaryOperator, Expr, InTarget, OrderBy, Query, Select, SetExpr, Value};

/// Dispatch is structural. Existing query families retain their checked
/// grammars, including the established single-arm typed CASE and NOT IN.
pub(in crate::catalog) fn applies(query: &Query) -> bool {
    let SetExpr::Select(select) = query.body.as_ref() else {
        return false;
    };
    query.with.is_none()
        && (select.selection.as_ref().is_some_and(extended)
            || select.projection.iter().any(|item| {
                projection(item).is_ok_and(|(e, _)| {
                    matches!(e, Expr::Case { conditions, .. }
                    if conditions.len() > 1 || conditions.iter().any(|c| extended(&c.condition)))
                })
            }))
}

// Only traverse boolean operators supported by the grammar. Very deep
// expressions must still be rejected by the shared expression budget.
fn extended(expr: &Expr) -> bool {
    let mut pending = vec![expr];
    while let Some(e) = pending.pop() {
        match e {
            Expr::Nested(arg) | Expr::UnaryOp { expr: arg, .. } => pending.push(arg),
            Expr::BinaryOp {
                left,
                op: BinaryOperator::And | BinaryOperator::Or,
                right,
            } => {
                pending.extend([left.as_ref(), right.as_ref()]);
            }
            Expr::BinaryOp {
                left,
                op: BinaryOperator::Eq,
                right,
            } if integer_constant(left) && integer_constant(right) => return true,
            Expr::In {
                target: InTarget::List(items),
                negated: false,
                ..
            } if items.len() > 16 => return true,
            _ => {}
        }
    }
    false
}

fn integer_constant(expr: &Expr) -> bool {
    matches!(expr, Expr::Value(v) if matches!(v.value, Value::Number(_, false)))
        || matches!(
            expr,
            Expr::UnaryOp {
                op: sqlparser::ast::UnaryOperator::Minus,
                ..
            }
        )
}

pub(in crate::catalog) fn compile(
    catalog: &CatalogSnapshot,
    query: &Query,
    params: &[(String, BindValue)],
    timer: Profile,
) -> Result<QueryPlan> {
    let SetExpr::Select(select) = crate::query_body(query)? else {
        return Err(UNSUPPORTED);
    };
    if select.top.is_some()
        || query.fetch.is_some()
        || query.limit_clause.is_some()
        || select.distinct.is_some()
        || select.having.is_some()
        || !crate::validate_select(select)?.is_empty()
    {
        return Err(UNSUPPORTED);
    }
    let sources = Sources::parse(catalog, &select.from, 0)?;
    let read = Resolver::new(sources.scope(), params).resolve(catalog, &sources, select, query)?;
    timer.emit(|| read.emit(catalog))
}

struct Resolver<'a, 's, 'q, 'p> {
    scope: Visible<'s, 'a, 'q>,
    binds: Bindings<'p>,
    proof: ReadProof,
    columns: Vec<Column>,
}

struct Read<'a> {
    tables: Vec<&'a Table>,
    relation: RelationPlan,
    proof: ReadProof,
    columns: Vec<Column>,
    params: Vec<BindValue>,
}

impl<'a, 's, 'q, 'p> Resolver<'a, 's, 'q, 'p> {
    fn new(scope: Visible<'s, 'a, 'q>, params: &'p [(String, BindValue)]) -> Self {
        Self {
            scope,
            binds: Bindings::new(params, true),
            columns: Vec::new(),
            proof: ReadProof {
                nodes: Vec::new(),
                outputs: Vec::new(),
                filter: None,
                groups: Vec::new(),
                having: None,
                order: Vec::new(),
            },
        }
    }

    fn resolve(
        mut self,
        catalog: &CatalogSnapshot,
        sources: &Sources<'a, 'q>,
        select: &Select,
        query: &Query,
    ) -> Result<Read<'a>> {
        for item in &select.projection {
            let (expr, alias) = projection(item)?;
            let (output, name) = if matches!(expr, Expr::Case { .. }) {
                (self.case(expr)?, alias.unwrap_or(""))
            } else {
                let field = self.scope.field(expr)?;
                (self.field(expr, 1)?, alias.unwrap_or(&field.column.name))
            };
            if name.is_empty() && select.projection.len() != 1
                || self
                    .columns
                    .iter()
                    .any(|c| c.name.eq_ignore_ascii_case(name))
            {
                return Err("Ambiguous output label");
            }
            let node = self.node(output);
            self.columns.push(Column {
                name: name.to_owned(),
                kind: node.kind,
                nullable: node.nullable,
            });
            self.proof.outputs.push(output);
        }
        let mut joins = Vec::new();
        for (edge, on) in sources.bind(catalog, &mut self.binds)? {
            // Sources::bind proves this direct equality is exactly the
            // declared FK edge. Do not discard any additional ON predicate.
            if !matches!(edge.kind, JoinKind::Inner | JoinKind::Left)
                || !matches!(on, crate::catalog::expr::Condition::Compare(..))
            {
                return Err(UNSUPPORTED);
            }
            joins.push(edge);
        }
        if let Some(expr) = &select.selection {
            self.proof.filter = Some(self.condition(expr, 1)?);
        }
        self.order(query.order_by.as_ref())?;
        let tables: Vec<_> = sources.list.iter().map(|r| r.table).collect();
        let relation = RelationPlan {
            tables: tables.iter().map(|t| t.id).collect(),
            joins,
            set: None,
            grouped: false,
            distinct: false,
        };
        if !relation.valid_shape() {
            return Err(UNSUPPORTED);
        }
        Ok(Read {
            tables,
            relation,
            proof: self.proof,
            columns: self.columns,
            params: self.binds.finish()?,
        })
    }

    fn order(&mut self, order: Option<&OrderBy>) -> Result<()> {
        for (expr, descending) in order_terms(order, &mut self.binds)? {
            let field = self.sort_field(expr)?;
            if self.proof.order.iter().any(|o| o.field == field) {
                return Err(UNSUPPORTED);
            }
            self.proof.order.push(PageOrder { field, descending });
        }
        Ok(())
    }

    fn sort_field(&self, expr: &Expr) -> Result<ReadField> {
        if let Expr::Identifier(id) = expr {
            let label = identifier(id)?;
            if let Some(index) = self
                .columns
                .iter()
                .position(|c| c.name.eq_ignore_ascii_case(label))
            {
                let node = self.node(self.proof.outputs[index]);
                let ReadOp::Field(key) = node.op else {
                    return Err(UNSUPPORTED);
                };
                if node.kind != Kind::Int
                    || (self
                        .scope
                        .list
                        .iter()
                        .any(|r| r.table.column(label).is_some())
                        && self.scope.field(expr)?.id() != key)
                {
                    return Err(UNSUPPORTED);
                }
                return Ok(key);
            }
        }
        let field = self.scope.field(expr)?;
        (field.column.kind == Kind::Int)
            .then_some(field.id())
            .ok_or(UNSUPPORTED)
    }

    fn push(&mut self, op: ReadOp, kind: Kind, nullable: bool) -> ReadId {
        let id = self.proof.nodes.len();
        self.proof.nodes.push(ReadNode { op, kind, nullable });
        id
    }

    fn node(&self, id: ReadId) -> &ReadNode {
        &self.proof.nodes[id]
    }
}
