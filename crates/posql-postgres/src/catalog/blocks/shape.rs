//! Structural checks cannot depend on table contents, a statement cache hit
//! or the number of rows a query happens to return.
use super::*;
use posql_core::{BindValue, MAX_COLUMNS, OutputOrigin, PageBounds};

fn size(block: &SelectBlock) -> Result<usize> {
    ensure(
        (1..=3).contains(&block.sources.len())
            && block.joins.len() == block.sources.len() - 1
            && (1..=MAX_COLUMNS).contains(&block.outputs.len())
            && block.order.len() <= 8
            && block.predicates.len() <= 128,
    )?;
    let scalar = usize::from(matches!(block.role, Role::Count(_) | Role::First(_)));
    let predicates: usize = block
        .predicates
        .iter()
        .map(|p| match p {
            Predicate::Compare(..) => 3,
            Predicate::IsNull { .. } => 2,
        })
        .sum();
    let bounds = match block.bounds {
        None => 0,
        Some(PageBounds::Top { .. }) => 1,
        Some(PageBounds::OffsetFetch { .. }) => 2,
    };
    Ok(block.outputs.len()
        + block.order.len()
        + bounds
        + predicates
        + (block.joins.len() + scalar) * 3
        + (block.predicates.len() + scalar).saturating_sub(1))
}

// Replay first uses in T-SQL lexical order. TOP(1) is a dedicated literal.
// Named slots may recur, including in both bounds and arbitrary child blocks.
struct Slots<'a> {
    values: &'a [BindValue],
    reusable: Vec<bool>,
}

impl Slots<'_> {
    fn take(&mut self, slot: usize, literal: bool) -> Result<()> {
        let index = slot.checked_sub(1).ok_or(MISMATCH)?;
        let Some(BindValue::Int(value)) = self.values.get(index) else {
            return Err(MISMATCH);
        };
        if index == self.reusable.len() {
            ensure(!literal || value.is_some())?;
            self.reusable.push(!literal);
            Ok(())
        } else {
            ensure(!literal && self.reusable.get(index) == Some(&true))
        }
    }

    fn visit(&mut self, graph: &BlockPlan, block: &SelectBlock) -> Result<()> {
        if let Some(bounds) = block.bounds {
            ensure(bounds.valid(self.values))?;
            if let PageBounds::Top { take } = bounds {
                let one = matches!(block.role, Role::First(_));
                self.take(take, one)?;
                ensure(!one || self.values[take - 1] == BindValue::Int(Some(1)))?;
            }
        }
        for predicate in &block.predicates {
            match *predicate {
                Predicate::IsNull { field, .. } => {
                    resolve(graph, block, field)?;
                }
                Predicate::Compare(_, a, b) => {
                    ensure(matches!(a, Atom::Field(_)) || matches!(b, Atom::Field(_)))?;
                    for atom in [a, b] {
                        match atom {
                            Atom::Field(field) => {
                                resolve(graph, block, field)?;
                            }
                            Atom::Slot(n) => self.take(n, false)?,
                            Atom::Literal(n) => self.take(n, true)?,
                        }
                    }
                }
            }
        }
        if let Some(PageBounds::OffsetFetch { skip, take }) = block.bounds {
            self.take(skip, false)?;
            self.take(take, false)?;
        }
        Ok(())
    }
}

fn validate_child(child: &SelectBlock, occurrence: u8) -> Result<()> {
    ensure(child.sources == [Source::Base(occurrence)])?;
    match child.role {
        Role::Root => Err(MISMATCH),
        Role::Parent => ensure(child.bounds.is_some() && !child.order.is_empty()),
        Role::Filtered => {
            ensure(child.bounds.is_none() && child.order.is_empty() && !child.predicates.is_empty())
        }
        Role::Count(edge) | Role::First(edge) => {
            ensure(edge.from.0 == occurrence && edge.to.0 == 0 && child.outputs.len() == 1)?;
            match child.role {
                Role::Count(_) => ensure(
                    child.outputs[0].value == Value::CountStar
                        && child.order.is_empty()
                        && child.bounds.is_none(),
                ),
                _ => ensure(
                    matches!(child.outputs[0].value, Value::Field(_))
                        && !child.order.is_empty()
                        && matches!(child.bounds, Some(PageBounds::Top { .. })),
                ),
            }
        }
    }
}

