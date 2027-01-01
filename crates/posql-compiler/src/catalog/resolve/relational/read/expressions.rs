//! The AST cannot supply a type or PG operator to the emitter.
use super::{Expr, ExprScope, InTarget, Kind, ReadId, ReadOp, Resolver};
use crate::catalog::resolve::typed::literal_int;
use crate::{Result, UNSUPPORTED};
use posql_core::{BindValue, ReadCmp};
use sqlparser::ast::{BinaryOperator as Op, UnaryOperator};

impl Resolver<'_, '_, '_, '_> {
    pub(super) fn field(&mut self, expr: &Expr, depth: usize) -> Result<ReadId> {
        self.resolved_field(self.scope.field(expr)?, depth)
    }

    pub(super) fn resolved_field(
        &mut self,
        field: crate::catalog::FieldRef<'_>,
        depth: usize,
    ) -> Result<ReadId> {
        self.binds.budget.charge(depth)?;
        let nullable = field.column.nullable || self.scope.extended(field.occurrence);
        Ok(self.push(ReadOp::Field(field.id()), field.column.kind, nullable))
    }

    pub(super) fn scalar(&mut self, expr: &Expr, depth: usize) -> Result<ReadId> {
        let (op, kind, nullable) = match expr {
            Expr::Identifier(id) if id.quote_style.is_none() && id.value.starts_with('@') => {
                // Keep the same metadata across repeated executions.
                let slot = self.binds.named(&id.value)?.0;
                let kind = self.binds.values[slot - 1].kind();
                if kind.units().is_some() {
                    return Err(UNSUPPORTED);
                }
                (ReadOp::Slot(slot), kind, true)
            }
            Expr::Identifier(_) | Expr::CompoundIdentifier(_) => return self.field(expr, depth),
            Expr::Value(_)
            | Expr::UnaryOp {
                op: UnaryOperator::Minus,
                ..
            } => {
                if matches!(expr, Expr::UnaryOp { .. }) {
                    self.binds.budget.charge(depth + 1)?;
                }
                let slot = self.binds.push(BindValue::Int(Some(literal_int(expr)?)))?.0;
                (ReadOp::Literal(slot), Kind::Int, false)
            }
            _ => return Err(UNSUPPORTED),
        };
        self.binds.budget.charge(depth)?;
        Ok(self.push(op, kind, nullable))
    }

    pub(super) fn integer(&mut self, expr: &Expr, depth: usize) -> Result<ReadId> {
        let id = self.scalar(expr, depth)?;
        (self.node(id).kind == Kind::Int)
            .then_some(id)
            .ok_or(UNSUPPORTED)
    }

    pub(super) fn condition(&mut self, expr: &Expr, depth: usize, filter: bool) -> Result<ReadId> {
        self.binds.budget.charge(depth)?;
        let next = depth + 1;
        let (term, nullable) = match expr {
            Expr::Nested(arg) => return self.condition(arg, next, filter),
            Expr::UnaryOp {
                op: UnaryOperator::Not,
                expr,
            } => {
                let start = self.proof.nodes.len();
                let child = self.condition(expr, next, filter)?;
                // IN expansion beyond 16 is for positive membership only.
                // Reconstructing NOT IN with parentheses must keep its cap.
                if self.proof.nodes[start..]
                    .iter()
                    .any(|n| matches!(&n.op,ReadOp::In(_,items) if items.len()>16))
                {
                    return Err(UNSUPPORTED);
                }
                (ReadOp::Not(child), self.node(child).nullable)
            }
            Expr::BinaryOp {
                left,
                op: op @ (Op::And | Op::Or),
                right,
            } => {
                let a = self.condition(left, next, filter)?;
                let b = self.condition(right, next, filter)?;
                let node = if matches!(op, Op::And) {
                    ReadOp::And(a, b)
                } else {
                    ReadOp::Or(a, b)
                };
                (node, self.node(a).nullable || self.node(b).nullable)
            }
            Expr::BinaryOp { left, op, right } => {
                let a = self.scalar(left, next)?;
                let b = self.scalar(right, next)?;
                if !matches!(self.node(a).op, ReadOp::Field(_))
                    && !matches!(self.node(b).op, ReadOp::Field(_))
                    && !matches!(
                        (&self.node(a).op, op, &self.node(b).op),
                        (ReadOp::Literal(_), Op::Eq, ReadOp::Literal(_))
                    )
                {
                    return Err(UNSUPPORTED);
                }
                return self.compare(a, op, b);
            }
            Expr::IsNull(arg) | Expr::IsNotNull(arg) => {
                let id = self.field(arg, next)?;
                let field = self.scope.field(arg)?;
                if field.column.kind.units().is_some() && !field.column.text_equality {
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
            Expr::Like {
                negated: false,
                any: false,
                expr,
                pattern,
                escape_char: Some(escape),
            } if filter => {
                return self.prefix(expr, pattern, escape, next);
            }
            Expr::In {
                expr,
                target: InTarget::List(list),
                negated: false,
                global: false,
            } if (1..=20).contains(&list.len()) => {
                let id = self.field(expr, next)?;
                if self.node(id).kind != Kind::Int {
                    return Err(UNSUPPORTED);
                }
                let mut nullable = self.node(id).nullable;
                let mut items = Vec::with_capacity(list.len());
                for e in list {
                    let item = self.integer(e, next)?;
                    if !matches!(self.node(item).op, ReadOp::Slot(_) | ReadOp::Literal(_)) {
                        return Err(UNSUPPORTED);
                    }
                    nullable |= self.node(item).nullable;
                    items.push(item);
                }
                (ReadOp::In(id, items), nullable)
            }
            _ => return Err(UNSUPPORTED),
        };
        Ok(self.push(term, Kind::Bit, nullable))
    }

    pub(super) fn compare(&mut self, a: ReadId, op: &Op, b: ReadId) -> Result<ReadId> {
        let cmp = match op {
            Op::Eq => ReadCmp::Eq,
            Op::NotEq => ReadCmp::Ne,
            Op::Gt => ReadCmp::Gt,
            Op::GtEq => ReadCmp::Ge,
            Op::Lt => ReadCmp::Lt,
            Op::LtEq => ReadCmp::Le,
            _ => return Err(UNSUPPORTED),
        };
        let kind = self.node(a).kind;
        if kind != self.node(b).kind
            || !matches!(
                kind,
                Kind::Int
                    | Kind::Decimal {
                        precision: 12,
                        scale: 2
                    }
            )
        {
            return Err(UNSUPPORTED);
        }
        Ok(self.push(
            ReadOp::Compare(cmp, a, b),
            Kind::Bit,
            self.node(a).nullable || self.node(b).nullable,
        ))
    }

    pub(super) fn case(&mut self, expr: &Expr) -> Result<ReadId> {
        let Expr::Case {
            operand: None,
            conditions,
            else_result: Some(other),
            ..
        } = expr
        else {
            return Err(UNSUPPORTED);
        };
        self.binds.budget.charge(1)?;
        if !(1..=4).contains(&conditions.len()) {
            return Err(UNSUPPORTED);
        }
        let mut arms = Vec::with_capacity(conditions.len());
        let mut nullable = false;
        for arm in conditions {
            let test = self.condition(&arm.condition, 2, false)?;
            let value = self.integer(&arm.result, 2)?;
            nullable |= self.node(value).nullable;
            arms.push((test, value));
        }
        let otherwise = self.integer(other, 2)?;
        nullable |= self.node(otherwise).nullable;
        Ok(self.push(ReadOp::Case { arms, otherwise }, Kind::Int, nullable))
    }
}
