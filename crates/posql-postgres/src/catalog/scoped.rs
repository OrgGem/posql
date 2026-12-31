//! Format 5. Reconstruct the result schema from verified PG relations and
//! scope-local inputs. Only int4 fields participate in these SELECT trees.

use super::{Checked, MISMATCH, Origin, Relations, Verified, distinct, verify_fk};
use posql_catalog::CatalogSnapshot;
use posql_core::{
    BindValue, CatalogPlan, Kind, OutputOrigin, QueryPlan, ScopeField, ScopeSource, ScopeUse,
    ScopeValue, ScopedPlan, SelectScope, SubqueryOp,
};
use tokio_postgres::Client;

type Result<T> = std::result::Result<T, &'static str>;

pub(super) async fn verify_sources(
    client: &Client,
    sources: &[&Verified<'_>],
    snapshot: &CatalogSnapshot,
    graph: &ScopedPlan,
    plan: &QueryPlan,
) -> Result<Checked> {
    // valid_plan has already checked the topology and occurrence bounds.
    let checked = metadata(sources, graph, plan)?;
    for scope in &graph.scopes {
        if let ScopeUse::Child { edge, .. } = scope.usage {
            let from = sources[usize::from(edge.from.0)];
            let to = sources[usize::from(edge.to.0)];
            let fk = ([from.table.id, edge.from.1], [to.table.id, edge.to.1]);
            if !snapshot.joins().contains(&fk) {
                return Err(MISMATCH);
            }
            verify_fk(client, from, to, edge.from.1, edge.to.1).await?;
        }
    }
    Ok(checked)
}

#[derive(Clone, Copy)]
struct Field {
    origin: Origin,
    nullable: bool,
    count: bool,
}

impl Field {
    fn computed(nullable: bool, count: bool) -> Self {
        Self {
            origin: (None, None),
            nullable,
            count,
        }
    }
}

fn metadata(sources: &[&Verified<'_>], graph: &ScopedPlan, plan: &QueryPlan) -> Result<Checked> {
    let spec = plan.catalog.as_deref().ok_or(MISMATCH)?;
    inputs(graph, spec)?;
    let mut resolved: Vec<Vec<Field>> = Vec::new();
    let mut origins = Vec::new();
    let mut scoped_counts = Vec::new();

    for (id, scope) in graph.scopes.iter().enumerate() {
        let field = |input| {
            if !scope.inputs.contains(&input) {
                return Err(MISMATCH);
            }
            match (scope.source, input) {
                (ScopeSource::Table(i), ScopeField::Base(column_id)) => {
                    let table = sources[usize::from(i)];
                    let (column, attnum) = table.column(column_id)?;
                    if column.kind != Kind::Int {
                        return Err(MISMATCH);
                    }
                    Ok(Field {
                        origin: (Some(table.oid), Some(attnum)),
                        nullable: column.nullable,
                        count: false,
                    })
                }
                // A simple CTE projection keeps the original relation and
                // attribute, even across two references. Aggregates do not.
                (ScopeSource::Cte(i), ScopeField::Cte(n)) => resolved
                    .get(usize::from(i))
                    .and_then(|columns| columns.get(usize::from(n)))
                    .copied()
                    .ok_or(MISMATCH),
                _ => Err(MISMATCH),
            }
        };
        // Includes filters, ordering, grouping and both sides of each FK.
        for &input in &scope.inputs {
            field(input)?;
        }
        if let Some(input) = scope.group {
            field(input)?;
        }
        check_projection(graph, scope, id as u8)?;
        let mut columns = Vec::with_capacity(scope.outputs.len());
        for (n, output) in scope.outputs.iter().enumerate() {
            let expected = match output.value {
                ScopeValue::Field(input) => field(input)?,
                ScopeValue::One(_) => Field::computed(false, false),
                ScopeValue::Max(input) => {
                    field(input)?;
                    Field::computed(true, false)
                }
                ScopeValue::CountStar => Field::computed(true, true),
                ScopeValue::Scalar(child) => {
                    let child = graph.scopes.get(usize::from(child)).ok_or(MISMATCH)?;
                    if !matches!(
                        child.usage,
                        ScopeUse::Child {
                            parent: 0,
                            op: SubqueryOp::ScalarSelect,
                            ..
                        }
                    ) {
                        return Err(MISMATCH);
                    }
                    // Even a NOT NULL direct input can return NULL on zero rows.
                    Field::computed(true, child.outputs[0].value == ScopeValue::CountStar)
                }
            };
            if output.column.kind != Kind::Int || output.column.nullable != expected.nullable {
                return Err(MISMATCH);
            }
            if scope.usage == ScopeUse::Root {
                if plan.columns.get(n) != Some(&output.column)
                    || spec.outputs.get(n) != Some(&OutputOrigin::Scoped { ordinal: n as u8 })
                {
                    return Err(MISMATCH);
                }
                origins.push(expected.origin);
                if expected.count {
                    scoped_counts.push(n);
                }
            }
            columns.push(expected);
        }
        resolved.push(columns);
    }
    if origins.len() != plan.columns.len() {
        return Err(MISMATCH);
    }
    Ok(Checked {
        ids: Relations::ordered(sources.iter().map(|s| s.oid)).ok_or(MISMATCH)?,
        physical: Vec::new(),
        typed_rows: true,
        scoped_counts,
        origins: Some(origins),
    })
}

fn inputs(graph: &ScopedPlan, spec: &CatalogPlan) -> Result<()> {
    let mut slots = vec![0; spec.params.len()];
    let mut dependencies = spec.dependencies.iter();
    for scope in &graph.scopes {
        if !distinct(&scope.inputs) || !distinct(&scope.slots) {
            return Err(MISMATCH);
        }
        if let ScopeSource::Table(occurrence) = scope.source {
            for &input in &scope.inputs {
                let ScopeField::Base(id) = input else {
                    return Err(MISMATCH);
                };
                if dependencies.next() != Some(&(occurrence, id)) {
                    return Err(MISMATCH);
                }
            }
        }
        for &n in &scope.slots {
            if !(1..=slots.len()).contains(&n) {
                return Err(MISMATCH);
            }
            slots[n - 1] += 1;
        }
    }
    if dependencies.next().is_some()
        || slots.contains(&0)
        || spec.params.iter().any(|p| p.kind() != Kind::Int)
    {
        return Err(MISMATCH);
    }
    for scope in &graph.scopes {
        for output in &scope.outputs {
            // Named parameters can be shared across scopes. SELECT 1 must
            // consume its own literal slot and may never borrow a user bind.
            if let ScopeValue::One(n) = output.value
                && (!scope.slots.contains(&n)
                    || slots[n - 1] != 1
                    || spec.params[n - 1] != BindValue::Int(Some(1)))
            {
                return Err(MISMATCH);
            }
        }
    }
    Ok(())
}

fn check_projection(graph: &ScopedPlan, scope: &SelectScope, id: u8) -> Result<()> {
    use ScopeValue::{CountStar, Field, Max, One, Scalar};
    use SubqueryOp::{Exists, In, NotExists, NotIn, ScalarSelect, ScalarWhere};
    let valid = match scope.usage {
        ScopeUse::Root => {
            scope.group.is_none()
                && scope.outputs.iter().all(|o| {
                    matches!(o.value, Field(_))
                        || matches!(o.value, Scalar(_)) && !o.column.name.is_empty()
                })
        }
        ScopeUse::Cte => {
            let grouped = scope.group.is_some();
            let aggregate = scope
                .outputs
                .iter()
                .any(|o| matches!(o.value, CountStar | Max(_)));
            grouped == aggregate
                && scope.outputs.iter().enumerate().all(|(i, o)| {
                    !o.column.name.is_empty()
                        && !scope.outputs[..i]
                            .iter()
                            .any(|p| p.column.name.eq_ignore_ascii_case(&o.column.name))
                        && match o.value {
                            Field(input) => scope.group.is_none_or(|g| g == input),
                            CountStar | Max(_) => grouped,
                            _ => false,
                        }
                })
        }
        ScopeUse::Child { parent, op, edge } => {
            for (i, column) in [edge.from, edge.to] {
                if !graph.scopes[usize::from(i)]
                    .inputs
                    .contains(&ScopeField::Base(column))
                {
                    return Err(MISMATCH);
                }
            }
            let value = scope.outputs[0].value;
            match op {
                Exists | NotExists => matches!(value, One(_)),
                In | NotIn => edge.from.0 == id && value == Field(ScopeField::Base(edge.from.1)),
                ScalarSelect | ScalarWhere => {
                    let uses = graph.scopes[usize::from(parent)]
                        .outputs
                        .iter()
                        .filter(|o| o.value == Scalar(id))
                        .count();
                    matches!(value, Field(_) | CountStar | Max(_))
                        && uses == usize::from(op == ScalarSelect)
                }
            }
        }
    };
    if valid { Ok(()) } else { Err(MISMATCH) }
}

#[cfg(test)]
mod tests;
