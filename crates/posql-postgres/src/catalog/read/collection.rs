//! Format 10. Derive parameter roles from the bounded tree before BEGIN.
//! The locked read verifier checks the physical origins and order again.
use super::*;
use tokio_postgres::types::ToSql;

enum Value {
    Integer(Option<i32>),
    Array(Vec<Option<i32>>),
}

// One execution only. Statement keys contain the proof and original parameter
// types, never these values. An empty array remains different from a NULL.
pub(crate) struct ListBinds(Vec<Value>);

impl ListBinds {
    pub(crate) fn values(&self) -> impl ExactSizeIterator<Item = &(dyn ToSql + Sync)> {
        self.0.iter().map(|value| -> &(dyn ToSql + Sync) {
            match value {
                Value::Integer(value) => value,
                Value::Array(value) => value,
            }
        })
    }

    pub(crate) fn decode(
        catalog: &CatalogSnapshot,
        spec: &CatalogPlan,
        rel: &RelationPlan,
        columns: &[Column],
    ) -> Result<Self> {
        let proof = spec.read.as_ref().ok_or(MISMATCH)?;
        ensure(
            catalog.format() == 10
                && !rel.expression_read
                && !rel.grouped
                && rel.tables.len() <= 2
                && spec.page.is_none()
                && !proof.order.is_empty()
                && columns.iter().enumerate().all(|(i, col)| {
                    !col.name.is_empty()
                        && !columns[..i]
                            .iter()
                            .any(|prior| prior.name.eq_ignore_ascii_case(&col.name))
                }),
        )?;
        for (&id, output) in proof.outputs.iter().zip(&spec.outputs) {
            let OutputOrigin::Mapped {
                occurrence,
                column_id,
            } = output
            else {
                return Err(MISMATCH);
            };
            ensure(proof.nodes[id].op == Op::Field((*occurrence, *column_id)))?;
        }

        // Recompute column types, null extension, dependency order, FK and
        // full PK coverage before BEGIN. Only locked verification can provide
        // physical OIDs and attribute numbers, including on statement hits.
        verify_read(proof, spec, rel, Sources::Snapshot(catalog), columns)?;

        let mut slots = Slots {
            spec,
            proof,
            values: Vec::with_capacity(spec.params.len()),
            invocations: 0,
            extended: false,
        };
        slots.filter(proof.filter.ok_or(MISMATCH)?, false)?;
        ensure(slots.extended && slots.values.len() == spec.params.len())?;
        Ok(Self(
            slots.values.into_iter().map(|(_, value)| value).collect(),
        ))
    }
}

struct Slots<'a> {
    spec: &'a CatalogPlan,
    proof: &'a ReadProof,
    values: Vec<(Role, Value)>,
    invocations: usize,
    extended: bool,
}

impl Slots<'_> {
    /// Only a named RPC may reuse its earlier slot. New slots must be
    /// consecutive in T-SQL order, including the 1 in SELECT 1.
    fn bind(&mut self, slot: usize, role: Role) -> Result<&Value> {
        let index = slot.checked_sub(1).ok_or(MISMATCH)?;
        if index == self.values.len() {
            let bind = self.spec.params.get(index).ok_or(MISMATCH)?;
            let value = match (role, bind) {
                (Role::IntList, _) => Value::Array(posql_core::int_list(bind).ok_or(MISMATCH)?),
                (Role::Plain | Role::Literal, BindValue::Int(n)) => Value::Integer(*n),
                _ => return Err(MISMATCH),
            };
            self.values.push((role, value));
        } else {
            ensure(
                role != Role::Literal && self.values.get(index).is_some_and(|(r, _)| *r == role),
            )?;
        }
        Ok(&self.values[index].1)
    }

    fn field(&self, id: Id) -> Result<bool> {
        let node = &self.proof.nodes[id];
        ensure(node.kind == Kind::Int && matches!(node.op, Op::Field(_)))?;
        Ok(node.nullable)
    }

    // valid_shape has already proved node bounds, disjointness and depth.
    fn filter(&mut self, id: Id, negated: bool) -> Result<bool> {
        let node = &self.proof.nodes[id];
        let nullable = match &node.op {
            Op::And(a, b) | Op::Or(a, b) => self.filter(*a, negated)? | self.filter(*b, negated)?,
            Op::Not(a) => self.filter(*a, true)?,
            Op::IsNull(a) | Op::IsNotNull(a) => {
                self.field(*a)?;
                false
            }
            Op::In(a, items) => {
                let mut nullable = self.field(*a)?;
                let mut has_null = false;
                for &id in items {
                    let item = &self.proof.nodes[id];
                    let null = match item.op {
                        Op::Slot(slot) => {
                            self.bind(slot, Role::Plain)?;
                            true
                        }
                        Op::Literal(slot) => {
                            ensure(matches!(
                                self.bind(slot, Role::Literal)?,
                                Value::Integer(Some(_))
                            ))?;
                            false
                        }
                        Op::NullInt(slot) => {
                            ensure(matches!(
                                self.bind(slot, Role::Literal)?,
                                Value::Integer(None)
                            ))?;
                            has_null = true;
                            true
                        }
                        _ => return Err(MISMATCH),
                    };
                    ensure((item.kind, item.nullable) == (Kind::Int, null))?;
                    nullable |= null;
                }
                self.extended |= items.len() > 20 || (items.len() > 16 && (negated || has_null));
                nullable
            }
            Op::IntList { field, slot, one } => {
                self.invocations += 1;
                ensure(self.invocations <= 2)?;
                self.extended = true;
                self.field(*field)?;
                if let Some(one) = one {
                    ensure(matches!(
                        self.bind(*one, Role::Literal)?,
                        Value::Integer(Some(1))
                    ))?;
                }
                self.bind(*slot, Role::IntList)?;
                one.is_none()
            }
            _ => return Err(MISMATCH),
        };
        ensure((node.kind, node.nullable) == (Kind::Bit, nullable))?;
        Ok(nullable)
    }
}
