//! Only a key or an approved aggregate may be compared with a typed bind.
use super::super::typed::{literal_int, same_or_wider};
use super::{
    Bindings, Emitter, ExprScope, FieldRef,
    group::{Aggregate, GroupScope},
};
use crate::catalog::{Comparison, Slot, expr::pg_type};
use crate::{Result, UNSUPPORTED};
use posql_core::{BindValue, Kind};
use sqlparser::ast::{BinaryOperator, Expr, UnaryOperator};
use std::fmt::Write;

pub(super) enum Having<'a> {
    Compare(Operand<'a>, Comparison, Operand<'a>, Kind),
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
    Not(Box<Self>),
}

pub(super) enum Operand<'a> {
    Aggregate(Aggregate<'a>),
    Field(FieldRef<'a>),
    Bind(Slot, Kind),
}

impl<'a> Operand<'a> {
    fn parse(
        expr: &Expr,
        scope: &GroupScope<'_, 'a, '_>,
        binds: &mut Bindings<'_>,
        depth: usize,
    ) -> Result<Self> {
        if let Some(agg) = Aggregate::parse(scope.input, expr, binds, depth)? {
            return Ok(Self::Aggregate(agg));
        }
        binds.budget.charge(depth)?;
        if matches!(expr, Expr::CompoundIdentifier(_))
            || matches!(expr,Expr::Identifier(id) if !id.value.starts_with('@'))
        {
            return Ok(Self::Field(scope.field(expr)?));
        }
        if matches!(expr, Expr::UnaryOp { .. }) {
            binds.budget.charge(depth + 1)?;
        }
        let slot = match expr {
            Expr::Identifier(id) if id.quote_style.is_none() => binds.named(&id.value)?,
            _ => binds.push(BindValue::Int(Some(literal_int(expr)?)))?,
        };
        Ok(Self::Bind(slot, binds.values[slot.0 - 1].kind()))
    }
    fn kind(&self) -> Kind {
        match self {
            Self::Aggregate(agg) => agg.kind,
            Self::Field(field) => field.column.kind,
            Self::Bind(_, kind) => *kind,
        }
    }
    fn emit(&self, out: &mut Emitter, kind: Kind, depth: usize) -> Result<()> {
        let widen = self.kind() != kind;
        if widen {
            out.budget.charge(depth)?;
            out.sql.push('(');
        }
        let inner = depth + usize::from(widen);
        match self {
            Self::Aggregate(agg) => agg.emit(out, inner)?,
            Self::Field(field) => {
                out.budget.charge(inner)?;
                field.emit(&mut out.sql, &mut out.inputs);
            }
            Self::Bind(slot, ty) => {
                out.budget.charge(inner)?;
                write!(out.sql, "${}::", slot.0).unwrap();
                pg_type(&mut out.sql, *ty);
            }
        }
        if widen {
            out.sql.push_str(")::");
            pg_type(&mut out.sql, kind);
        }
        Ok(())
    }
}

impl<'a> Having<'a> {
    pub fn resolve(
        expr: &Expr,
        scope: &GroupScope<'_, 'a, '_>,
        binds: &mut Bindings<'_>,
        depth: usize,
    ) -> Result<Self> {
        binds.budget.charge(depth)?;
        let next = depth + 1;
        let sub = |expr: &Expr, binds: &mut Bindings<'_>| {
            Self::resolve(expr, scope, binds, next).map(Box::new)
        };
        Ok(match expr {
            Expr::Nested(e) => return Self::resolve(e, scope, binds, next),
            Expr::UnaryOp {
                op: UnaryOperator::Not,
                expr,
            } => Self::Not(sub(expr, binds)?),
            Expr::BinaryOp {
                op: BinaryOperator::And,
                left,
                right,
            } => Self::And(sub(left, binds)?, sub(right, binds)?),
            Expr::BinaryOp {
                op: BinaryOperator::Or,
                left,
                right,
            } => Self::Or(sub(left, binds)?, sub(right, binds)?),
            Expr::BinaryOp { op, left, right } => {
                let op = Comparison::parse(op)?;
                let a = Operand::parse(left, scope, binds, next)?;
                let b = Operand::parse(right, scope, binds, next)?;
                let ty = same_or_wider(a.kind(), b.kind())?;
                if matches!(a, Operand::Bind(..)) == matches!(b, Operand::Bind(..))
                    || (ty == Kind::Bit && !matches!(op, Comparison::Eq | Comparison::Ne))
                {
                    return Err(UNSUPPORTED);
                }
                Self::Compare(a, op, b, ty)
            }
            _ => return Err(UNSUPPORTED),
        })
    }

    pub fn emit(&self, out: &mut Emitter, depth: usize) -> Result<()> {
        out.budget.charge(depth)?;
        match self {
            Self::And(a, b) | Self::Or(a, b) => {
                out.sql.push('(');
                a.emit(out, depth + 1)?;
                out.sql.push_str(if matches!(self, Self::And(..)) {
                    " AND "
                } else {
                    " OR "
                });
                b.emit(out, depth + 1)?;
                out.sql.push(')');
            }
            Self::Not(c) => {
                out.sql.push_str("NOT (");
                c.emit(out, depth + 1)?;
                out.sql.push(')');
            }
            Self::Compare(a, op, b, ty) => {
                a.emit(out, *ty, depth + 1)?;
                out.sql.push_str(op.sql());
                b.emit(out, *ty, depth + 1)?;
            }
        }
        Ok(())
    }
}
