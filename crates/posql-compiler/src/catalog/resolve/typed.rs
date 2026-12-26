//! Lower typed expressions while names, parameters and their T-SQL
//! semantics are still available. PG never chooses a widening conversion.
use super::{Bindings, Scope};
use crate::catalog::{
    Comparison, FieldRef, Slot,
    expr::{Condition, Scalar, Term},
};
use crate::{Result, UNSUPPORTED, function, integer};
use posql_core::{BindValue, Kind, Value};
use sqlparser::ast::{
    BinaryOperator as Op, CastKind, DataType, ExactNumberInfo, Expr, FunctionArg, FunctionArgExpr,
    InTarget, UnaryOperator, Value as Literal,
};

fn integer_rank(kind: Kind) -> Result<u8> {
    match kind {
        Kind::TinyInt => Ok(0),
        Kind::SmallInt => Ok(1),
        Kind::Int => Ok(2),
        Kind::BigInt => Ok(3),
        _ => Err(UNSUPPORTED),
    }
}

fn wider(a: Kind, b: Kind) -> Result<Kind> {
    Ok(if integer_rank(a)? >= integer_rank(b)? {
        a
    } else {
        b
    })
}

pub(super) fn same_or_wider(a: Kind, b: Kind) -> Result<Kind> {
    if a == b { Ok(a) } else { wider(a, b) }
}

fn cast_target(ty: &DataType) -> Result<Kind> {
    let kind = match ty {
        DataType::TinyInt(None) => Kind::TinyInt,
        DataType::SmallInt(None) => Kind::SmallInt,
        DataType::Int(None) | DataType::Integer(None) => Kind::Int,
        DataType::BigInt(None) => Kind::BigInt,
        DataType::Bit(None) => Kind::Bit,
        DataType::Decimal(ExactNumberInfo::PrecisionAndScale(p, s))
        | DataType::Numeric(ExactNumberInfo::PrecisionAndScale(p, s)) => Kind::Decimal {
            precision: u8::try_from(*p).map_err(|_| UNSUPPORTED)?,
            scale: u8::try_from(*s).map_err(|_| UNSUPPORTED)?,
        },
        _ => return Err(UNSUPPORTED),
    };
    kind.valid().then_some(kind).ok_or(UNSUPPORTED)
}

impl<'a> Scalar<'a> {
    fn column(field: FieldRef<'a>, extended: bool) -> Self {
        Self {
            kind: field.column.kind,
            nullable: field.column.nullable || extended,
            term: Term::Column(field),
        }
    }
    fn bind(slot: Slot, kind: Kind, nullable: bool) -> Self {
        Self {
            kind,
            nullable,
            term: Term::Bind(slot),
        }
    }
    fn cast(self, kind: Kind) -> Self {
        Self {
            kind,
            nullable: self.nullable,
            term: Term::Cast(Box::new(self)),
        }
    }
    // Call only after validating the conversion.
    fn widen(self, kind: Kind) -> Self {
        if kind == self.kind {
            self
        } else {
            self.cast(kind)
        }
    }
}

pub(super) fn literal_int(expr: &Expr) -> Result<i32> {
    if let Expr::UnaryOp {
        op: UnaryOperator::Minus,
        expr,
    } = expr
        && let Expr::Value(v) = expr.as_ref()
        && let Literal::Number(digits, false) = &v.value
        && digits.bytes().all(|c| c.is_ascii_digit())
    {
        return format!("-{digits}").parse::<i32>().map_err(|_| UNSUPPORTED);
    }
    integer(expr)
}

fn is_null_literal(expr: &Expr) -> bool {
    matches!(expr, Expr::Value(v) if matches!(v.value, Literal::Null))
}

impl<'a> ExprScope<'a> for Scope<'a, '_> {
    fn field(&self, expr: &Expr) -> Result<FieldRef<'a>> {
        Ok(FieldRef {
            occurrence: 0,
            column: self.left_column(expr)?,
        })
    }
}

