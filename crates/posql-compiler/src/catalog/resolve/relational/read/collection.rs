//! Format 10. The expanded and packed representations share a restricted
//! Boolean grammar. A syntax extension always selects one route for the query.
use super::{BindValue, Expr, InTarget, Kind, Query, ReadId, ReadOp, Resolver, SetExpr, Value};
use crate::{MAX_PARAMS, Result, UNSUPPORTED};
use sqlparser::ast::{BinaryOperator as Op, UnaryOperator};

mod packed;

fn null(expr: &Expr) -> bool {
    matches!(expr, Expr::Value(v) if v.value == Value::Null)
}

pub(in crate::catalog) fn applies(query: &Query) -> bool {
    let SetExpr::Select(root) = query.body.as_ref() else {
        return false;
    };
    let Some(filter) = &root.selection else {
        return false;
    };
    let mut pending = vec![(filter, false)];
    while let Some((e, under_not)) = pending.pop() {
        match e {
            Expr::Nested(arg) => pending.push((arg, under_not)),
            Expr::UnaryOp {
                op: UnaryOperator::Not,
                expr,
            } => pending.push((expr, true)),
            Expr::BinaryOp {
                left,
                op: Op::And | Op::Or,
                right,
            } => {
                pending.push((left, under_not));
                pending.push((right, under_not));
            }
            Expr::In {
                target: InTarget::Subquery(subquery),
                ..
            }
            | Expr::Exists { subquery, .. }
                if packed::source(subquery) =>
            {
                return true;
            }
            // The v7 positive path permits 17..20 slots but rejects bare NULL.
            Expr::In {
                target: InTarget::List(list),
                negated,
                ..
            } if list.len() > 20
                || (list.len() > 16 && (*negated || under_not || list.iter().any(null))) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

impl Resolver<'_, '_, '_, '_> {
    pub(super) fn collection_filter(&mut self, expr: &Expr, depth: usize) -> Result<ReadId> {
        self.binds.budget.charge(depth)?;
        let next = depth + 1;
        let (op, nullable) = match expr {
            Expr::Nested(arg) => return self.collection_filter(arg, next),
            Expr::UnaryOp {
                op: UnaryOperator::Not,
                expr,
            } => {
                let child = self.collection_filter(expr, next)?;
                (ReadOp::Not(child), self.node(child).nullable)
            }
            Expr::BinaryOp {
                left,
                op: op @ (Op::And | Op::Or),
                right,
            } => {
                let a = self.collection_filter(left, next)?;
                let b = self.collection_filter(right, next)?;
                let node = if *op == Op::And {
                    ReadOp::And(a, b)
                } else {
                    ReadOp::Or(a, b)
                };
                (node, self.node(a).nullable || self.node(b).nullable)
            }
            Expr::IsNull(arg) | Expr::IsNotNull(arg) => {
                let id = self.list_field(arg, next)?;
                let node = if matches!(expr, Expr::IsNull(_)) {
                    ReadOp::IsNull(id)
                } else {
                    ReadOp::IsNotNull(id)
                };
                (node, false)
            }
            Expr::In {
                expr,
                target: InTarget::Subquery(query),
                negated,
                global: false,
            } => {
                return self.packed(Some(expr), query, *negated, next);
            }
            Expr::Exists { subquery, negated } => {
                return self.packed(None, subquery, *negated, next);
            }
            Expr::In {
                expr,
                target: InTarget::List(list),
                negated,
                global: false,
            } if (1..=MAX_PARAMS).contains(&list.len()) => {
                let child_depth = next + usize::from(*negated);
                let field = self.list_field(expr, child_depth)?;
                let mut nullable = self.node(field).nullable;
                let mut ids = Vec::with_capacity(list.len());
                for item in list {
                    let id = if null(item) {
                        self.binds.budget.charge(child_depth)?;
                        let slot = self.binds.push(BindValue::Int(None))?;
                        self.push(ReadOp::NullInt(slot.0), Kind::Int, true)
                    } else {
                        let id = self.integer(item, child_depth)?;
                        if !matches!(self.node(id).op, ReadOp::Slot(_) | ReadOp::Literal(_)) {
                            return Err(UNSUPPORTED);
                        }
                        id
                    };
                    nullable |= self.node(id).nullable;
                    ids.push(id);
                }
                return self.membership(ReadOp::In(field, ids), nullable, *negated, next);
            }
            _ => return Err(UNSUPPORTED),
        };
        Ok(self.push(op, Kind::Bit, nullable))
    }

    fn membership(
        &mut self,
        op: ReadOp,
        nullable: bool,
        negated: bool,
        depth: usize,
    ) -> Result<ReadId> {
        let id = self.push(op, Kind::Bit, nullable);
        if negated {
            self.binds.budget.charge(depth)?;
            Ok(self.push(ReadOp::Not(id), Kind::Bit, nullable))
        } else {
            Ok(id)
        }
    }

    fn list_field(&mut self, expr: &Expr, depth: usize) -> Result<ReadId> {
        let id = self.field(expr, depth)?;
        (self.node(id).kind == Kind::Int)
            .then_some(id)
            .ok_or(UNSUPPORTED)
    }
}
