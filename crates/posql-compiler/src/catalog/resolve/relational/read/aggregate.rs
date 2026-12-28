//! Only COUNT can cross the new grouped join boundary. A grouped read is
//! ordered and paged in group-key space, never by source row identities.
use super::{BindValue, Budget, Expr, ExprScope, Kind, ReadId, ReadOp, Resolver, Select};
use crate::{Result, UNSUPPORTED, function, integer};
use sqlparser::ast::{FunctionArg, FunctionArgExpr};

pub(super) fn conditional(expr: &Expr) -> bool {
    matches!(
        function(expr, "COUNT"),
        Ok([FunctionArg::Unnamed(FunctionArgExpr::Expr(
            Expr::Case { .. }
        ))])
    )
}

impl Resolver<'_, '_, '_, '_> {
    pub(super) fn groups(&mut self, select: &Select) -> Result<()> {
        let keys = super::super::group::keys(
            &self.scope,
            crate::validate_select(select)?,
            &mut self.binds,
        )?;
        for key in keys {
            if key.column.kind != Kind::Int {
                return Err(UNSUPPORTED);
            }
            self.proof.groups.push(key.id());
        }
        Ok(())
    }

    pub(super) fn count(&mut self, expr: &Expr, depth: usize) -> Result<ReadId> {
        self.binds.budget.charge(depth)?;
        let op = match function(expr, "COUNT")? {
            [FunctionArg::Unnamed(FunctionArgExpr::Wildcard)] => ReadOp::CountStar,
            [
                FunctionArg::Unnamed(FunctionArgExpr::Expr(Expr::Case {
                    operand: None,
                    conditions,
                    else_result: None,
                    ..
                })),
            ] => {
                let [arm] = conditions.as_slice() else {
                    return Err(UNSUPPORTED);
                };
                let Expr::IsNotNull(expr) = &arm.condition else {
                    return Err(UNSUPPORTED);
                };
                let field = self.scope.field(expr)?;
                if field.column.kind != Kind::Int || integer(&arm.result)? != 1 {
                    return Err(UNSUPPORTED);
                }
                charge(&mut self.binds.budget, depth + 1)?;
                let one = self.binds.push(BindValue::Int(Some(1)))?;
                ReadOp::CountIf(field.id(), one.0)
            }
            _ => return Err(UNSUPPORTED),
        };
        Ok(self.push(op, Kind::Int, true))
    }

    pub(super) fn having(&mut self, expr: &Expr) -> Result<()> {
        self.binds.budget.charge(1)?;
        let Expr::BinaryOp { left, op, right } = expr else {
            return Err(UNSUPPORTED);
        };
        let count = self.count(left, 2)?;
        let threshold = self.integer(right, 2)?;
        if self.proof.groups.is_empty()
            || !matches!(self.node(count).op, ReadOp::CountStar)
            || !matches!(
                self.node(threshold).op,
                ReadOp::Slot(_) | ReadOp::Literal(_)
            )
        {
            return Err(UNSUPPORTED);
        }
        self.proof.having = Some(self.compare(count, op, threshold)?);
        Ok(())
    }

    pub(super) fn validate_groups(&self) -> Result<()> {
        let grouped = !self.proof.groups.is_empty();
        let mut aggregate = false;
        let mut direct = false;
        for &output in &self.proof.outputs {
            match self.node(output).op {
                ReadOp::CountStar | ReadOp::CountIf(..) => aggregate = true,
                ReadOp::Field(key) if grouped && self.proof.groups.contains(&key) => {}
                _ if !grouped => direct = true,
                _ => return Err(UNSUPPORTED),
            }
        }
        if grouped
            && self
                .proof
                .order
                .iter()
                .any(|k| !self.proof.groups.contains(&k.field))
            || !grouped && aggregate && (direct || !self.proof.order.is_empty())
        {
            return Err(UNSUPPORTED);
        }
        Ok(())
    }
}

pub(super) fn charge(budget: &mut Budget, depth: usize) -> Result<()> {
    // CASE, IS NOT NULL, field and constant under COUNT.
    for at in [depth, depth + 1, depth + 2, depth + 1] {
        budget.charge(at)?;
    }
    Ok(())
}
