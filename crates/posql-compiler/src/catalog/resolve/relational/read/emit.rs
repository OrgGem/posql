//! Rendering visits only resolved IDs and physical names from the snapshot.
use super::super::Emitter;
use super::{Budget, CatalogSnapshot, QueryPlan, Read, ReadField, ReadId, ReadOp};
use crate::catalog::{FieldRef, Slot, expr::pg_type};
use crate::{Result, UNSUPPORTED};
use posql_core::{ComputeOp, DateUnit, JoinKind, OutputOrigin, ReadCmp};
use std::fmt::Write;

impl Read<'_> {
    fn field(&self, (occurrence, id): ReadField) -> Result<FieldRef<'_>> {
        let column = self.tables[occurrence as usize]
            .columns
            .iter()
            .find(|c| c.id == id)
            .ok_or(UNSUPPORTED)?;
        Ok(FieldRef { occurrence, column })
    }

    pub(super) fn emit(self, catalog: &CatalogSnapshot) -> Result<(QueryPlan, Budget)> {
        let mut out = Emitter::default();
        if let [id] = self.proof.outputs.as_slice()
            && let ReadOp::Exists { one, yes, no } = self.proof.nodes[*id].op
        {
            // The child filter owns its dependencies. Only the three
            // structural constants originate from the scalar projection.
            super::singleton::charge(&mut out.budget)?;
            write!(
                out.sql,
                "SELECT CASE WHEN EXISTS (SELECT ${one}::integer FROM ONLY {} AS t0",
                self.tables[0].quoted()
            )
            .unwrap();
            if let Some(root) = self.proof.filter {
                out.sql.push_str(" WHERE ");
                self.expression(root, &mut out, 3)?;
            }
            write!(
                out.sql,
                r#") THEN ${yes}::integer::boolean ELSE ${no}::integer::boolean END AS "v0""#
            )
            .unwrap();
            out.outputs.push(OutputOrigin::Computed {
                op: ComputeOp::Case,
                kind: posql_core::Kind::Bit,
                nullable: false,
                columns: Vec::new(),
                slots: vec![one, yes, no],
            });
        } else {
            self.select(&mut out)?;
        }
        out.columns = self.columns;
        let (mut plan, budget) = out.finish(catalog, self.relation, self.params, self.page)?;
        plan.catalog.as_mut().ok_or(UNSUPPORTED)?.read = Some(self.proof);
        Ok((plan, budget))
    }

    fn select(&self, out: &mut Emitter) -> Result<()> {
        out.sql.push_str("SELECT ");
        for (i, &id) in self.proof.outputs.iter().enumerate() {
            if i > 0 {
                out.sql.push_str(", ");
            }
            let mut prior = std::mem::take(&mut out.inputs);
            self.expression(id, out, 1)?;
            let node = &self.proof.nodes[id];
            prior.extend(&out.inputs);
            let inputs = std::mem::replace(&mut out.inputs, prior);
            out.outputs.push(match node.op {
                ReadOp::Field((occurrence, column_id)) => OutputOrigin::Mapped {
                    occurrence,
                    column_id,
                },
                ReadOp::CountStar => OutputOrigin::CountStar,
                _ => OutputOrigin::Computed {
                    op: match node.op {
                        ReadOp::CountIf(..) => ComputeOp::Count,
                        ReadOp::Case { .. } => ComputeOp::Case,
                        ReadOp::DatePart(unit, _) => ComputeOp::DatePart(unit),
                        ReadOp::ToDate(_) => ComputeOp::ToDate,
                        ReadOp::DateDiffDay(..) => ComputeOp::DateDiffDay,
                        ReadOp::ToDecimal(_) => ComputeOp::ToDecimal,
                        ReadOp::DecimalAdd(..) => ComputeOp::DecimalAdd,
                        ReadOp::DecimalSub(..) => ComputeOp::DecimalSub,
                        ReadOp::DecimalMul(..) => ComputeOp::DecimalMul,
                        ReadOp::DecimalCoalesce(..) => ComputeOp::DecimalCoalesce,
                        _ => return Err(UNSUPPORTED),
                    },
                    kind: node.kind,
                    nullable: node.nullable,
                    columns: inputs.columns,
                    slots: inputs.slots,
                },
            });
            write!(out.sql, r#" AS "v{i}""#).unwrap();
        }
        write!(out.sql, " FROM ONLY {} AS t0", self.tables[0].quoted()).unwrap();
        for (i, edge) in self.relation.joins.iter().enumerate() {
            let kind = match edge.kind {
                JoinKind::Inner => "INNER",
                JoinKind::Left => "LEFT",
                _ => return Err(UNSUPPORTED),
            };
            let index = i + 1;
            out.budget.clauses(0, None, true)?;
            write!(
                out.sql,
                " {kind} JOIN ONLY {} AS t{index} ON ",
                self.tables[index].quoted()
            )
            .unwrap();
            self.field(edge.from)?.emit(&mut out.sql, &mut out.inputs);
            out.sql.push_str(" = ");
            self.field(edge.to)?.emit(&mut out.sql, &mut out.inputs);
        }
        if let Some(root) = self.proof.filter {
            out.sql.push_str(" WHERE ");
            self.expression(root, out, 1)?;
        }
        for (i, &field) in self.proof.groups.iter().enumerate() {
            out.budget.charge(1)?;
            out.sql.push_str(if i == 0 { " GROUP BY " } else { ", " });
            self.field(field)?.emit(&mut out.sql, &mut out.inputs);
        }
        if let Some(root) = self.proof.having {
            out.sql.push_str(" HAVING ");
            self.expression(root, out, 1)?;
        }
        let order = self.page.as_ref().map_or(&self.proof.order, |p| &p.order);
        for (i, key) in order.iter().enumerate() {
            out.budget.charge(1)?;
            out.sql.push_str(if i == 0 { " ORDER BY " } else { ", " });
            let field = self.field(key.field)?;
            field.emit(&mut out.sql, &mut out.inputs);
            out.sql
                .push_str(if key.descending { " DESC" } else { " ASC" });
            if field.column.nullable || self.relation.null_extended(field.occurrence) {
                out.sql.push_str(if key.descending {
                    " NULLS LAST"
                } else {
                    " NULLS FIRST"
                });
            }
        }
        Ok(())
    }

    fn expression(&self, id: ReadId, out: &mut Emitter, depth: usize) -> Result<()> {
        out.budget.charge(depth)?;
        let next = depth + 1;
        let node = &self.proof.nodes[id];
        match &node.op {
            ReadOp::IntList { field, slot, one } => {
                out.sql.push('(');
                if let Some(one) = one {
                    out.inputs.slot(Slot(*one));
                    write!(out.sql,"EXISTS (SELECT ${one}::integer FROM pg_catalog.unnest(${slot}::int4[]) AS x(v) WHERE x.v IS NOT DISTINCT FROM ").unwrap();
                    self.expression(*field, out, next)?;
                } else {
                    self.expression(*field, out, next)?;
                    write!(out.sql, " = ANY(${slot}::int4[]").unwrap();
                }
                out.inputs.slot(Slot(*slot));
                out.sql.push_str("))");
            }
            ReadOp::Field(key) => self.field(*key)?.emit(&mut out.sql, &mut out.inputs),
            ReadOp::Slot(slot)
            | ReadOp::Literal(slot)
            | ReadOp::NullInt(slot)
            | ReadOp::DecimalZero(slot) => {
                out.inputs.slot(Slot(*slot));
                write!(out.sql, "${slot}::").unwrap();
                pg_type(&mut out.sql, node.kind);
            }
            ReadOp::Compare(_, a, b) | ReadOp::And(a, b) | ReadOp::Or(a, b) => {
                let op = match node.op {
                    ReadOp::And(..) => " AND ",
                    ReadOp::Or(..) => " OR ",
                    ReadOp::Compare(cmp, ..) => match cmp {
                        ReadCmp::Eq => " = ",
                        ReadCmp::Ne => " <> ",
                        ReadCmp::Lt => " < ",
                        ReadCmp::Le => " <= ",
                        ReadCmp::Gt => " > ",
                        ReadCmp::Ge => " >= ",
                    },
                    _ => return Err(UNSUPPORTED),
                };
                out.sql.push('(');
                self.expression(*a, out, next)?;
                out.sql.push_str(op);
                self.expression(*b, out, next)?;
                out.sql.push(')');
            }
            ReadOp::Not(arg) => {
                out.sql.push_str("(NOT ");
                self.expression(*arg, out, next)?;
                out.sql.push(')');
            }
            ReadOp::IsNull(arg) | ReadOp::IsNotNull(arg) => {
                out.sql.push('(');
                self.expression(*arg, out, next)?;
                out.sql.push_str(if matches!(node.op, ReadOp::IsNull(_)) {
                    " IS NULL)"
                } else {
                    " IS NOT NULL)"
                });
            }
            ReadOp::In(id, list) => {
                out.sql.push('(');
                self.expression(*id, out, next)?;
                out.sql.push_str(" IN (");
                for (i, item) in list.iter().enumerate() {
                    if i > 0 {
                        out.sql.push_str(", ");
                    }
                    self.expression(*item, out, next)?;
                }
                out.sql.push_str("))");
            }
            ReadOp::Prefix(key, slot) => {
                out.budget.charge(next)?;
                out.budget.charge(next)?;
                out.sql.push_str("pg_catalog.starts_with(");
                self.field(*key)?.emit(&mut out.sql, &mut out.inputs);
                write!(out.sql, r#" COLLATE pg_catalog."C", ${slot}::text)"#).unwrap();
            }
            ReadOp::CountStar => out.sql.push_str("count(*)::integer"),
            ReadOp::CountIf(field, slot) => {
                super::aggregate::charge(&mut out.budget, next)?;
                out.inputs.slot(Slot(*slot));
                out.sql.push_str("count(CASE WHEN ");
                self.field(*field)?.emit(&mut out.sql, &mut out.inputs);
                write!(out.sql, " IS NOT NULL THEN ${slot}::integer END)::integer").unwrap();
            }
            ReadOp::Case { arms, otherwise } => {
                out.sql.push_str("CASE");
                for (test, value) in arms {
                    out.sql.push_str(" WHEN ");
                    self.expression(*test, out, next)?;
                    out.sql.push_str(" THEN ");
                    self.expression(*value, out, next)?;
                }
                out.sql.push_str(" ELSE ");
                self.expression(*otherwise, out, next)?;
                out.sql.push_str(" END");
            }
            ReadOp::DatePart(unit, x) => {
                out.sql.push_str(match unit {
                    DateUnit::Year => "EXTRACT(YEAR FROM ",
                    DateUnit::Month => "EXTRACT(MONTH FROM ",
                    DateUnit::Day => "EXTRACT(DAY FROM ",
                });
                self.expression(*x, out, next)?;
                out.sql.push_str(")::integer");
            }
            ReadOp::ToDate(x) => {
                self.expression(*x, out, next)?;
                out.sql.push_str("::date");
            }
            ReadOp::DateDiffDay(start, end) => {
                // Record fields and slots in logical input order. Reverse only
                // rendered operands to count midnight boundaries, not durations.
                out.sql.push('(');
                let offset = out.sql.len();
                self.expression(*start, out, next)?;
                let first = out.sql.split_off(offset);
                self.expression(*end, out, next)?;
                write!(out.sql, "::date - {first}::date)").unwrap();
            }
            ReadOp::ToDecimal(x) => {
                self.expression(*x, out, next)?;
                out.sql.push_str("::");
                pg_type(&mut out.sql, node.kind);
            }
            ReadOp::DecimalAdd(a, b)
            | ReadOp::DecimalSub(a, b)
            | ReadOp::DecimalMul(a, b)
            | ReadOp::DecimalCoalesce(a, b) => {
                let (prefix, sep) = match node.op {
                    ReadOp::DecimalAdd(..) => ("(", " + "),
                    ReadOp::DecimalSub(..) => ("(", " - "),
                    ReadOp::DecimalMul(..) => ("(", " * "),
                    ReadOp::DecimalCoalesce(..) => ("COALESCE(", ", "),
                    _ => return Err(UNSUPPORTED),
                };
                out.sql.push_str(prefix);
                self.expression(*a, out, next)?;
                out.sql.push_str(sep);
                self.expression(*b, out, next)?;
                out.sql.push_str(")::");
                pg_type(&mut out.sql, node.kind);
            }
            ReadOp::Exists { .. } => return Err(UNSUPPORTED),
        }
        Ok(())
    }
}
