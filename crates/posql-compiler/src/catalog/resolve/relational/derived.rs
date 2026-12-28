//! The only derived source accepted in format 6 is an identity projection
//! over a single DISTINCT. The outer scope can see only exported ordinals.
use super::{Bindings, BoundSelect, Item, Sort, SortBy, Value, identifier, order_terms, paging};
use crate::catalog::profile::Profile;
use crate::{Result, UNSUPPORTED};
use posql_catalog::CatalogSnapshot;
use posql_core::{BindValue, QueryPlan};
use sqlparser::ast::{
    Distinct, Expr, Query, Select, SelectItem, SetExpr, TableAlias, TableFactor, TableWithJoins,
};

pub(in crate::catalog) fn applies(query: &Query) -> bool {
    matches!(query.body.as_ref(), SetExpr::Select(select)
        if select.from.iter().any(|s| matches!(s.relation, TableFactor::Derived { .. })))
}

fn source(outer: &Select) -> Result<(&str, &Select)> {
    let [
        TableWithJoins {
            relation:
                TableFactor::Derived {
                    lateral: false,
                    subquery,
                    alias:
                        Some(TableAlias {
                            name,
                            columns,
                            at: None,
                            ..
                        }),
                    sample: None,
                },
            joins,
        },
    ] = outer.from.as_slice()
    else {
        return Err(UNSUPPORTED);
    };
    if !joins.is_empty()
        || !columns.is_empty()
        || outer.selection.is_some()
        || subquery.order_by.is_some()
        || subquery.limit_clause.is_some()
        || subquery.fetch.is_some()
    {
        return Err(UNSUPPORTED);
    }
    let SetExpr::Select(inner) = crate::query_body(subquery)? else {
        return Err(UNSUPPORTED);
    };
    let [
        TableWithJoins {
            relation: TableFactor::Table { alias: Some(_), .. },
            joins,
        },
    ] = inner.from.as_slice()
    else {
        return Err(UNSUPPORTED);
    };
    if !joins.is_empty()
        || inner.top.is_some()
        || inner.selection.is_some()
        || !matches!(inner.distinct, Some(Distinct::Distinct))
        || inner.projection.len() != outer.projection.len()
        || inner.projection.iter().any(|item| {
            !matches!(
                item,
                SelectItem::UnnamedExpr(Expr::Identifier(_) | Expr::CompoundIdentifier(_))
            )
        })
    {
        return Err(UNSUPPORTED);
    }
    // BoundSelect::resolve verifies the entire inner SELECT, including
    // hints, alias declarations, grouping and distinct output labels.
    Ok((identifier(name)?, inner))
}

fn ordinal(expr: &Expr, alias: &str, exports: &[Item<'_>]) -> Result<usize> {
    let name = match expr {
        Expr::Identifier(id) => identifier(id)?,
        Expr::CompoundIdentifier(parts) => {
            let [q, id] = parts.as_slice() else {
                return Err(UNSUPPORTED);
            };
            if !identifier(q)?.eq_ignore_ascii_case(alias) {
                return Err(UNSUPPORTED);
            }
            identifier(id)?
        }
        _ => return Err(UNSUPPORTED),
    };
    exports
        .iter()
        .position(|item| item.column.name.eq_ignore_ascii_case(name))
        .ok_or(UNSUPPORTED)
}

pub(in crate::catalog) fn compile(
    catalog: &CatalogSnapshot,
    query: &Query,
    params: &[(String, BindValue)],
    timer: Profile,
) -> Result<QueryPlan> {
    let outer = crate::select_shape(query)?;
    let (alias, inner) = source(outer)?;
    let mut binds = Bindings::new(params, true);
    let top = paging::begin(catalog, query, outer, &mut binds)?;
    let mut plan = BoundSelect::resolve(catalog, inner, None, &mut binds)?;
    for (i, item) in outer.projection.iter().enumerate() {
        binds.budget.charge(1)?;
        let SelectItem::UnnamedExpr(expr) = item else {
            return Err(UNSUPPORTED);
        };
        if ordinal(expr, alias, &plan.items)? != i {
            return Err(UNSUPPORTED);
        }
    }
    for (expr, descending) in order_terms(query.order_by.as_ref(), &mut binds)? {
        let item = &plan.items[ordinal(expr, alias, &plan.items)?];
        let Value::Field(field) = item.value else {
            return Err(UNSUPPORTED);
        };
        plan.order.push(Sort {
            key: SortBy::Field(field),
            descending,
            nullable: item.column.nullable,
        });
    }
    let bounds = paging::bounds(query, top, &mut binds)?.ok_or(UNSUPPORTED)?;
    let params = binds.finish()?;
    let page = plan.page(bounds, &params, true)?;
    timer.emit(|| plan.emit(catalog, params, Some(page)))
}
