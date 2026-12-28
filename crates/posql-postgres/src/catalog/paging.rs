//! Format 6. Check the root page independently of the compiler, without
//! interpreting its SQL. Recheck uniqueness under the same locks as the read.
use super::{MISMATCH, Verified};
use posql_core::{
    BindValue, CatalogPlan, JoinKind, Kind, OutputOrigin, PageBounds, PageDomain, PageSpec,
    ScopeUse, ScopeValue, SubqueryOp,
};

type Field = (u8, u32);

fn mapped(output: &OutputOrigin) -> Option<Field> {
    match output {
        OutputOrigin::Mapped {
            occurrence,
            column_id,
        } => Some((*occurrence, *column_id)),
        _ => None,
    }
}

/// Called after checking the relation / scope topology and parameter budget.
pub(super) fn valid_shape(page: &PageSpec, spec: &CatalogPlan) -> bool {
    // TOP precedes every other bind in all supported root SELECTs.
    // OFFSET/FETCH may instead reuse a name already bound in a predicate.
    if !page.valid_shape(&spec.params)
        || matches!(page.bounds, PageBounds::Top { take } if take != 1)
        || !spec.params.iter().all(|p| matches!(p, BindValue::Int(_)))
        || !page
            .order
            .iter()
            .all(|k| spec.dependencies.contains(&k.field))
    {
        return false;
    }
    let ordered = |field| page.order.iter().any(|k| k.field == field);
    let direct = || spec.outputs.iter().all(|o| mapped(o).is_some());
    if let Some(rel) = &spec.relation {
        if rel.set.is_some() {
            return false;
        }
        return match &page.domain {
            PageDomain::Join => {
                !rel.grouped
                    && !rel.distinct
                    && !rel.joins.is_empty()
                    && rel
                        .joins
                        .iter()
                        .all(|edge| matches!(edge.kind, JoinKind::Inner | JoinKind::Left))
                    && direct()
            }
            PageDomain::Group { keys } => {
                rel.grouped
                    && rel.tables.len() == 1
                    && keys.len() == page.order.len()
                    && keys.iter().copied().all(ordered)
                    && spec.outputs.iter().all(|o| {
                        *o == OutputOrigin::CountStar
                            || mapped(o).is_some_and(|field| keys.contains(&field))
                    })
            }
            PageDomain::Distinct { .. } => {
                rel.distinct
                    && rel.tables.len() == 1
                    && spec.outputs.len() == page.order.len()
                    && spec.outputs.iter().all(|o| mapped(o).is_some_and(ordered))
                    && page
                        .order
                        .iter()
                        .all(|k| spec.outputs.iter().any(|o| mapped(o) == Some(k.field)))
            }
            PageDomain::Exists | PageDomain::JoinedGroup | PageDomain::UniqueLookup => false,
        };
    }
    let Some(graph) = &spec.scoped else {
        return false;
    };
    let [root, child] = graph.scopes.as_slice() else {
        return false;
    };
    // scoped::metadata separately checks that the literal 1 has its own
    // child slot and that a shared named bind occurs in every using scope.
    page.domain == PageDomain::Exists
        && root.usage == ScopeUse::Root
        && matches!(
            child.usage,
            ScopeUse::Child {
                parent: 0,
                op: SubqueryOp::Exists | SubqueryOp::NotExists,
                ..
            }
        )
        && root
            .outputs
            .iter()
            .all(|o| matches!(o.value, ScopeValue::Field(_)))
        && page.order.iter().all(|k| k.field.0 == 0)
        && match page.bounds {
            PageBounds::Top { take } => root.slots.contains(&take),
            PageBounds::OffsetFetch { skip, take } => {
                root.slots.contains(&skip) && root.slots.contains(&take)
            }
        }
}

/// All PKs, FKs, origins and dependency membership were checked by the
/// physical verifier. ORDER BY and hidden grouping keys also need int4.
pub(super) fn verify_keys(
    page: &PageSpec,
    spec: &CatalogPlan,
    sources: &[&Verified<'_>],
) -> Result<(), &'static str> {
    for &(i, id) in &spec.dependencies {
        let source = sources.get(usize::from(i)).ok_or(MISMATCH)?;
        if source.column(id)?.0.kind != Kind::Int {
            return Err(MISMATCH);
        }
    }
    verify_order(page, spec, sources)
}

/// v7 also admits typed, hidden WHERE dependencies. Its verifier separately
/// checks each order key is an int before entering the same join proof.
pub(super) fn verify_order(
    page: &PageSpec,
    spec: &CatalogPlan,
    sources: &[&Verified<'_>],
) -> Result<(), &'static str> {
    let mut covered: Vec<_> = page.order.iter().map(|k| k.field).collect();
    let required = match &page.domain {
        PageDomain::Group { .. } | PageDomain::Distinct { .. } => return Ok(()),
        PageDomain::JoinedGroup | PageDomain::UniqueLookup => return Err(MISMATCH),
        PageDomain::Exists => sources.get(..1).ok_or(MISMATCH)?,
        PageDomain::Join => {
            // ADR 0012: mirror posql-compiler's relational/page.rs::prove_join
            // independently under PG locks. Only INNER implies equality.
            let edges = &spec.relation.as_ref().ok_or(MISMATCH)?.joins;
            for _ in edges {
                let before = covered.len();
                for edge in edges.iter().filter(|edge| edge.kind == JoinKind::Inner) {
                    match (covered.contains(&edge.from), covered.contains(&edge.to)) {
                        (true, false) => covered.push(edge.to),
                        (false, true) => covered.push(edge.from),
                        _ => {}
                    }
                }
                if covered.len() == before {
                    break;
                }
            }
            sources
        }
    };
    for (i, source) in required.iter().enumerate() {
        let pk = &source.table.primary_key;
        if pk.is_empty() || pk.iter().any(|&id| !covered.contains(&(i as u8, id))) {
            return Err(MISMATCH);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
