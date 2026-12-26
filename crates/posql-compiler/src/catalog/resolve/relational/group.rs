//! Aggregate types and grouping checks use the logical input, independent of
//! PostgreSQL's functional dependency rules.
use super::{Bindings, Emitter, ExprScope, FieldRef, Visible, orderable};
use crate::catalog::{Slot, expr::pg_type};
use crate::{Result, UNSUPPORTED, function};
use posql_core::{BindValue, ComputeOp, Kind, OutputOrigin, Value};
use sqlparser::ast::{Expr, FunctionArg, FunctionArgExpr, SelectItem, Value as Literal};
use std::fmt::Write;

pub(super) struct GroupScope<'s, 'a, 'q> {
    pub input: &'s Visible<'s, 'a, 'q>,
    pub keys: Option<&'s [FieldRef<'a>]>,
}

impl<'a> ExprScope<'a> for GroupScope<'_, 'a, '_> {
    fn field(&self, expr: &Expr) -> Result<FieldRef<'a>> {
        let field = self.input.field(expr)?;
        if self
            .keys
            .is_some_and(|keys| !keys.iter().any(|k| k.id() == field.id()))
        {
            return Err("Column outside GROUP BY");
        }
        Ok(field)
    }
    fn extended(&self, occurrence: u8) -> bool {
        self.input.extended(occurrence)
    }
}

pub(super) fn keys<'a>(
    input: &Visible<'_, 'a, '_>,
    groups: &[Expr],
    binds: &mut Bindings<'_>,
) -> Result<Vec<FieldRef<'a>>> {
    if groups.len() > 8 {
        return Err(UNSUPPORTED);
    }
    let mut keys: Vec<FieldRef> = Vec::with_capacity(groups.len());
    for expr in groups {
        binds.budget.charge(1)?;
        let field = input.field(expr)?;
        if !orderable(field.column.kind) || keys.iter().any(|k| k.id() == field.id()) {
            return Err(UNSUPPORTED);
        }
        keys.push(field);
    }
    Ok(keys)
}

#[derive(Clone, Copy)]
enum Op {
    Count,
    Sum,
    Avg,
    Min,
    Max,
}

struct Call<'q> {
    op: Op,
    args: &'q [FunctionArg],
    fallback: Option<&'q Expr>,
}

// Use the same whitelist as scalar functions, including restrictions on
// window clauses, qualification, DISTINCT arguments and named arguments.
fn call(expr: &Expr) -> Option<Call<'_>> {
    if let Ok(
        [
            FunctionArg::Unnamed(FunctionArgExpr::Expr(first)),
            FunctionArg::Unnamed(FunctionArgExpr::Expr(zero)),
        ],
    ) = function(expr, "COALESCE")
    {
        return Some(Call {
            op: Op::Sum,
            args: function(first, "SUM").ok()?,
            fallback: Some(zero),
        });
    }
    for (name, op) in [
        ("COUNT", Op::Count),
        ("SUM", Op::Sum),
        ("AVG", Op::Avg),
        ("MIN", Op::Min),
        ("MAX", Op::Max),
    ] {
        if let Ok(args) = function(expr, name) {
            return Some(Call {
                op,
                args,
                fallback: None,
            });
        }
    }
    None
}

pub(super) fn projected(item: &SelectItem) -> bool {
    match item {
        SelectItem::UnnamedExpr(e) | SelectItem::ExprWithAlias { expr: e, .. } => call(e).is_some(),
        _ => false,
    }
}

pub(super) struct Aggregate<'a> {
    op: Op,
    column: Option<FieldRef<'a>>,
    pub kind: Kind,
    fallback: Option<Slot>,
}

fn sum_kind(input: Kind) -> Result<Kind> {
    Ok(match input {
        Kind::TinyInt | Kind::SmallInt | Kind::Int => Kind::Int,
        Kind::BigInt => Kind::BigInt,
        Kind::Decimal { scale, .. } => Kind::Decimal {
            precision: 38,
            scale,
        },
        _ => return Err(UNSUPPORTED),
    })
}

