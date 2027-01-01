use super::{BindValue, Expr, Kind, Op, ReadId, ReadOp, Resolver, Result, UNSUPPORTED};
use posql_core::Value;
use sqlparser::ast::Value as Literal;

// The exact type matrix is deliberately closed. No precision reduction or
// rounding is admissible, even when the current value would fit.
pub(super) const D: Kind = Kind::Decimal {
    precision: 12,
    scale: 2,
};
const ZERO: Kind = Kind::Decimal {
    precision: 1,
    scale: 1,
};
pub(super) fn is_zero(expr: &Expr) -> bool {
    matches!(expr, Expr::Value(v) if matches!(&v.value,Literal::Number(n,false) if n=="0.0"))
}

pub(super) fn comparable(a: Kind, b: Kind) -> bool {
    match (a, b) {
        (Kind::Int, Kind::Int) => true,
        (Kind::Decimal { scale: s, .. }, Kind::Decimal { scale: t, .. }) => s == t,
        _ => false,
    }
}

type Node = (ReadOp, Kind, bool);

impl Resolver<'_, '_, '_, '_> {
    pub(super) fn decimal_cast(&mut self, expr: &Expr, depth: usize) -> Result<Node> {
        let id = self.computed(expr, depth)?;
        if self.node(id).kind != Kind::Int {
            return Err(UNSUPPORTED);
        }
        Ok((ReadOp::ToDecimal(id), D, self.node(id).nullable))
    }

    pub(super) fn decimal_pair(&self, op: &Op, a: ReadId, b: ReadId) -> Result<Node> {
        let left = self.node(a);
        let right = self.node(b);
        let (op, precision, scale) = match (op, left.kind, right.kind) {
            (Op::Plus, D, D) => (ReadOp::DecimalAdd(a, b), 13, 2),
            (Op::Minus, D, D) => (ReadOp::DecimalSub(a, b), 13, 2),
            (Op::Multiply, D, D) => (ReadOp::DecimalMul(a, b), 25, 4),
            (Op::Multiply, D, Kind::Int) | (Op::Multiply, Kind::Int, D) => {
                (ReadOp::DecimalMul(a, b), 23, 2)
            }
            _ => return Err(UNSUPPORTED),
        };
        Ok((
            op,
            Kind::Decimal { precision, scale },
            left.nullable || right.nullable,
        ))
    }

    pub(super) fn decimal_fallback(&mut self, x: &Expr, y: &Expr, depth: usize) -> Result<Node> {
        let a = self.computed(x, depth)?;
        if self.node(a).kind != D {
            return Err(UNSUPPORTED);
        }
        let b = if is_zero(y) {
            self.binds.budget.charge(depth)?;
            let value = BindValue::new(ZERO, Value::Decimal(0)).ok_or(UNSUPPORTED)?;
            let slot = self.binds.push(value)?;
            self.push(ReadOp::DecimalZero(slot.0), ZERO, false)
        } else {
            let id = self.computed(y, depth)?;
            if self.node(id).kind != D {
                return Err(UNSUPPORTED);
            }
            id
        };
        Ok((
            ReadOp::DecimalCoalesce(a, b),
            D,
            self.node(a).nullable && self.node(b).nullable,
        ))
    }
}
