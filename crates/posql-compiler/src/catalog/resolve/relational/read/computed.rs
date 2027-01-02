//! Format 9. A single typed subtree may appear either in SELECT or in a
//! predicate. Keep this bounded grammar separate from the format 7 aggregates.
use super::{
    BindValue, CatalogSnapshot, Column, Expr, ExprScope, Kind, Profile, Query, QueryPlan, Read,
    ReadId, ReadOp, RelationPlan, Resolver, SetExpr, Sources, projection,
};
use crate::{Result, UNSUPPORTED, function};
use posql_core::{DateUnit, JoinKind, ReadCmp};
use sqlparser::ast::{
    BinaryOperator as Op, CastKind, DataType, ExactNumberInfo, FunctionArg::Unnamed,
    FunctionArgExpr::Expr as Arg,
};

mod decimal;
mod dispatch;
pub(in crate::catalog) use dispatch::applies;

/// These routes share the same one-FK join and deterministic key envelope.
/// Only the expression route permits a computed projection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::catalog) enum Route {
    Expression,
    Collection,
}

pub(in crate::catalog) fn compile(
    catalog: &CatalogSnapshot,
    query: &Query,
    params: &[(String, BindValue)],
    timer: Profile,
    route: Route,
) -> Result<QueryPlan> {
    let select = crate::simple_select(query)?;
    let sources = Sources::parse(catalog, &select.from, 0)?;
    if select.top.is_some() || sources.joins.len() > 1 {
        return Err(UNSUPPORTED);
    }
    let mut resolver = Resolver::new(sources.scope(), params);
    for item in &select.projection {
        let (mut expr, alias) = projection(item)?;
        // Parentheses around a projected field neither alter its physical
        // origin nor restrict the set of types allowed for plain columns.
        let mut depth = 1;
        while let Expr::Nested(inner) = expr {
            resolver.binds.budget.charge(depth)?;
            depth += 1;
            expr = inner;
        }
        let (id, name) = match expr {
            Expr::Identifier(_) | Expr::CompoundIdentifier(_) => {
                let field = resolver.scope.field(expr)?;
                let id = resolver.resolved_field(field, depth)?;
                (id, alias.unwrap_or(&field.column.name))
            }
            _ if route == Route::Collection => return Err(UNSUPPORTED),
            _ => {
                let id = resolver.computed(expr, depth)?;
                if matches!(resolver.node(id).op, ReadOp::Slot(_) | ReadOp::Literal(_)) {
                    return Err(UNSUPPORTED);
                }
                (id, alias.unwrap_or(""))
            }
        };
        let node = resolver.node(id);
        if name.is_empty() && select.projection.len() != 1
            || resolver
                .columns
                .iter()
                .any(|c| c.name.eq_ignore_ascii_case(name))
        {
            return Err("Ambiguous output label");
        }
        resolver.columns.push(Column {
            name: name.to_owned(),
            kind: node.kind,
            nullable: node.nullable,
        });
        resolver.proof.outputs.push(id);
    }
    let mut joins = Vec::new();
    for (edge, on) in sources.bind(catalog, &mut resolver.binds)? {
        // Sources proves the registered FK. Reject additional ON predicates
        // instead of silently discarding them when emitting the equality.
        if !matches!(edge.kind, JoinKind::Inner | JoinKind::Left)
            || !matches!(on, crate::catalog::expr::Condition::Compare(..))
        {
            return Err(UNSUPPORTED);
        }
        joins.push(edge);
    }
    if let Some(filter) = &select.selection {
        resolver.proof.filter = Some(match route {
            Route::Expression => resolver.computed_filter(filter, 1)?,
            Route::Collection => resolver.collection_filter(filter, 1)?,
        });
    }
    resolver.order(query.order_by.as_ref())?;
    let tables: Vec<_> = sources.list.iter().map(|r| r.table).collect();
    let order = &resolver.proof.order;
    if order
        .iter()
        .any(|k| !tables[k.field.0 as usize].primary_key.contains(&k.field.1))
    {
        return Err(UNSUPPORTED);
    }
    // Keys of the root always matter. When a child owns the FK a single
    // parent may have many matching child rows, so its PK matters too.
    for (i, table) in tables.iter().enumerate() {
        if i == 0 || joins.iter().any(|edge| usize::from(edge.from.0) == i) {
            for &column in &table.primary_key {
                if !order.iter().any(|key| key.field == (i as u8, column)) {
                    return Err(UNSUPPORTED);
                }
            }
        }
    }
    let relation = RelationPlan {
        expression_read: route == Route::Expression,
        collection_read: route == Route::Collection,
        tables: tables.iter().map(|t| t.id).collect(),
        joins,
        set: None,
        grouped: false,
        distinct: false,
    };
    let read = Read {
        tables,
        relation,
        proof: resolver.proof,
        columns: resolver.columns,
        params: resolver.binds.finish()?,
        page: None,
    };
    timer.emit(|| read.emit(catalog))
}

fn unit(expr: &Expr) -> Result<DateUnit> {
    let Expr::Identifier(id) = expr else {
        return Err(UNSUPPORTED);
    };
    if id.quote_style.is_some() {
        return Err(UNSUPPORTED);
    }
    match id.value.to_ascii_lowercase().as_str() {
        "day" => Ok(DateUnit::Day),
        "month" => Ok(DateUnit::Month),
        "year" => Ok(DateUnit::Year),
        _ => Err(UNSUPPORTED),
    }
}

