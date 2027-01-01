//! Format 9. A single typed subtree may appear either in SELECT or in a
//! predicate. Keep this bounded grammar separate from the format 7 aggregates.
use super::{
    BindValue, CatalogSnapshot, Column, Expr, ExprScope, Kind, Profile, Query, QueryPlan, Read,
    ReadId, ReadOp, RelationPlan, Resolver, SetExpr, Sources, projection,
};
use crate::{Result, UNSUPPORTED, function};
use posql_core::{DateUnit, ReadCmp};
use sqlparser::ast::{
    BinaryOperator as Op, CastKind, DataType, FunctionArg::Unnamed, FunctionArgExpr::Expr as Arg,
};

pub(in crate::catalog) fn applies(query: &Query) -> bool {
    let SetExpr::Select(select) = query.body.as_ref() else {
        return false;
    };
    if query.with.is_some() {
        return false;
    }
    let mut pending: Vec<_> = select
        .projection
        .iter()
        .filter_map(|i| projection(i).ok().map(|p| p.0))
        .chain(&select.selection)
        .collect();
    while let Some(expr) = pending.pop() {
        match expr {
            Expr::Nested(a) | Expr::IsNull(a) | Expr::IsNotNull(a) => pending.push(a),
            Expr::BinaryOp { left, right, .. } => pending.extend([left.as_ref(), right.as_ref()]),
            Expr::Cast {
                data_type: DataType::Date,
                ..
            }
            | Expr::Convert {
                data_type: Some(DataType::Date),
                ..
            } => return true,
            Expr::Function(_)
                if function(expr, "DATEPART").is_ok() || function(expr, "DATEDIFF").is_ok() =>
            {
                return true;
            }
            _ => (),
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
    let select = crate::simple_select(query)?;
    let sources = Sources::parse(catalog, &select.from, 0)?;
    if select.top.is_some() || !sources.joins.is_empty() {
        return Err(UNSUPPORTED);
    }
    let mut resolver = Resolver::new(sources.scope(), params);
    for item in &select.projection {
        let (expr, alias) = projection(item)?;
        let id = resolver.computed(expr, 1)?;
        let node = resolver.node(id);
        let name = match node.op {
            ReadOp::Field(_) => alias.unwrap_or(&resolver.scope.field(expr)?.column.name),
            ReadOp::Slot(_) | ReadOp::Literal(_) => return Err(UNSUPPORTED),
            _ => alias.unwrap_or(""),
        };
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
    if let Some(filter) = &select.selection {
        resolver.proof.filter = Some(resolver.computed_filter(filter, 1)?);
    }
    resolver.order(query.order_by.as_ref())?;
    let tables: Vec<_> = sources.list.iter().map(|r| r.table).collect();
    let order = &resolver.proof.order;
    if order
        .iter()
        .any(|k| !tables[k.field.0 as usize].primary_key.contains(&k.field.1))
        || tables[0]
            .primary_key
            .iter()
            .any(|&id| !order.iter().any(|k| k.field == (0, id)))
    {
        return Err(UNSUPPORTED);
    }
    let relation = RelationPlan {
        tables: tables.iter().map(|t| t.id).collect(),
        joins: Vec::new(),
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
            | Expr::UnaryOp { .. } => return self.scalar(expr, depth),
            _ => self.binds.budget.charge(depth)?,
        }
        let next = depth + 1;
        let (op, kind, nullable) = match expr {
            Expr::Nested(a) => return self.computed(a, next),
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
                if self.node(a).kind != Kind::Int || self.node(b).kind != Kind::Int {
                    return Err(UNSUPPORTED);
                }
                (
                    ReadOp::Compare(cmp, a, b),
                    self.node(a).nullable || self.node(b).nullable,
                )
            }
            Expr::IsNull(a) | Expr::IsNotNull(a) => {
                let id = self.computed(a, next)?;
                if !matches!(
                    self.node(id).kind,
                    Kind::Int | Kind::Date | Kind::DateTime2(3)
                ) {
                    return Err(UNSUPPORTED);
                }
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