// Reuse the same typed grammar. The name resolver alone determines which
// table occurrences are visible at this point in the query.
pub(super) trait ExprScope<'a> {
    fn field(&self, expr: &Expr) -> Result<FieldRef<'a>>;
    fn extended(&self, _occurrence: u8) -> bool {
        false
    }

    fn scalar(&self, expr: &Expr, binds: &mut Bindings<'_>, depth: usize) -> Result<Scalar<'a>> {
        binds.budget.charge(depth)?;
        let next = depth + 1;
        match expr {
            Expr::Nested(inner) => self.scalar(inner, binds, next),
            Expr::Identifier(id) if id.quote_style.is_none() && id.value.starts_with('@') => {
                let slot = binds.named(&id.value)?;
                Ok(Scalar::bind(slot, binds.values[slot.0 - 1].kind(), true))
            }
            Expr::Identifier(_) | Expr::CompoundIdentifier(_) => {
                let field = self.field(expr)?;
                let column = field.column;
                // Text projection is handled separately. Only new width-checked
                // text columns are eligible for computed results.
                if column.kind == Kind::NVarChar
                    || (column.kind.units().is_some() && !column.text_equality)
                {
                    return Err(UNSUPPORTED);
                }
                binds.references += 1;
                Ok(Scalar::column(field, self.extended(field.occurrence)))
            }
            Expr::Value(_)
            | Expr::UnaryOp {
                op: UnaryOperator::Minus,
                ..
            } => {
                if matches!(expr, Expr::UnaryOp { .. }) {
                    binds.budget.charge(next)?;
                }
                let n = literal_int(expr)?;
                let slot = binds.push(BindValue::Int(Some(n)))?;
                Ok(Scalar::bind(slot, Kind::Int, false))
            }
            Expr::Cast {
                kind: CastKind::Cast,
                expr,
                data_type,
                format: None,
            } => self.cast(expr, data_type, binds, next),
            Expr::Convert {
                is_try: false,
                expr,
                data_type: Some(data_type),
                charset: None,
                target_before_value: true,
                styles,
            } if styles.is_empty() => self.cast(expr, data_type, binds, next),
            Expr::BinaryOp {
                left,
                op: op @ (Op::Plus | Op::Minus),
                right,
            } => {
                let left = self.scalar(left, binds, next)?;
                let right = self.scalar(right, binds, next)?;
                let kind = wider(Kind::Int, wider(left.kind, right.kind)?)?;
                let nullable = left.nullable || right.nullable;
                let left = Box::new(left.widen(kind));
                let right = Box::new(right.widen(kind));
                let term = if matches!(op, Op::Plus) {
                    Term::Add(left, right)
                } else {
                    Term::Subtract(left, right)
                };
                Ok(Scalar {
                    kind,
                    nullable,
                    term,
                })
            }
            Expr::Function(_) => self.fallback(expr, binds, next),
            Expr::Case {
                operand: None,
                conditions,
                else_result: Some(no),
                ..
            } if conditions.len() == 1 => {
                let c = &conditions[0];
                let condition = self.condition(&c.condition, binds, next)?;
                let yes = self.scalar(&c.result, binds, next)?;
                let no = self.scalar(no, binds, next)?;
                let kind = same_or_wider(yes.kind, no.kind)?;
                if matches!(kind, Kind::VarBinary(_)) {
                    return Err(UNSUPPORTED);
                }
                Ok(Scalar {
                    kind,
                    nullable: yes.nullable || no.nullable,
                    term: Term::Case(
                        Box::new(condition),
                        Box::new(yes.widen(kind)),
                        Box::new(no.widen(kind)),
                    ),
                })
            }
            _ => Err(UNSUPPORTED),
        }
    }

    fn cast(
        &self,
        expr: &Expr,
        ty: &DataType,
        binds: &mut Bindings<'_>,
        depth: usize,
    ) -> Result<Scalar<'a>> {
        let target = cast_target(ty)?;
        if is_null_literal(expr) || target == Kind::Bit {
            binds.budget.charge(depth)?;
            let value = if is_null_literal(expr) {
                Value::Null
            } else {
                match integer(expr)? {
                    0 => Value::Bit(false),
                    1 => Value::Bit(true),
                    _ => return Err(UNSUPPORTED),
                }
            };
            let slot = binds.push(BindValue::new(target, value).ok_or(UNSUPPORTED)?)?;
            return Ok(Scalar::bind(slot, target, is_null_literal(expr)).cast(target));
        }
        let input = self.scalar(expr, binds, depth)?;
        // NUMERIC(p,s) in PG rounds ties away from zero before checking
        // precision. Avoid an intermediate floating point or string cast.
        if matches!(
            (input.kind, target),
            (Kind::Decimal { .. }, Kind::Decimal { .. })
        ) {
            if input.kind == target && matches!(input.term, Term::Column(_)) {
                return Err(UNSUPPORTED);
            }
            return Ok(input.cast(target));
        }
        if integer_rank(input.kind)? >= integer_rank(target)? {
            return Err(UNSUPPORTED);
        }
        // int2 represents both tinyint and smallint. Preserve the expression
        // origin of a logical widening even if PG would erase a no-op cast.
        if input.kind == Kind::TinyInt && target == Kind::SmallInt {
            return Ok(input.cast(Kind::Int).cast(target));
        }
        Ok(input.cast(target))
    }

    fn fallback(&self, expr: &Expr, binds: &mut Bindings<'_>, depth: usize) -> Result<Scalar<'a>> {
        let (args, is_null) = match function(expr, "COALESCE") {
            Ok(args) => (args, false),
            Err(_) => (function(expr, "ISNULL")?, true),
        };
        let [
            FunctionArg::Unnamed(FunctionArgExpr::Expr(first)),
            FunctionArg::Unnamed(FunctionArgExpr::Expr(second)),
        ] = args
        else {
            return Err(UNSUPPORTED);
        };
        let first = self.scalar(first, binds, depth)?;
        let second = self.scalar(second, binds, depth)?;
        let kind = same_or_wider(first.kind, second.kind)?;
        if is_null && (kind != first.kind || matches!(kind, Kind::VarBinary(_))) {
            return Err(UNSUPPORTED);
        }
        Ok(Scalar {
            kind,
            nullable: first.nullable && second.nullable,
            term: Term::Fallback {
                first: Box::new(first.widen(kind)),
                second: Box::new(second.widen(kind)),
                is_null,
            },
        })
    }

    fn condition(
        &self,
        expr: &Expr,
        binds: &mut Bindings<'_>,
        depth: usize,
    ) -> Result<Condition<'a>> {
        binds.budget.charge(depth)?;
        let next = depth + 1;
        match expr {
            Expr::Nested(inner) => self.condition(inner, binds, next),
            Expr::UnaryOp {
                op: UnaryOperator::Not,
                expr,
            } => Ok(Condition::Not(Box::new(self.condition(expr, binds, next)?))),
            Expr::BinaryOp {
                left,
                op: op @ (Op::And | Op::Or),
                right,
            } => {
                let a = Box::new(self.condition(left, binds, next)?);
                let b = Box::new(self.condition(right, binds, next)?);
                Ok(if matches!(op, Op::And) {
                    Condition::And(a, b)
                } else {
                    Condition::Or(a, b)
                })
            }
            Expr::BinaryOp { left, op, right } => {
                self.compare(left, Comparison::parse(op)?, right, binds, next)
            }
            Expr::IsNull(col) | Expr::IsNotNull(col) => {
                binds.budget.charge(next)?;
                let field = self.field(col)?;
                let column = field.column;
                if column.kind.units().is_some() && !column.text_equality {
                    return Err(UNSUPPORTED);
                }
                binds.references += 1;
                Ok(Condition::Null(field, matches!(expr, Expr::IsNotNull(_))))
            }
            Expr::In {
                expr,
                target: InTarget::List(list),
                negated,
                global: false,
            } if (1..=16).contains(&list.len()) => {
                let col = self.int_column(expr, binds, next)?;
                let mut kind = col.kind;
                let mut values = Vec::with_capacity(list.len());
                for item in list {
                    let item = self.list_item(item, col.kind, binds, next)?;
                    kind = wider(kind, item.kind)?;
                    values.push(item);
                }
                let values = values.into_iter().map(|s| s.widen(kind)).collect();
                Ok(Condition::In(col.widen(kind), values, *negated))
            }
            Expr::Between {
                expr,
                negated,
                low,
                high,
            } => {
                let col = self.int_column(expr, binds, next)?;
                let low = self.list_item(low, col.kind, binds, next)?;
                let high = self.list_item(high, col.kind, binds, next)?;
                let kind = wider(col.kind, wider(low.kind, high.kind)?)?;
                Ok(Condition::Between(
                    col.widen(kind),
                    low.widen(kind),
                    high.widen(kind),
                    *negated,
                ))
            }
            _ => Err(UNSUPPORTED),
        }
    }

    fn compare(
        &self,
        left: &Expr,
        op: Comparison,
        right: &Expr,
        binds: &mut Bindings<'_>,
        depth: usize,
    ) -> Result<Condition<'a>> {
        if matches!(op, Comparison::Eq) {
            for (col, param) in [(left, right), (right, left)] {
                if let Expr::Identifier(id) = param
                    && id.quote_style.is_none()
                    && id.value.starts_with('@')
                    && let Ok(field) = self.field(col)
                    && field.column.text_equality
                {
                    binds.budget.charge(depth)?;
                    binds.budget.charge(depth)?;
                    let slot = binds.named(&id.value)?;
                    if !matches!(binds.values[slot.0 - 1], BindValue::NVarChar { .. }) {
                        return Err(UNSUPPORTED);
                    }
                    binds.references += 1;
                    return Ok(Condition::TextEqual(field, slot));
                }
            }
        }
        let start = binds.references;
        let left = self.scalar(left, binds, depth)?;
        let right = self.scalar(right, binds, depth)?;
        let kind = same_or_wider(left.kind, right.kind)?;
        if binds.references == start
            || kind.units().is_some()
            || matches!(kind, Kind::VarBinary(_))
            || (matches!(kind, Kind::Guid | Kind::Bit)
                && !matches!(op, Comparison::Eq | Comparison::Ne))
        {
            return Err(UNSUPPORTED);
        }
        Ok(Condition::Compare(left.widen(kind), op, right.widen(kind)))
    }

    fn int_column(
        &self,
        expr: &Expr,
        binds: &mut Bindings<'_>,
        depth: usize,
    ) -> Result<Scalar<'a>> {
        binds.budget.charge(depth)?;
        let field = self.field(expr)?;
        let column = field.column;
        integer_rank(column.kind)?;
        binds.references += 1;
        Ok(Scalar::column(field, self.extended(field.occurrence)))
    }

    fn list_item(
        &self,
        expr: &Expr,
        kind: Kind,
        binds: &mut Bindings<'_>,
        depth: usize,
    ) -> Result<Scalar<'a>> {
        if is_null_literal(expr) {
            binds.budget.charge(depth)?;
            let slot = binds.push(BindValue::new(kind, Value::Null).ok_or(UNSUPPORTED)?)?;
            return Ok(Scalar::bind(slot, kind, true));
        }
        let value = self.scalar(expr, binds, depth)?;
        if !matches!(value.term, Term::Bind(_)) {
            return Err(UNSUPPORTED);
        }
        integer_rank(value.kind)?;
        Ok(value)
    }
}
