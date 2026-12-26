//! Format 4 keeps occurrence identity (including repeated tables) separate
//! from the distinct physical relations locked and verified in this transaction.

use super::{Checked, MISMATCH, Origin, Relations, Verified, verify, verify_fk};
use posql_catalog::{CatalogSnapshot, MappedColumn};
use posql_core::{
    BindValue, CatalogPlan, Column, ComputeOp, Kind, OutputOrigin, QueryPlan, RelationPlan, SetOp,
    Value,
};
use std::collections::{HashMap, HashSet, hash_map::Entry};
use tokio_postgres::{Client, Statement};

type Input = (u8, u32);
type Result<T> = std::result::Result<T, &'static str>;

pub(super) async fn verify_sources(
    client: &Client,
    check: &Statement,
    snapshot: &CatalogSnapshot,
    rel: &RelationPlan,
    plan: &QueryPlan,
) -> Result<Checked> {
    // The caller acquired all locks before this point. Never skip the
    // verification of an input even if its SELECT cannot produce any rows.
    let mut physical = HashMap::new();
    for &id in &rel.tables {
        if let Entry::Vacant(vacant) = physical.entry(id) {
            let table = snapshot.by_id(id).ok_or(MISMATCH)?;
            vacant.insert(verify(client, check, snapshot, table).await?);
        }
    }
    let sources = rel
        .tables
        .iter()
        .map(|id| &physical[id])
        .collect::<Vec<_>>();
    let spec = plan.catalog.as_deref().ok_or(MISMATCH)?;
    let scope = Scope::new(rel, &sources, spec)?;
    for edge in &rel.joins {
        let from = scope.table(edge.from.0)?;
        let to = scope.table(edge.to.0)?;
        let fk = ([from.table.id, edge.from.1], [to.table.id, edge.to.1]);
        if !snapshot.joins().contains(&fk)
            || !scope.dependencies.contains(&edge.from)
            || !scope.dependencies.contains(&edge.to)
        {
            return Err(MISMATCH);
        }
        verify_fk(client, from, to, edge.from.1, edge.to.1).await?;
    }
    let ids = Relations::ordered(sources.iter().map(|t| t.oid)).ok_or(MISMATCH)?;
    let origins = spec
        .outputs
        .iter()
        .zip(&plan.columns)
        .map(|(output, column)| scope.origin(output, column))
        .collect::<Result<_>>()?;
    Ok(Checked {
        ids,
        typed_rows: true,
        origins: Some(origins),
    })
}

struct Scope<'a> {
    rel: &'a RelationPlan,
    sources: &'a [&'a Verified<'a>],
    dependencies: HashSet<Input>,
    params: &'a [BindValue],
}

impl<'a> Scope<'a> {
    fn new(
        rel: &'a RelationPlan,
        sources: &'a [&'a Verified<'a>],
        spec: &'a CatalogPlan,
    ) -> Result<Self> {
        let scope = Self {
            rel,
            sources,
            dependencies: spec.dependencies.iter().copied().collect(),
            params: &spec.params,
        };
        if scope.dependencies.len() != spec.dependencies.len() {
            return Err(MISMATCH);
        }
        // Includes non-projected columns used for ON, WHERE, HAVING and sort.
        for &(occurrence, id) in &spec.dependencies {
            scope.table(occurrence)?.column(id)?;
        }
        Ok(scope)
    }