fn topology(graph: &BlockPlan, root: &SelectBlock) -> Result<()> {
    ensure(root.role == Role::Root && root.bounds.is_none())?;
    let mut next = 1;
    let mut occurrences = root.sources.len();
    let mut filtered = false;
    for (i, source) in root.sources.iter().enumerate() {
        match *source {
            Source::Base(n) => ensure(usize::from(n) == i)?,
            Source::Derived(n) => {
                ensure(usize::from(n) == next)?;
                let child = graph.blocks.get(next).ok_or(MISMATCH)?;
                validate_child(child, i as u8)?;
                if i == 0 {
                    ensure(child.role == Role::Parent)?;
                } else {
                    ensure(
                        child.role == Role::Filtered
                            && !filtered
                            && root.joins[i - 1].kind == JoinKind::Left,
                    )?;
                    filtered = true;
                }
                next += 1;
            }
        }
    }
    let mut first = false;
    for output in &root.outputs {
        if let Value::Scalar(n) = output.value {
            ensure(root.sources == [Source::Base(0)] && usize::from(n) == next)?;
            let child = graph.blocks.get(next).ok_or(MISMATCH)?;
            validate_child(child, next as u8)?;
            ensure(matches!(child.role, Role::Count(_) | Role::First(_)))?;
            first |= matches!(child.role, Role::First(_));
            occurrences += 1;
            next += 1;
        }
    }
    ensure(
        next == graph.blocks.len()
            && occurrences == graph.tables.len()
            && (!root.joins.is_empty() || first),
    )
}

pub(super) fn validate(graph: &BlockPlan, spec: &CatalogPlan, plan: &QueryPlan) -> Result<()> {
    ensure(
        spec.join.is_none()
            && spec.relation.is_none()
            && spec.scoped.is_none()
            && spec.page.is_none()
            && spec.read.is_none()
            && (1..=3).contains(&graph.blocks.len())
            && (1..=3).contains(&graph.tables.len())
            && !graph.tables.contains(&0)
            && matches!(plan.source, posql_core::Source::Catalog { table_id, .. }
                if graph.tables.first() == Some(&table_id)),
    )?;
    let mut nodes = 0;
    for block in &graph.blocks {
        nodes += size(block)?;
        ensure(nodes <= 128)?;
    }
    let root = &graph.blocks[0];
    topology(graph, root)?;
    ensure(root.outputs.len() == plan.columns.len())?;
    for (i, out) in root.outputs.iter().enumerate() {
        ensure(
            plan.columns.get(i) == Some(&out.column)
                && spec.outputs.get(i) == Some(&OutputOrigin::Block { ordinal: i as u8 }),
        )?;
    }
    let mut slots = Slots {
        values: &spec.params,
        reusable: Vec::new(),
    };
    // Child indices follow the projection (scalar) or FROM order (derived).
    // The outer WHERE follows both, and root paging is prohibited.
    for block in graph.blocks[1..].iter().chain([root]) {
        slots.visit(graph, block)?;
        for (i, out) in block.outputs.iter().enumerate() {
            match out.value {
                Value::Field(f) => {
                    resolve(graph, block, f)?;
                }
                Value::Scalar(_) => ensure(block.role == Role::Root)?,
                Value::CountStar => ensure(matches!(block.role, Role::Count(_)))?,
            }
            if matches!(block.role, Role::Parent | Role::Filtered) {
                ensure(
                    !out.column.name.is_empty()
                        && !block.outputs[..i]
                            .iter()
                            .any(|other| out.column.name.eq_ignore_ascii_case(&other.column.name)),
                )?;
            }
        }
        for key in &block.order {
            resolve(graph, block, key.field)?;
        }
        for (i, join) in block.joins.iter().enumerate() {
            ensure(matches!(join.kind, JoinKind::Inner | JoinKind::Left))?;
            let a = usize::from(resolve(graph, block, join.from)?.0);
            let b = usize::from(resolve(graph, block, join.to)?.0);
            ensure(a.max(b) == i + 1 && a.min(b) <= i)?;
        }
    }
    ensure(slots.reusable.len() == spec.params.len())
}
