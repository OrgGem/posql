//! Format 9. Check the scalar tree from its bound leaves up, independently
//! of compiler type inference. This path may never carry aggregate or page
//! semantics, even when the only new expression occurs in the WHERE clause.
use super::*;

fn computed(op: &Op) -> Option<ComputeOp> {
    Some(match *op {
        Op::DatePart(unit, _) => ComputeOp::DatePart(unit),
        Op::ToDate(_) => ComputeOp::ToDate,
        Op::DateDiffDay(..) => ComputeOp::DateDiffDay,
        Op::ToDecimal(_) => ComputeOp::ToDecimal,
        Op::DecimalAdd(..) => ComputeOp::DecimalAdd,
        Op::DecimalSub(..) => ComputeOp::DecimalSub,
        Op::DecimalMul(..) => ComputeOp::DecimalMul,
        Op::DecimalCoalesce(..) => ComputeOp::DecimalCoalesce,
        _ => return None,
    })
}

pub(super) fn uses_expressions(proof: &ReadProof) -> bool {
    proof
        .nodes
        .iter()
        .any(|n| computed(&n.op).is_some() || matches!(n.op, Op::DecimalZero(_)))
}

pub(in crate::catalog) fn valid_route(format: u32, spec: &CatalogPlan, columns: &[Column]) -> bool {
    // A scalar may occur only inside WHERE. In that case every output can
    // be Mapped, so output origins alone cannot detect a missing proof.
    let scalar = spec.read.as_ref().filter(|p| uses_expressions(p));
    if spec.relation.as_ref().is_some_and(|r| r.expression_read) != scalar.is_some() {
        return false;
    }
    let Some(proof) = scalar else {
        // A forged origin cannot bypass the expression proof on any format.
        return !spec.outputs.iter().any(|o| {
            matches!(
                o,
                OutputOrigin::Computed {
                    op: ComputeOp::DatePart(_)
                        | ComputeOp::ToDate
                        | ComputeOp::DateDiffDay
                        | ComputeOp::ToDecimal
                        | ComputeOp::DecimalAdd
                        | ComputeOp::DecimalSub
                        | ComputeOp::DecimalMul
                        | ComputeOp::DecimalCoalesce,
                    ..
                }
            )
        });
    };
    matches!(format, 9 | 10)
        && spec
            .relation
            .as_ref()
            .is_some_and(|r| !r.grouped && r.tables.len() <= 2)
        && spec.page.is_none()
        && !proof.order.is_empty()
        && proof.outputs.len() == columns.len()
        && columns.iter().enumerate().all(|(i, c)| {
            (columns.len() == 1 || !c.name.is_empty())
                && !columns[..i]
                    .iter()
                    .any(|p| p.name.eq_ignore_ascii_case(&c.name))
        })
        && proof
            .outputs
            .iter()
            .zip(&spec.outputs)
            .all(|(&id, output)| {
                proof.nodes.get(id).is_some_and(|n| match output {
                    OutputOrigin::Mapped {
                        occurrence,
                        column_id,
                    } => n.op == Op::Field((*occurrence, *column_id)),
                    OutputOrigin::Computed { op, .. } => computed(&n.op) == Some(*op),
                    _ => false,
                })
            })
}

const MONEY: Kind = decimal(12, 2);
const ZERO: Kind = decimal(1, 1);

const fn decimal(precision: u8, scale: u8) -> Kind {
    Kind::Decimal { precision, scale }
}

fn comparable(x: Kind, y: Kind) -> bool {
    match (x, y) {
        (Kind::Int, Kind::Int) => true,
        (Kind::Decimal { scale: a, .. }, Kind::Decimal { scale: b, .. }) => a == b,
        _ => false,
    }
}

fn temporal(k: Kind) -> bool {
    matches!(k, Kind::Date | Kind::DateTime2(3))
}

