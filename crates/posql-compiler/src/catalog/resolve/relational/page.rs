//! Resolve a deterministic order on the actual output domain. Equality
//! proofs come only from declared, mandatory FK edges in Sources::bind.
use super::{BoundSelect, Having, SortBy, Value, having::Operand};
use crate::catalog::expr::{Condition, Scalar, Term};
use crate::{Result, UNSUPPORTED};
use posql_core::{BindValue, JoinKind, Kind, PageBounds, PageDomain, PageOrder, PageSpec};

impl BoundSelect<'_> {
    pub(super) fn page(
        &self,
        bounds: PageBounds,
        params: &[BindValue],
        wrapper: bool,
    ) -> Result<PageSpec> {
        if self.items.iter().any(|item| match &item.value {
            Value::Field(field) => field.column.kind != Kind::Int,
            Value::Aggregate(agg) => self.keys.is_empty() || !agg.count_star(),
            Value::Scalar(_) => true,
        }) || self.filter.as_ref().is_some_and(|f| !int_predicate(f))
            || params.iter().any(|v| !matches!(v, BindValue::Int(_)))
        {
            return Err(UNSUPPORTED);
        }
        let mut order = Vec::with_capacity(self.order.len());
        for sort in &self.order {
            let SortBy::Field(field) = sort.key else {
                return Err(UNSUPPORTED);
            };
            if field.column.kind != Kind::Int {
                return Err(UNSUPPORTED);
            }
            order.push(PageOrder {
                field: field.id(),
                descending: sort.descending,
            });
        }
        let domain = if !self.joins.is_empty() {
            self.prove_join(&order)?;
            PageDomain::Join
        } else if self.distinct {
            // derived::compile proves the identity projection before lowering.
            // Verify tuple coverage whether or not a wrapper was present.
            if self.items.len() != order.len() || !self.items.iter().all(|item| {
                matches!(item.value, Value::Field(f) if order.iter().any(|k| k.field == f.id()))
            }) {
                return Err(UNSUPPORTED);
            }
            PageDomain::Distinct { wrapper }
        } else {
            if self.keys.is_empty()
                || self
                    .keys
                    .iter()
                    .any(|field| !order.iter().any(|k| k.field == field.id()))
                || self.having.as_ref().is_some_and(|h| !count_comparison(h))
            {
                return Err(UNSUPPORTED);
            }
            PageDomain::Group {
                keys: self.keys.iter().map(|k| k.id()).collect(),
            }
        };
        let page = PageSpec {
            bounds,
            domain,
            order,
        };
        page.valid_shape(params).then_some(page).ok_or(UNSUPPORTED)
    }

    fn prove_join(&self, order: &[PageOrder]) -> Result<()> {
        if self.joins.is_empty()
            || self.distinct
            || !self.keys.is_empty()
            || self.having.is_some()
            || self.joins.iter().any(|(edge, on)| {
                !matches!(edge.kind, JoinKind::Inner | JoinKind::Left) || !int_predicate(on)
            })
        {
            return Err(UNSUPPORTED);
        }
        cover_keys(
            &self.tables,
            self.joins.iter().map(|(edge, _)| *edge),
            order,
        )
    }
}

pub(super) fn cover_keys(
    tables: &[&posql_catalog::Table],
    edges: impl ExactSizeIterator<Item = posql_core::RelationJoin> + Clone,
    order: &[PageOrder],
) -> Result<()> {
    // At most five edges. Keep ADR 0012 in sync with the independent
    // proof in posql-postgres/src/catalog/paging.rs::verify_keys.
    let mut covered: Vec<_> = order.iter().map(|key| key.field).collect();
    for _ in 0..edges.len() {
        let start = covered.len();
        for edge in edges.clone() {
            // A LEFT equality fails on the null-extended row. The
            // unmatched row is unique per left row, whose PK is still
            // mandatory, even with several aliases of the same table.
            if edge.kind != JoinKind::Inner {
                continue;
            }
            match (covered.contains(&edge.from), covered.contains(&edge.to)) {
                (true, false) => covered.push(edge.to),
                (false, true) => covered.push(edge.from),
                _ => (),
            }
        }
        if start == covered.len() {
            break;
        }
    }
    for (i, table) in tables.iter().enumerate() {
        if table.primary_key.is_empty()
            || table
                .primary_key
                .iter()
                .any(|&id| !covered.contains(&(i as u8, id)))
        {
            return Err(UNSUPPORTED);
        }
    }
    Ok(())
}

fn count_comparison(having: &Having<'_>) -> bool {
    matches!(having,
        Having::Compare(Operand::Aggregate(agg), _, Operand::Bind(_, Kind::Int), Kind::Int)
        | Having::Compare(Operand::Bind(_, Kind::Int), _, Operand::Aggregate(agg), Kind::Int)
        if agg.count_star())
}

// Both recursive checks are for resolved WHERE and ON trees only. They rely
// on ExprScope::condition and ::scalar charging Budget before descending.
fn int_scalar(value: &Scalar<'_>) -> bool {
    value.kind == Kind::Int
        && match &value.term {
            Term::Column(_) | Term::Bind(_) => true,
            Term::Cast(inner) => int_scalar(inner),
            Term::Add(a, b)
            | Term::Subtract(a, b)
            | Term::Fallback {
                first: a,
                second: b,
                ..
            } => int_scalar(a) && int_scalar(b),
            Term::Case(test, a, b) => int_predicate(test) && int_scalar(a) && int_scalar(b),
        }
}

fn int_predicate(condition: &Condition<'_>) -> bool {
    match condition {
        Condition::And(a, b) | Condition::Or(a, b) => int_predicate(a) && int_predicate(b),
        Condition::Not(inner) => int_predicate(inner),
        Condition::Compare(a, _, b) => int_scalar(a) && int_scalar(b),
        Condition::TextEqual(..) => false,
        Condition::Null(field, _) => field.column.kind == Kind::Int,
        Condition::In(a, items, _) => int_scalar(a) && items.iter().all(int_scalar),
        Condition::Between(a, b, c, _) => int_scalar(a) && int_scalar(b) && int_scalar(c),
    }
}
