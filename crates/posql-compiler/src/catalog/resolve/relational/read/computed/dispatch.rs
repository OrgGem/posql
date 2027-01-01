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

fn unwrapped(mut expr: &Expr) -> &Expr {
    while let Expr::Nested(inner) = expr {
        expr = inner;
    }
    expr
}

// Legacy comparisons admit COALESCE(d,d) when either side references
// a column. Parameter-only comparisons require the format 9 grammar.
fn bind_fallback_comparison(left: &Expr, right: &Expr) -> bool {
    let mut pending = vec![left, right];
    let mut fallback = false;
    while let Some(e) = pending.pop() {
        match unwrapped(e) {
            Expr::Identifier(id) if id.quote_style.is_none() && id.value.starts_with('@') => (),
            f if let Ok([Unnamed(Arg(a)), Unnamed(Arg(b))]) = function(f, "COALESCE") => {
                fallback = true;
                pending.extend([a, b]);
            }
            _ => return false,
        }
    }
    fallback
}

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
    let leaf = |x: &Expr| {
        let x = unwrapped(x);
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
    // Propagate numeric context through parentheses and fallback nodes.
    // COALESCE(d,d) alone and integer +/- still belong to the v8 resolver.
    let mut pending: Vec<_> = select
        .projection
        .iter()
        .filter_map(|i| projection(i).ok().map(|p| p.0))
        .chain(&select.selection)
        .map(|e| (e, false))
        .collect();
    while let Some((expr, numeric)) = pending.pop() {
        match expr {
            Expr::Nested(a) => pending.push((a, numeric)),
            Expr::IsNull(a) | Expr::IsNotNull(a) => {
                // Bare fields keep the old path. A computed fallback needs
                // the recursive predicate checker even without arithmetic.
                pending.push((a, function(unwrapped(a), "COALESCE").is_ok()));
            }
            Expr::BinaryOp {
                op: Op::Multiply, ..
            } => return true,
            Expr::BinaryOp { left, op, right } => {
                let numeric = matches!(op, Op::Plus | Op::Minus)
                    || matches!(
                        op,
                        Op::Eq | Op::NotEq | Op::Gt | Op::GtEq | Op::Lt | Op::LtEq
                    ) && (matches!(unwrapped(left), Expr::Function(_))
                        || matches!(unwrapped(right), Expr::Function(_)))
                        && bind_fallback_comparison(left, right);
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
                if numeric || leaf(a) == Some(Kind::Int) {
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
                pending.extend([(a, numeric), (b, numeric)]);
            }
            _ if numeric && leaf(expr) == Some(D) => return true,
            _ => (),
        }
    }
    false
}
