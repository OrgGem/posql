//! A literal Unicode prefix with a single trailing wildcard. Decoding is
//! repeated per request, before a prepared statement can be selected.
use super::{Expr, ExprScope, Kind, ReadId, ReadOp, Resolver, Value};
use crate::{INVALID_PARAM, Result, UNSUPPORTED};
use posql_core::BindValue;

impl Resolver<'_, '_, '_, '_> {
    pub(super) fn prefix(
        &mut self,
        expr: &Expr,
        pattern: &Expr,
        escape: &Expr,
        depth: usize,
    ) -> Result<ReadId> {
        // Field, bind and ESCAPE literal are distinct syntactic children.
        for _ in 0..3 {
            self.binds.budget.charge(depth)?;
        }
        let field = self.scope.field(expr)?;
        let Expr::Identifier(id) = pattern else {
            return Err(UNSUPPORTED);
        };
        if !field.column.ordinal_prefix
            || id.quote_style.is_some()
            || !matches!(escape,Expr::Value(v) if matches!(&v.value,Value::NationalStringLiteral(s) if s=="\\"))
        {
            return Err(UNSUPPORTED);
        }
        let slot = self.binds.named(&id.value)?.0;
        let BindValue::NVarChar {
            units,
            value: Some(value),
        } = &mut self.binds.values[slot - 1]
        else {
            return Err(INVALID_PARAM);
        };
        if Some(*units) != field.column.kind.units() {
            return Err(INVALID_PARAM);
        }
        // Other operand types reject text on this path. Repeated occurrences
        // of a pattern parameter must not unescape the same value twice.
        if !self
            .proof
            .nodes
            .iter()
            .any(|n| matches!(n.op,ReadOp::Prefix(_,s) if s==slot))
        {
            *value = decode(value)?;
        }
        let nullable = field.column.nullable || self.scope.extended(field.occurrence);
        Ok(self.push(ReadOp::Prefix(field.id(), slot), Kind::Bit, nullable))
    }
}

fn decode(pattern: &str) -> Result<String> {
    let mut chars = pattern.chars();
    let mut prefix = String::new();
    while let Some(c) = chars.next() {
        match c {
            '%' if chars.as_str().is_empty() => return Ok(prefix),
            '%' | '_' | '[' => return Err(INVALID_PARAM),
            '\\' => match chars.next() {
                Some(c @ ('%' | '_' | '[' | '\\')) => prefix.push(c),
                _ => return Err(INVALID_PARAM),
            },
            _ => prefix.push(c),
        }
    }
    Err(INVALID_PARAM)
}