    fn table(&self, occurrence: u8) -> Result<&Verified<'a>> {
        self.sources
            .get(usize::from(occurrence))
            .copied()
            .ok_or(MISMATCH)
    }

    fn column(&self, input: Input) -> Result<(&MappedColumn, i16)> {
        if !self.dependencies.contains(&input) {
            return Err(MISMATCH);
        }
        self.table(input.0)?.column(input.1)
    }

    fn origin(&self, output: &OutputOrigin, column: &Column) -> Result<Origin> {
        match output {
            OutputOrigin::Mapped {
                occurrence,
                column_id,
            } if self.rel.set.is_none() => {
                let (input, attnum) = self.column((*occurrence, *column_id))?;
                if column.kind != input.kind
                    || (self.rel.distinct && set_type(input.kind, input.kind).is_none())
                    || column.nullable != (input.nullable || self.rel.null_extended(*occurrence))
                {
                    return Err(MISMATCH);
                }
                Ok((Some(self.table(*occurrence)?.oid), Some(attnum)))
            }
            OutputOrigin::CountStar
                if self.rel.set.is_none()
                    && !self.rel.distinct
                    && column.kind == Kind::Int
                    && column.nullable =>
            {
                Ok((None, None))
            }
            OutputOrigin::Computed {
                op,
                kind,
                nullable,
                columns,
                slots,
            } if column.kind == *kind && column.nullable == *nullable => {
                if self.rel.set.is_none()
                    && !self.rel.distinct
                    && super::scalar(output, &self.dependencies, self.params.len())
                {
                    return Ok((None, None));
                }
                // PostgreSQL won't attach a physical origin to an aggregate or
                // the result of a set operation. Reconstruct the allowed type
                // and nullability from the verified inputs before accepting it.
                let expected = self.computed(*op, columns, slots)?;
                if (*kind, *nullable) != expected {
                    return Err(MISMATCH);
                }
                Ok((None, None))
            }
            _ => Err(MISMATCH),
        }
    }

    fn computed(&self, op: ComputeOp, columns: &[Input], slots: &[usize]) -> Result<(Kind, bool)> {
        if let Some(set) = self.rel.set {
            let [left @ (0, _), right @ (1, _)] = columns else {
                return Err(MISMATCH);
            };
            if op != ComputeOp::Set || !slots.is_empty() {
                return Err(MISMATCH);
            }
            let (left, _) = self.column(*left)?;
            let (right, _) = self.column(*right)?;
            let kind = set_type(left.kind, right.kind).ok_or(MISMATCH)?;
            let nullable =
                left.nullable || (matches!(set, SetOp::Union | SetOp::UnionAll) && right.nullable);
            return Ok((kind, nullable));
        }

        if self.rel.distinct {
            return Err(MISMATCH);
        }
        let [input] = columns else {
            return Err(MISMATCH);
        };
        let (source, _) = self.column(*input)?;
        let kind = aggregate_type(op, source.kind).ok_or(MISMATCH)?;
        if op == ComputeOp::SumOrZero {
            let [slot] = slots else { return Err(MISMATCH) };
            let zero = self
                .params
                .get(slot.checked_sub(1).ok_or(MISMATCH)?)
                .ok_or(MISMATCH)?;
            if zero.kind() != kind || !is_zero(zero) {
                return Err(MISMATCH);
            }
        } else if !slots.is_empty() {
            return Err(MISMATCH);
        }
        Ok((kind, op != ComputeOp::SumOrZero))
    }
}

fn is_zero(value: &BindValue) -> bool {
    match value {
        BindValue::Int(Some(0)) => true,
        BindValue::Typed(v) => matches!(v.value(), Value::BigInt(0) | Value::Decimal(0)),
        _ => false,
    }
}

fn aggregate_type(op: ComputeOp, source: Kind) -> Option<Kind> {
    use Kind::*;
    match op {
        ComputeOp::Count => Some(Int),
        ComputeOp::Min | ComputeOp::Max => match source {
            TinyInt | SmallInt | Int | BigInt | Decimal { .. } | Date | DateTime2(_) => {
                Some(source)
            }
            _ => None,
        },
        ComputeOp::Sum | ComputeOp::Avg | ComputeOp::SumOrZero => match source {
            TinyInt | SmallInt | Int => Some(Int),
            BigInt => Some(BigInt),
            Decimal { scale, .. } => Some(Decimal {
                precision: 38,
                scale: if op == ComputeOp::Avg {
                    scale.max(6)
                } else {
                    scale
                },
            }),
            _ => None,
        },
        _ => None,
    }
}

fn set_type(left: Kind, right: Kind) -> Option<Kind> {
    use Kind::*;
    if left == right && matches!(left, Bit | Decimal { .. } | Date | DateTime2(_)) {
        return Some(left);
    }
    let integers = [TinyInt, SmallInt, Int, BigInt];
    let rank = |kind| integers.iter().position(|k| *k == kind);
    Some(integers[rank(left)?.max(rank(right)?)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinct_requires_eligible_direct_columns() {
        let catalog =
            CatalogSnapshot::parse(include_str!("../../../posql-catalog/src/lab-v4.toml")).unwrap();
        let query = |sql| posql_compiler::compile_catalog_typed(&catalog, sql, &[]).unwrap();
        let plan = query("SELECT DISTINCT Id FROM dbo.Products");
        let spec = plan.catalog.as_ref().unwrap();
        let rel = spec.relation.as_ref().unwrap();
        let table = Verified {
            table: catalog.by_id(30).unwrap(),
            oid: 9,
            attnums: (1..=13).collect(),
        };
        let sources = [&table];
        let check = |p: &QueryPlan| {
            let spec = p.catalog.as_ref().unwrap();
            Scope::new(rel, &sources, spec)
                .unwrap()
                .origin(&spec.outputs[0], &p.columns[0])
        };
        assert_eq!(check(&plan), Ok((Some(9), Some(1))));
        for sql in [
            "SELECT Label FROM dbo.Products",
            "SELECT CAST(Id AS bigint) AS Wide FROM dbo.Products",
        ] {
            assert_eq!(check(&query(sql)), Err(MISMATCH));
        }
    }
}
