//! WHERE is a conjunction of typed comparisons or field null tests.
//! A bound integer may be NULL. A literal always gets a fresh, non-null slot.
use super::*;

pub(super) fn resolve(
    scope: &Scope<'_>,
    expr: &Expr,
    binds: &mut Bindings<'_>,
    out: &mut Vec<BlockPredicate>,
    depth: usize,
) -> Result<()> {
    binds.budget.charge(depth)?;
    match expr {
        Expr::Nested(inner) => return resolve(scope, inner, binds, out, depth + 1),
        Expr::BinaryOp {
            left,
            op: BinaryOperator::And,
            right,
        } => {
            resolve(scope, left, binds, out, depth + 1)?;
            return resolve(scope, right, binds, out, depth + 1);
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
    Ok(())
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