impl Check<'_> {
    pub(super) fn scalar_order(&self) -> Result<()> {
        let order = &self.proof.order;
        for term in order {
            let (occ, col) = term.field;
            let table = self.sources.get(usize::from(occ)).ok_or(MISMATCH)?.table;
            ensure(table.primary_key.contains(&col))?;
        }
        // A reverse FK can multiply rows, requiring the child's PK too.
        let required = 1 + usize::from(self.rel.joins.first().is_some_and(|j| j.from.0 == 1));
        ensure(self.sources.len() >= required)?;
        for (index, table) in self.sources.iter().take(required).enumerate() {
            let pk = &table.table.primary_key;
            ensure(
                !pk.is_empty()
                    && pk
                        .iter()
                        .all(|&id| order.iter().any(|k| k.field == (index as u8, id))),
            )?;
        }
        Ok(())
    }

    fn scalar_term(&mut self, id: Id) -> Result<Type> {
        let node = self.node(id)?;
        let ty = match node.op {
            Op::Field(_) | Op::Slot(_) | Op::Literal(_) => {
                let ty = self.term(id)?;
                ensure(temporal(ty.0) || matches!(ty.0, Kind::Int | MONEY))?;
                ty
            }
            Op::DatePart(_, child) => {
                let (kind, nullable) = self.scalar_term(child)?;
                ensure(temporal(kind))?;
                (Kind::Int, nullable)
            }
            Op::ToDate(child) => {
                let (kind, nullable) = self.scalar_term(child)?;
                ensure(kind == Kind::DateTime2(3))?;
                (Kind::Date, nullable)
            }
            Op::DateDiffDay(a, b) => {
                // Walk T-SQL operand order even though PG subtracts start from end.
                let (start, left) = self.scalar_term(a)?;
                let (end, right) = self.scalar_term(b)?;
                ensure(temporal(start) && temporal(end))?;
                (Kind::Int, left || right)
            }
            Op::ToDecimal(child) => {
                let (kind, nullable) = self.scalar_term(child)?;
                ensure(kind == Kind::Int)?;
                (MONEY, nullable)
            }
            Op::DecimalAdd(a, b) | Op::DecimalSub(a, b) => {
                let (x, left) = self.scalar_term(a)?;
                let (y, right) = self.scalar_term(b)?;
                ensure(x == MONEY && y == MONEY)?;
                (decimal(13, 2), left || right)
            }
            Op::DecimalMul(a, b) => {
                let (x, left) = self.scalar_term(a)?;
                let (y, right) = self.scalar_term(b)?;
                // SQL Server uses (10,0) for implicit int, in contrast to
                // explicit CAST(int AS decimal(12,2)) in an EF projection.
                let kind = match (x, y) {
                    (MONEY, MONEY) => decimal(25, 4),
                    (MONEY, Kind::Int) | (Kind::Int, MONEY) => decimal(23, 2),
                    _ => return Err(MISMATCH),
                };
                (kind, left || right)
            }
            Op::DecimalCoalesce(a, b) => {
                let (x, left) = self.scalar_term(a)?;
                ensure(x == MONEY)?;
                let other = self.node(b)?;
                let right = if let Op::DecimalZero(slot) = other.op {
                    // Zero is legal only in this position. A literal uses
                    // its own slot and cannot be substituted by a named RPC.
                    let value = self.slot(slot, Role::Literal)?;
                    ensure(
                        other.kind == ZERO
                            && !other.nullable
                            && value.kind() == ZERO
                            && matches!(value, BindValue::Typed(v) if *v.value() == posql_core::Value::Decimal(0)),
                    )?;
                    false
                } else {
                    let (y, right) = self.scalar_term(b)?;
                    ensure(y == MONEY)?;
                    right
                };
                (MONEY, left && right)
            }
            _ => return Err(MISMATCH),
        };
        ensure(ty == (node.kind, node.nullable))?;
        Ok(ty)
    }

    pub(super) fn scalar_filter(&mut self, id: Id) -> Result<bool> {
        let node = self.node(id)?;
        let nullable = match node.op {
            Op::Compare(_, a, b) => {
                let (x, left) = self.scalar_term(a)?;
                let (y, right) = self.scalar_term(b)?;
                ensure(comparable(x, y))?;
                left || right
            }
            Op::IsNull(a) | Op::IsNotNull(a) => {
                self.scalar_term(a)?;
                false
            }
            Op::And(a, b) => self.scalar_filter(a)? | self.scalar_filter(b)?,
            _ => return Err(MISMATCH),
        };
        ensure(node.kind == Kind::Bit && node.nullable == nullable)?;
        Ok(nullable)
    }

    pub(super) fn scalar_projection(
        &mut self,
        id: Id,
        origin: &OutputOrigin,
        column: &Column,
    ) -> Result<Origin> {
        let node = self.node(id)?;
        if matches!(node.op, Op::Field(_)) {
            return self.projection(id, origin, column);
        }
        self.inputs = Inputs::default();
        let op = computed(&node.op).ok_or(MISMATCH)?;
        let (kind, nullable) = self.scalar_term(id)?;
        let inputs = std::mem::take(&mut self.inputs);
        ensure(
            (column.kind, column.nullable) == (kind, nullable)
                && *origin
                    == OutputOrigin::Computed {
                        op,
                        kind,
                        nullable,
                        columns: inputs.fields,
                        slots: inputs.slots,
                    },
        )?;
        Ok((None, None))
    }
}
