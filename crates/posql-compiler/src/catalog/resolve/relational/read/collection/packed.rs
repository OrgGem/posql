//! OPENJSON is allowed only as a private, one-column membership source.
//! No JSON string, accepted alias, or path is interpolated in the SQL.
use super::super::{Budget, ExprScope, identifier};
use super::{BindValue, Expr, Kind, Query, ReadId, ReadOp, Resolver, SetExpr, Value};
use crate::{Result, UNSUPPORTED};
use sqlparser::ast::{BinaryOperator as Op, DataType, SelectItem, TableFactor, TableWithJoins};

pub(super) fn source(query: &Query) -> bool {
    matches!(query.body.as_ref(), SetExpr::Select(s)
        if s.from.iter().any(|from|
            matches!(from.relation, TableFactor::OpenJsonTable { .. })
            || from.joins.iter().any(|join| matches!(join.relation, TableFactor::OpenJsonTable { .. }))))
}

struct Bag<'a> {
    qualifier: &'a str,
    column: &'a str,
    parameter: &'a str,
}

impl<'a> Bag<'a> {
    fn parse(from: &'a [TableWithJoins]) -> Result<Self> {
        let [
            TableWithJoins {
                relation:
                    TableFactor::OpenJsonTable {
                        json_expr: Expr::Identifier(parameter),
                        json_path: None,
                        columns,
                        alias: Some(alias),
                    },
                joins,
            },
        ] = from
        else {
            return Err(UNSUPPORTED);
        };
        let [column] = columns.as_slice() else {
            return Err(UNSUPPORTED);
        };
        if !joins.is_empty()
            || parameter.quote_style.is_some()
            || !alias.columns.is_empty()
            || alias.at.is_some()
            || column.r#type != DataType::Int(None)
            || column.path.as_deref() != Some("$")
            || column.as_json
        {
            return Err(UNSUPPORTED);
        }
        Ok(Self {
            qualifier: identifier(&alias.name)?,
            column: identifier(&column.name)?,
            parameter: &parameter.value,
        })
    }

    fn check_ref(&self, expr: &Expr) -> Result<()> {
        if let Expr::CompoundIdentifier(parts) = expr
            && let [q, c] = parts.as_slice()
            && self.qualifier.eq_ignore_ascii_case(identifier(q)?)
            && self.column.eq_ignore_ascii_case(identifier(c)?)
        {
            Ok(())
        } else {
            Err(UNSUPPORTED)
        }
    }
}

fn unwrap<'a>(
    mut expr: &'a Expr,
    budget: &mut Budget,
    mut depth: usize,
) -> Result<(&'a Expr, usize)> {
    while let Expr::Nested(inner) = expr {
        budget.charge(depth)?;
        depth += 1;
        expr = inner;
    }
    budget.charge(depth)?;
    Ok((expr, depth + 1))
}

impl Resolver<'_, '_, '_, '_> {
    pub(super) fn packed(
        &mut self,
        column: Option<&Expr>,
        query: &Query,
        negated: bool,
        depth: usize,
    ) -> Result<ReadId> {
        // Count occurrences, including repeated uses of one RPC variable.
        if self
            .proof
            .nodes
            .iter()
            .filter(|n| matches!(n.op, ReadOp::IntList { .. }))
            .count()
            >= 2
        {
            return Err(UNSUPPORTED);
        }
        let select = crate::simple_select(query)?;
        if query.order_by.is_some() || select.top.is_some() {
            return Err(UNSUPPORTED);
        }
        let next = depth + usize::from(negated);
        let bag = Bag::parse(&select.from)?;
        if self
            .scope
            .list
            .iter()
            .any(|r| r.qualifier().eq_ignore_ascii_case(bag.qualifier))
        {
            return Err(UNSUPPORTED);
        }
        let [SelectItem::UnnamedExpr(item)] = select.projection.as_slice() else {
            return Err(UNSUPPORTED);
        };
        self.binds.budget.charge(next)?; // subquery
        let (item, _) = unwrap(item, &mut self.binds.budget, next + 1)?;
        let (field, one) = match (column, &select.selection) {
            (Some(field), None) => {
                bag.check_ref(item)?;
                (self.list_field(field, next)?, None)
            }
            (None, Some(condition)) if matches!(item, Expr::Value(v) if matches!(&v.value,Value::Number(n,false) if n=="1")) =>
            {
                // The structural one precedes the JSON parameter in T-SQL.
                let one = self.binds.push(BindValue::Int(Some(1)))?.0;
                (self.correlated_field(&bag, condition, next + 1)?, Some(one))
            }
            _ => return Err(UNSUPPORTED),
        };
        self.binds.budget.charge(next + 1)?;
        let slot = self.binds.named(bag.parameter)?.0;
        posql_core::int_list(&self.binds.values[slot - 1]).ok_or(UNSUPPORTED)?;
        self.membership(
            ReadOp::IntList { field, slot, one },
            one.is_none(),
            negated,
            depth,
        )
    }

    /// Accept only j.v = o.c OR (j.v IS NULL AND o.c IS NULL).
    /// Resolve both outer references independently and require the same
    /// occurrence. Each must be qualified to avoid inner-column capture.
    fn correlated_field(
        &mut self,
        bag: &Bag<'_>,
        condition: &Expr,
        depth: usize,
    ) -> Result<ReadId> {
        let budget = &mut self.binds.budget;
        let (expr, next) = unwrap(condition, budget, depth)?;
        let Expr::BinaryOp {
            left,
            op: Op::Or,
            right,
        } = expr
        else {
            return Err(UNSUPPORTED);
        };
        let (cmp, cmp_depth) = unwrap(left, budget, next)?;
        let (both, both_depth) = unwrap(right, budget, next)?;
        let Expr::BinaryOp {
            left,
            op: Op::Eq,
            right,
        } = cmp
        else {
            return Err(UNSUPPORTED);
        };
        bag.check_ref(unwrap(left, budget, cmp_depth)?.0)?;
        let (outer, _) = unwrap(right, budget, cmp_depth)?;
        let Expr::BinaryOp {
            left,
            op: Op::And,
            right,
        } = both
        else {
            return Err(UNSUPPORTED);
        };
        let (left, left_depth) = unwrap(left, budget, both_depth)?;
        let (right, right_depth) = unwrap(right, budget, both_depth)?;
        let (Expr::IsNull(x), Expr::IsNull(y)) = (left, right) else {
            return Err(UNSUPPORTED);
        };
        bag.check_ref(unwrap(x, budget, left_depth)?.0)?;
        let (other, _) = unwrap(y, budget, right_depth)?;
        let field = self.scope.field(outer)?;
        if !matches!(outer, Expr::CompoundIdentifier(_))
            || !matches!(other, Expr::CompoundIdentifier(_))
            || field.column.kind != Kind::Int
            || self.scope.field(other)?.id() != field.id()
        {
            return Err(UNSUPPORTED);
        }
        self.resolved_field(field, depth)
    }
}
