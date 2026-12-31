//! WHERE is a conjunction of typed comparisons or field null tests.
//! A bound integer may be NULL. A literal always gets a fresh, non-null slot.
use super::*;

pub(super) fn resolve(
    scope: &Scope<'_>,
    parent: Option<&Scope<'_>>,
    expr: &Expr,
    binds: &mut Bindings<'_>,
    out: &mut Vec<BlockPredicate>,
    depth: usize,
) -> Result<Option<ScopeEdge>> {
    binds.budget.charge(depth)?;
    match expr {
        Expr::Nested(inner) => return resolve(scope, parent, inner, binds, out, depth + 1),
        Expr::BinaryOp {
            left,
            op: BinaryOperator::And,
            right,
        } => {
            let a = resolve(scope, parent, left, binds, out, depth + 1)?;
            let b = resolve(scope, parent, right, binds, out, depth + 1)?;
            return match (a, b) {
                (Some(_), Some(_)) => Err(UNSUPPORTED),
                _ => Ok(a.or(b)),
            };
        }
        Expr::BinaryOp { left, op, right } => {
            let cmp = match op {
                BinaryOperator::Eq => ReadCmp::Eq,
                BinaryOperator::NotEq => ReadCmp::Ne,
                BinaryOperator::Lt => ReadCmp::Lt,
                BinaryOperator::LtEq => ReadCmp::Le,
                BinaryOperator::Gt => ReadCmp::Gt,
                BinaryOperator::GtEq => ReadCmp::Ge,
                _ => return Err(UNSUPPORTED),
            };
            // An explicitly qualified parent field is visible only in one
            // mandatory equality. Other atoms must resolve locally.
            if let Some(parent) = parent
                && cmp == ReadCmp::Eq
            {
                for (outer, inner) in [(left, right), (right, left)] {
                    if matches!(outer.as_ref(), Expr::CompoundIdentifier(_))
                        && let Ok(pk) = parent.field(outer)
                    {
                        binds.budget.charge(depth + 1)?;
                        binds.budget.charge(depth + 1)?;
                        return Ok(Some(ScopeEdge {
                            from: scope.field(inner)?.base,
                            to: pk.base,
                        }));
                    }
                }
            }
            let a = atom(scope, left, binds, depth + 1)?;
            let b = atom(scope, right, binds, depth + 1)?;
            if !matches!(a, BlockAtom::Field(_)) && !matches!(b, BlockAtom::Field(_)) {
                return Err(UNSUPPORTED);
            }
            out.push(BlockPredicate::Compare(cmp, a, b));
        }
        Expr::IsNull(arg) | Expr::IsNotNull(arg) => {
            binds.budget.charge(depth + 1)?;
            out.push(BlockPredicate::IsNull {
                field: scope.field(arg)?.key,
                negated: matches!(expr, Expr::IsNotNull(_)),
            });
        }
        _ => return Err(UNSUPPORTED),
    }
    Ok(None)
}

fn atom(
    scope: &Scope<'_>,
    expr: &Expr,
    binds: &mut Bindings<'_>,
    depth: usize,
) -> Result<BlockAtom> {
    binds.budget.charge(depth)?;
    match expr {
        Expr::Identifier(id) if id.quote_style.is_none() && id.value.starts_with('@') => {
            Ok(BlockAtom::Slot(binds.value(expr)?.0))
        }
        Expr::Identifier(_) | Expr::CompoundIdentifier(_) => {
            let f = scope.field(expr)?;
            if f.column.kind != Kind::Int {
                return Err(UNSUPPORTED);
            }
            Ok(BlockAtom::Field(f.key))
        }
        Expr::Value(v) if matches!(v.value, sqlparser::ast::Value::Placeholder(_)) => {
            Err(UNSUPPORTED)
        }
        _ => Ok(BlockAtom::Literal(binds.value(expr)?.0)),
    }
}
