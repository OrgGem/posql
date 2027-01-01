// Only the shape, snapshot and declared types decide the route. Do not
// inspect bind values or retry a failed statement using another grammar.
use super::decimal::{D, is_zero};
use super::{
    BindValue, CatalogSnapshot, Expr, ExprScope, Kind, Op, Query, SetExpr, Sources, function,
    projection,
};
use sqlparser::ast::{
    DataType, ExactNumberInfo, FunctionArg::Unnamed, FunctionArgExpr::Expr as Arg, Value,
};

pub(in crate::catalog) fn applies(
    catalog: &CatalogSnapshot,
    query: &Query,
    params: &[(String, BindValue)],
) -> bool {
    let SetExpr::Select(select) = query.body.as_ref() else {
        return false;
    };
    if query.with.is_some() {
        return false;
    }
    let Ok(sources) = Sources::parse(catalog, &select.from, 0) else {
        return false;
    };
    let scope = sources.scope();
    let leaf = |mut x: &Expr| {
        while let Expr::Nested(inner) = x {
            x = inner;
        }
        match x {
            Expr::Identifier(id) if id.quote_style.is_none() && id.value.starts_with('@') => params
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(&id.value))
                .map(|(_, v)| v.kind()),
            Expr::Value(v) if matches!(v.value, Value::Number(_, false)) => Some(Kind::Int),
            Expr::UnaryOp { .. } => Some(Kind::Int),
            _ => scope.field(x).ok().map(|f| f.column.kind),
        }
    };
    // Propagate arithmetic context through parentheses and fallback nodes.
    // COALESCE(d,d) alone and integer +/- still belong to the v8 resolver.
    let mut pending: Vec<_> = select
        .projection
        .iter()
        .filter_map(|i| projection(i).ok().map(|p| p.0))
        .chain(&select.selection)
        .map(|e| (e, false))
        .collect();
    while let Some((expr, arithmetic)) = pending.pop() {
        match expr {
            Expr::Nested(a) | Expr::IsNull(a) | Expr::IsNotNull(a) => pending.push((a, arithmetic)),
            Expr::BinaryOp {
                op: Op::Multiply, ..
            } => return true,
            Expr::BinaryOp { left, op, right } => {
                let numeric = matches!(op, Op::Plus | Op::Minus);
                pending.extend([(left.as_ref(), numeric), (right.as_ref(), numeric)]);
            }
            Expr::Cast {
                data_type: DataType::Date,
                ..
            }
            | Expr::Convert {
                data_type: Some(DataType::Date),
                ..
            } => return true,
            Expr::Cast {
                data_type: DataType::Decimal(ExactNumberInfo::PrecisionAndScale(12, 2)),
                expr: a,
                ..
            } => {
                if arithmetic || leaf(a) == Some(Kind::Int) {
                    return true;
                }
                pending.push((a, false));
            }
            Expr::Function(_)
                if function(expr, "DATEPART").is_ok() || function(expr, "DATEDIFF").is_ok() =>
            {
                return true;
            }
            Expr::Function(_)
                if let Ok([Unnamed(Arg(a)), Unnamed(Arg(b))]) = function(expr, "COALESCE") =>
            {
                if function(a, "SUM").is_ok() {
                    continue;
                }
                if is_zero(b) {
                    return true;
                }
                pending.extend([(a, arithmetic), (b, arithmetic)]);
            }
            _ if arithmetic && leaf(expr) == Some(D) => return true,
            _ => (),
        }
    }
    false
}