impl Resolver<'_, '_, '_, '_> {
    fn date_input(&mut self, expr: &Expr, depth: usize) -> Result<ReadId> {
        let id = self.computed(expr, depth)?;
        if !matches!(self.node(id).kind, Kind::Date | Kind::DateTime2(3)) {
            return Err(UNSUPPORTED);
        }
        Ok(id)
    }

    fn computed(&mut self, expr: &Expr, depth: usize) -> Result<ReadId> {
        match expr {
            Expr::Identifier(_)
            | Expr::CompoundIdentifier(_)
            | Expr::Value(_)
            | Expr::UnaryOp { .. } => {
                let id = self.scalar(expr, depth)?;
                if !matches!(
                    self.node(id).kind,
                    Kind::Int | Kind::Date | Kind::DateTime2(3) | decimal::D
                ) {
                    return Err(UNSUPPORTED);
                }
                return Ok(id);
            }
            _ => self.binds.budget.charge(depth)?,
        }
        let next = depth + 1;
        let (op, kind, nullable) = match expr {
            Expr::Nested(a) => return self.computed(a, next),
            Expr::Cast {
                kind: CastKind::Cast,
                expr: a,
                data_type: DataType::Decimal(ExactNumberInfo::PrecisionAndScale(12, 2)),
                format: None,
            } => self.decimal_cast(a, next)?,
            Expr::BinaryOp {
                op: op @ (Op::Plus | Op::Minus | Op::Multiply),
                left,
                right,
            } => {
                let a = self.computed(left, next)?;
                let b = self.computed(right, next)?;
                self.decimal_pair(op, a, b)?
            }
            Expr::Function(_)
                if let Ok([Unnamed(Arg(x)), Unnamed(Arg(y))]) = function(expr, "COALESCE") =>
            {
                self.decimal_fallback(x, y, next)?
            }

            Expr::Cast {
                kind: CastKind::Cast,
                expr: a,
                data_type: DataType::Date,
                format: None,
            } => self.calendar_date(a, next)?,
            Expr::Convert {
                is_try: false,
                expr: a,
                data_type: Some(DataType::Date),
                charset: None,
                target_before_value: true,
                styles,
            } if styles.is_empty() => self.calendar_date(a, next)?,
            Expr::Function(_)
                if let Ok([Unnamed(Arg(part)), Unnamed(Arg(x))]) = function(expr, "DATEPART") =>
            {
                let part = unit(part)?;
                let id = self.date_input(x, next)?;
                (
                    ReadOp::DatePart(part, id),
                    Kind::Int,
                    self.node(id).nullable,
                )
            }
            Expr::Function(_)
                if let Ok([Unnamed(Arg(part)), Unnamed(Arg(a)), Unnamed(Arg(b))]) =
                    function(expr, "DATEDIFF") =>
            {
                if unit(part)? != DateUnit::Day {
                    return Err(UNSUPPORTED);
                }
                let start = self.date_input(a, next)?;
                let end = self.date_input(b, next)?;
                (
                    ReadOp::DateDiffDay(start, end),
                    Kind::Int,
                    self.node(start).nullable || self.node(end).nullable,
                )
            }
            _ => return Err(UNSUPPORTED),
        };
        Ok(self.push(op, kind, nullable))
    }

    fn calendar_date(&mut self, expr: &Expr, depth: usize) -> Result<(ReadOp, Kind, bool)> {
        let id = self.computed(expr, depth)?;
        if self.node(id).kind != Kind::DateTime2(3) {
            return Err(UNSUPPORTED);
        }
        Ok((ReadOp::ToDate(id), Kind::Date, self.node(id).nullable))
    }

    fn computed_filter(&mut self, expr: &Expr, depth: usize) -> Result<ReadId> {
        self.binds.budget.charge(depth)?;
        let next = depth + 1;
        let (op, nullable) = match expr {
            Expr::Nested(a) => return self.computed_filter(a, next),
            Expr::BinaryOp {
                left,
                op: Op::And,
                right,
            } => {
                let a = self.computed_filter(left, next)?;
                let b = self.computed_filter(right, next)?;
                (
                    ReadOp::And(a, b),
                    self.node(a).nullable || self.node(b).nullable,
                )
            }
            Expr::BinaryOp { left, op, right } => {
                let cmp = match op {
                    Op::Eq => ReadCmp::Eq,
                    Op::NotEq => ReadCmp::Ne,
                    Op::Gt => ReadCmp::Gt,
                    Op::GtEq => ReadCmp::Ge,
                    Op::Lt => ReadCmp::Lt,
                    Op::LtEq => ReadCmp::Le,
                    _ => return Err(UNSUPPORTED),
                };
                let a = self.computed(left, next)?;
                let b = self.computed(right, next)?;
                if !decimal::comparable(self.node(a).kind, self.node(b).kind) {
                    return Err(UNSUPPORTED);
                }
                (
                    ReadOp::Compare(cmp, a, b),
                    self.node(a).nullable || self.node(b).nullable,
                )
            }
            Expr::IsNull(a) | Expr::IsNotNull(a) => {
                let id = self.computed(a, next)?;
                (
                    if matches!(expr, Expr::IsNull(_)) {
                        ReadOp::IsNull(id)
                    } else {
                        ReadOp::IsNotNull(id)
                    },
                    false,
                )
            }
            _ => return Err(UNSUPPORTED),
        };
        Ok(self.push(op, Kind::Bit, nullable))
    }
}
