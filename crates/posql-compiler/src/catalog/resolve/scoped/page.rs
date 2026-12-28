//! An EXISTS predicate filters the outer source without multiplying rows.
//! Require the outer PK and a single direct, already resolved FK edge.
use super::*;
use posql_core::{PageBounds, PageDomain, PageOrder};

impl Resolver<'_, '_> {
    pub(super) fn page(&mut self, bounds: PageBounds) -> Result<()> {
        let [root, child] = self.plan.graph.scopes.as_slice() else {
            return Err(UNSUPPORTED);
        };
        if root.usage != ScopeUse::Root
            || root.source != ScopeSource::Table(0)
            || !matches!(
                child.usage,
                ScopeUse::Child {
                    parent: 0,
                    op: SubqueryOp::Exists | SubqueryOp::NotExists,
                    ..
                }
            )
        {
            return Err(UNSUPPORTED);
        }
        let table = self
            .catalog
            .by_id(self.plan.graph.tables[0])
            .ok_or(UNSUPPORTED)?;
        let mut order = Vec::with_capacity(self.plan.order.len());
        for sort in &self.plan.order {
            let ScopeField::Base(id) = sort.field else {
                return Err(UNSUPPORTED);
            };
            order.push(PageOrder {
                field: (0, id),
                descending: sort.descending,
            });
        }
        if table.primary_key.is_empty()
            || table
                .primary_key
                .iter()
                .any(|&id| !order.iter().any(|k| k.field == (0, id)))
        {
            return Err(UNSUPPORTED);
        }
        let page = PageSpec {
            bounds,
            domain: PageDomain::Exists,
            order,
        };
        if !page.valid_shape(&self.binds.values) {
            return Err(UNSUPPORTED);
        }
        // TOP was recorded before the root projection. Later uses of the
        // same named parameter in either scope must not create extra slots.
        if let PageBounds::OffsetFetch { skip, take } = bounds {
            let slots = &mut self.scope_mut(0).slots;
            for slot in [skip, take] {
                if !slots.contains(&slot) {
                    slots.push(slot);
                }
            }
        }
        self.plan.page = Some(page);
        Ok(())
    }
}
