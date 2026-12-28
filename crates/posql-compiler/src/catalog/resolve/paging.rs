//! Only the new relational and scoped roots use this grammar. The flat
//! single-table path retains its own page contract in all catalog formats.
use super::{Bindings, Slot};
use crate::catalog::Budget;
use crate::{Result, UNSUPPORTED};
use posql_catalog::CatalogSnapshot;
use posql_core::{MAX_ROWS, PageBounds, PageSpec};
use sqlparser::ast::{Query, Select};
use std::fmt::Write;

/// Reserve TOP before binding projections and predicates. OFFSET and FETCH
/// come last in the request, even though PostgreSQL prints LIMIT first.
pub(super) fn begin(
    catalog: &CatalogSnapshot,
    query: &Query,
    select: &Select,
    binds: &mut Bindings<'_>,
) -> Result<Option<Slot>> {
    if (catalog.format() != 6
        && (select.top.is_some() || query.limit_clause.is_some() || query.fetch.is_some()))
        || (select.distinct.is_some() && select.top.is_some() && select.top_before_distinct)
    {
        return Err(UNSUPPORTED);
    }
    select.top.as_ref().map(|top| binds.top(top)).transpose()
}

pub(super) fn bounds(
    query: &Query,
    top: Option<Slot>,
    binds: &mut Bindings<'_>,
) -> Result<Option<PageBounds>> {
    let page = binds.page(top, query.limit_clause.as_ref(), query.fetch.as_ref())?;
    // Sort keys were charged when resolving ORDER BY.
    binds.budget.clauses(0, page.as_ref(), false)?;
    Ok(page.map(|p| match p.skip {
        None => PageBounds::Top { take: p.take.0 },
        Some(skip) => PageBounds::OffsetFetch {
            skip: skip.0,
            take: p.take.0,
        },
    }))
}

pub(super) fn emit(sql: &mut String, budget: &mut Budget, page: Option<&PageSpec>) -> Result<()> {
    match page.map(|p| p.bounds) {
        None => write!(sql, " LIMIT {}", MAX_ROWS + 1).unwrap(),
        Some(PageBounds::Top { take }) => {
            budget.charge(1)?;
            write!(sql, " LIMIT ${take}").unwrap();
        }
        Some(PageBounds::OffsetFetch { skip, take }) => {
            budget.charge(1)?;
            budget.charge(1)?;
            write!(sql, " LIMIT ${take} OFFSET ${skip}").unwrap();
        }
    }
    Ok(())
}
