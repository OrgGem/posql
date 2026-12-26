//! Resolved single-table expressions for format 3. No client SQL, function
//! spelling, type spelling, alias or literal can enter the emitter.
use super::{Comparison, Slot};
use crate::{Result, UNSUPPORTED};
use posql_catalog::MappedColumn;
use posql_core::{ComputeOp, Kind, OutputOrigin};
use std::fmt::Write;

pub(super) struct Scalar<'a> {
    pub kind: Kind,
    pub nullable: bool,
    pub term: Term<'a>,
}

pub(super) enum Term<'a> {
    Column(&'a MappedColumn),
    Bind(Slot),
    Cast(Box<Scalar<'a>>),
    Add(Box<Scalar<'a>>, Box<Scalar<'a>>),
    Subtract(Box<Scalar<'a>>, Box<Scalar<'a>>),
    Fallback {
        first: Box<Scalar<'a>>,
        second: Box<Scalar<'a>>,
        is_null: bool,
    },
    Case(Box<Condition<'a>>, Box<Scalar<'a>>, Box<Scalar<'a>>),
}

pub(super) enum Condition<'a> {
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
    Not(Box<Self>),
    Compare(Scalar<'a>, Comparison, Scalar<'a>),
    TextEqual(&'a MappedColumn, Slot),
    Null(&'a MappedColumn, bool),
    In(Scalar<'a>, Vec<Scalar<'a>>, bool),
    Between(Scalar<'a>, Scalar<'a>, Scalar<'a>, bool),
}

// Count in both passes. Nested parentheses disappear during resolution,
// and an implicit integer widening may introduce an additional cast.
#[derive(Default)]
pub(super) struct Budget(usize);

impl Budget {
    pub fn clauses(&mut self, order: usize, page: Option<&super::Page>, join: bool) -> Result<()> {
        self.0 += order
            + page.map_or(0, |p| 1 + usize::from(p.skip.is_some()))
            + if join { 3 } else { 0 };
        self.check(1)
    }

    pub fn charge(&mut self, depth: usize) -> Result<()> {
        self.0 += 1;
        self.check(depth)
    }

    fn check(&self, depth: usize) -> Result<()> {
        if depth > 16 || self.0 > 128 {
            return Err(UNSUPPORTED);
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Inputs {
    pub columns: Vec<(u8, u32)>,
    slots: Vec<usize>,
}

impl Inputs {
    pub fn column(&mut self, occurrence: u8, id: u32) {
        if !self.columns.contains(&(occurrence, id)) {
            self.columns.push((occurrence, id));
        }
    }

    pub fn extend(&mut self, other: &Self) {
        for &(occurrence, id) in &other.columns {
            self.column(occurrence, id);
        }
    }

    fn slot(&mut self, slot: Slot) {
        if !self.slots.contains(&slot.0) {
            self.slots.push(slot.0);
        }
    }
}

fn pg_type(sql: &mut String, kind: Kind) {
    sql.push_str(match kind {
        Kind::Bit => "boolean",
        Kind::TinyInt | Kind::SmallInt => "smallint",
        Kind::Int => "integer",
        Kind::BigInt => "bigint",
        Kind::NVarChar | Kind::NVarCharN(_) => "text",
        Kind::Date => "date",
        Kind::Guid => "uuid",
        Kind::VarBinary(_) => "bytea",
        Kind::Real => "real",
        Kind::Float => "double precision",
        Kind::Decimal { precision, scale } => {
            write!(sql, "numeric({precision},{scale})").unwrap();
            return;
        }
        Kind::DateTime2(s) => {
            write!(sql, "timestamp({s})").unwrap();
            return;
        }
    });
}

impl Scalar<'_> {
    pub fn computed(
        &self,
        sql: &mut String,
        inputs: &mut Inputs,
        budget: &mut Budget,
    ) -> Result<OutputOrigin> {
        let op = match self.term {
            Term::Cast(_) => ComputeOp::Cast,
            Term::Add(..) => ComputeOp::Add,
            Term::Subtract(..) => ComputeOp::Subtract,
            Term::Case(..) => ComputeOp::Case,
            Term::Fallback { is_null: true, .. } => ComputeOp::IsNull,
            Term::Fallback { is_null: false, .. } => ComputeOp::Coalesce,
            Term::Column(_) | Term::Bind(_) => return Err(UNSUPPORTED),
        };
        let mut local = Inputs::default();
        self.emit(sql, &mut local, budget, 1)?;
        inputs.extend(&local);
        Ok(OutputOrigin::Computed {
            op,
            kind: self.kind,
            nullable: self.nullable,
            columns: local.columns,
            slots: local.slots,
        })
    }

    fn emit(
        &self,
        sql: &mut String,
        inputs: &mut Inputs,
        budget: &mut Budget,
        depth: usize,
    ) -> Result<()> {
        budget.charge(depth)?;
        match &self.term {
            Term::Column(column) => {
                inputs.column(0, column.id);
                write!(sql, "t0.{}", column.quoted()).unwrap();
                if column.kind.units().is_some() {
                    sql.push_str("::text");
                }
            }
            Term::Bind(slot) => {
                inputs.slot(*slot);
                write!(sql, "${}::", slot.0).unwrap();
                pg_type(sql, self.kind);
            }
            Term::Cast(value) => {
                sql.push('(');
                value.emit(sql, inputs, budget, depth + 1)?;
                sql.push_str(")::");
                pg_type(sql, self.kind);
            }
            Term::Add(left, right) | Term::Subtract(left, right) => {
                sql.push('(');
                left.emit(sql, inputs, budget, depth + 1)?;
                sql.push_str(if matches!(self.term, Term::Add(..)) {
                    " + "
                } else {
                    " - "
                });
                right.emit(sql, inputs, budget, depth + 1)?;
                sql.push(')');
            }
            Term::Fallback { first, second, .. } => {
                sql.push_str("COALESCE(");
                first.emit(sql, inputs, budget, depth + 1)?;
                sql.push_str(", ");
                second.emit(sql, inputs, budget, depth + 1)?;
                sql.push(')');
            }
            Term::Case(condition, yes, no) => {
                sql.push_str("(CASE WHEN ");
                condition.emit(sql, inputs, budget, depth + 1)?;
                sql.push_str(" THEN ");
                yes.emit(sql, inputs, budget, depth + 1)?;
                sql.push_str(" ELSE ");
                no.emit(sql, inputs, budget, depth + 1)?;
                sql.push_str(" END)");
            }
        }
        Ok(())
    }
}

impl Condition<'_> {
    pub fn emit(
        &self,
        sql: &mut String,
        inputs: &mut Inputs,
        budget: &mut Budget,
        depth: usize,
    ) -> Result<()> {
        budget.charge(depth)?;
        match self {
            Self::And(left, right) | Self::Or(left, right) => {
                sql.push('(');
                left.emit(sql, inputs, budget, depth + 1)?;
                sql.push_str(if matches!(self, Self::And(..)) {
                    " AND "
                } else {
                    " OR "
                });
                right.emit(sql, inputs, budget, depth + 1)?;
                sql.push(')');
            }
            Self::Not(inner) => {
                sql.push_str("NOT (");
                inner.emit(sql, inputs, budget, depth + 1)?;
                sql.push(')');
            }
            Self::Compare(lhs, op, rhs) => {
                lhs.emit(sql, inputs, budget, depth + 1)?;
                sql.push_str(op.sql());
                rhs.emit(sql, inputs, budget, depth + 1)?;
            }
            Self::TextEqual(column, slot) => {
                budget.charge(depth + 1)?;
                budget.charge(depth + 1)?;
                inputs.column(0, column.id);
                inputs.slot(*slot);
                super::text_equal(sql, column, *slot);
            }
            Self::Null(column, negated) => {
                budget.charge(depth + 1)?;
                inputs.column(0, column.id);
                write!(sql, "t0.{}", column.quoted()).unwrap();
                sql.push_str(if *negated { " IS NOT NULL" } else { " IS NULL" });
            }
            Self::In(column, values, negated) => {
                column.emit(sql, inputs, budget, depth + 1)?;
                sql.push_str(if *negated { " NOT IN (" } else { " IN (" });
                for (i, value) in values.iter().enumerate() {
                    if i > 0 {
                        sql.push_str(", ");
                    }
                    value.emit(sql, inputs, budget, depth + 1)?;
                }
                sql.push(')');
            }
            Self::Between(column, low, high, negated) => {
                column.emit(sql, inputs, budget, depth + 1)?;
                sql.push_str(if *negated {
                    " NOT BETWEEN "
                } else {
                    " BETWEEN "
                });
                low.emit(sql, inputs, budget, depth + 1)?;
                sql.push_str(" AND ");
                high.emit(sql, inputs, budget, depth + 1)?;
            }
        }
        Ok(())
    }
}