impl<'a> Aggregate<'a> {
    pub fn parse(
        scope: &Visible<'_, 'a, '_>,
        expr: &Expr,
        binds: &mut Bindings<'_>,
        depth: usize,
    ) -> Result<Option<Self>> {
        let Some(Call { op, args, fallback }) = call(expr) else {
            return Ok(None);
        };
        binds.budget.charge(depth)?;
        if fallback.is_some() {
            binds.budget.charge(depth + 1)?;
        }
        let column = match args {
            [FunctionArg::Unnamed(FunctionArgExpr::Wildcard)] if matches!(op, Op::Count) => None,
            [FunctionArg::Unnamed(FunctionArgExpr::Expr(expr))] => {
                binds
                    .budget
                    .charge(depth + 1 + usize::from(fallback.is_some()))?;
                Some(scope.field(expr)?)
            }
            _ => return Err(UNSUPPORTED),
        };
        let kind = match op {
            Op::Count => Kind::Int,
            Op::Sum => sum_kind(column.ok_or(UNSUPPORTED)?.column.kind)?,
            Op::Avg => match sum_kind(column.ok_or(UNSUPPORTED)?.column.kind)? {
                Kind::Decimal { precision, scale } => Kind::Decimal {
                    precision,
                    scale: scale.max(6),
                },
                integer => integer,
            },
            Op::Min | Op::Max => {
                let ty = column.ok_or(UNSUPPORTED)?.column.kind;
                if !orderable(ty) || ty == Kind::Bit {
                    return Err(UNSUPPORTED);
                }
                ty
            }
        };
        let fallback = if let Some(Expr::Value(zero)) = fallback {
            binds.budget.charge(depth + 1)?;
            let Literal::Number(digits, false) = &zero.value else {
                return Err(UNSUPPORTED);
            };
            // The provider emits 0.0 for decimal SUM. It is not a general
            // decimal literal conversion and must never involve f64.
            let value = match (kind, digits.as_str()) {
                (Kind::Int, "0") => Value::Int(0),
                (Kind::BigInt, "0") => Value::BigInt(0),
                (Kind::Decimal { .. }, "0" | "0.0") => Value::Decimal(0),
                _ => return Err(UNSUPPORTED),
            };
            Some(binds.push(BindValue::new(kind, value).ok_or(UNSUPPORTED)?)?)
        } else if fallback.is_some() {
            return Err(UNSUPPORTED);
        } else {
            None
        };
        Ok(Some(Self {
            op,
            column,
            kind,
            fallback,
        }))
    }

    pub fn nullable(&self) -> bool {
        self.fallback.is_none()
    }
    pub fn count_star(&self) -> bool {
        self.column.is_none()
    }

    pub fn origin(&self) -> OutputOrigin {
        let Some(field) = self.column else {
            return OutputOrigin::CountStar;
        };
        OutputOrigin::Computed {
            op: match self.op {
                Op::Count => ComputeOp::Count,
                Op::Sum if self.fallback.is_some() => ComputeOp::SumOrZero,
                Op::Sum => ComputeOp::Sum,
                Op::Min => ComputeOp::Min,
                Op::Avg => ComputeOp::Avg,
                Op::Max => ComputeOp::Max,
            },
            kind: self.kind,
            nullable: self.nullable(),
            columns: vec![field.id()],
            slots: self.fallback.into_iter().map(|slot| slot.0).collect(),
        }
    }

    pub fn emit(&self, out: &mut Emitter, depth: usize) -> Result<()> {
        out.budget.charge(depth)?;
        if self.fallback.is_some() {
            out.budget.charge(depth + 1)?;
            out.budget.charge(depth + 1)?;
            out.sql.push_str("COALESCE(");
        }
        out.sql.push_str(match self.op {
            Op::Count => "count(",
            Op::Sum => "sum(",
            Op::Avg => return self.average(out, depth),
            Op::Min => "min(",
            Op::Max => "max(",
        });
        if let Some(col) = self.column {
            out.budget
                .charge(depth + 1 + usize::from(self.fallback.is_some()))?;
            col.emit(&mut out.sql, &mut out.inputs);
        } else {
            out.sql.push('*');
        }
        out.sql.push_str(")::");
        pg_type(&mut out.sql, self.kind);
        if let Some(slot) = self.fallback {
            write!(out.sql, ", ${}::", slot.0).unwrap();
            pg_type(&mut out.sql, self.kind);
            out.sql.push_str(")::");
            pg_type(&mut out.sql, self.kind);
        }
        Ok(())
    }
}

impl Aggregate<'_> {
    fn average(&self, out: &mut Emitter, depth: usize) -> Result<()> {
        let field = self.column.ok_or(UNSUPPORTED)?;
        out.budget.charge(depth + 1)?;
        let mut col = String::new();
        field.emit(&mut col, &mut out.inputs);
        let mut sum = format!("sum({col})::");
        pg_type(&mut sum, sum_kind(field.column.kind)?);
        let count = format!("count({col})");
        // Check SUM in its own domain before dividing, even if the mean fits.
        // PG numeric division and a later cast can double-round. Work in
        // units of the *result* scale and round ties away from zero via div.
        if let Kind::Decimal { scale, .. } = self.kind {
            let multiplier = 10u128.pow(scale.into());
            let unit = format!("0.{}1", "0".repeat(usize::from(scale) - 1));
            write!(out.sql,
                "(sign({sum}) * div(2 * abs({sum}) * {multiplier} + {count}::numeric, NULLIF(2 * {count}::numeric, 0)) * {unit})::"
            ).unwrap();
        } else {
            // With two integral operands PG division truncates toward zero.
            write!(out.sql, "({sum} / NULLIF({count}, 0))::").unwrap();
        }
        pg_type(&mut out.sql, self.kind);
        Ok(())
    }
}
