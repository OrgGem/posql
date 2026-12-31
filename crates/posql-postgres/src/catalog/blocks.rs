//! Format 8. Validate a bounded graph and a single lexical bind sequence
//! before I/O. Reconstruct the physical proof under the transaction's locks.
mod shape;

use super::{Checked, MISMATCH, Origin, Relations, Verified, verify_fk};
use posql_catalog::{CatalogSnapshot, MappedColumn};
use posql_core::{
    BlockAtom as Atom, BlockField as Field, BlockPlan, BlockPredicate as Predicate,
    BlockRole as Role, BlockSource as Source, BlockValue as Value, CatalogPlan, JoinKind, Kind,
    QueryPlan, ReadField as Input, ScopeEdge, SelectBlock,
};
use std::collections::BTreeSet;
use tokio_postgres::Client;

type Result<T> = std::result::Result<T, &'static str>;

fn ensure(valid: bool) -> Result<()> {
    valid.then_some(()).ok_or(MISMATCH)
}

pub(super) fn valid_shape(graph: &BlockPlan, spec: &CatalogPlan, plan: &QueryPlan) -> bool {
    shape::validate(graph, spec, plan).is_ok()
}

// Only one level of derived tables is permitted. No recursive indexing of
// producer-supplied references, including when two tables have the same OID.
fn resolve(graph: &BlockPlan, block: &SelectBlock, field: Field) -> Result<Input> {
    match field {
        Field::Base(occ, id) => {
            ensure(block.sources.contains(&Source::Base(occ)) && id != 0)?;
            Ok((occ, id))
        }
        Field::Derived(child, ordinal) => {
            ensure(block.sources.contains(&Source::Derived(child)))?;
            let child = graph.blocks.get(usize::from(child)).ok_or(MISMATCH)?;
            let export = child.outputs.get(usize::from(ordinal)).ok_or(MISMATCH)?;
            let Value::Field(Field::Base(occ, id)) = export.value else {
                return Err(MISMATCH);
            };
            ensure(child.sources == [Source::Base(occ)] && id != 0)?;
            Ok((occ, id))
        }
    }
}

struct Verifier<'a> {
    graph: &'a BlockPlan,
    sources: &'a [&'a Verified<'a>],
    fields: BTreeSet<Input>,
    edges: Vec<ScopeEdge>,
}

type Order = Vec<(Input, bool)>;

impl<'a> Verifier<'a> {
    fn source(&self, occ: u8) -> Result<&'a Verified<'a>> {
        self.sources.get(usize::from(occ)).copied().ok_or(MISMATCH)
    }

    fn input(&mut self, input: Input) -> Result<(&'a MappedColumn, Origin)> {
        let table = self.source(input.0)?;
        let (col, attnum) = table.column(input.1)?;
        ensure(matches!(
            col.kind,
            Kind::Int | Kind::Bit | Kind::NVarChar | Kind::NVarCharN(_)
        ))?;
        self.fields.insert(input);
        Ok((col, (Some(table.oid), Some(attnum))))
    }

    fn int(&mut self, input: Input) -> Result<()> {
        ensure(self.input(input)?.0.kind == Kind::Int)
    }

    fn edge(&mut self, edge: ScopeEdge) -> Result<()> {
        self.int(edge.from)?;
        self.int(edge.to)?;
        ensure(self.source(edge.to.0)?.table.primary_key == [edge.to.1])?;
        self.edges.push(edge);
        Ok(())
    }

    fn predicates(&mut self, block: &SelectBlock) -> Result<()> {
        for pred in &block.predicates {
            match *pred {
                Predicate::IsNull { field, .. } => {
                    self.input(resolve(self.graph, block, field)?)?;
                }
                Predicate::Compare(_, a, b) => {
                    for atom in [a, b] {
                        if let Atom::Field(f) = atom {
                            self.int(resolve(self.graph, block, f)?)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn order(&mut self, block: &SelectBlock) -> Result<Order> {
        let mut order = Vec::new();
        for key in &block.order {
            let input = resolve(self.graph, block, key.field)?;
            self.int(input)?;
            ensure(!order.iter().any(|&(f, _)| input == f))?;
            order.push((input, key.descending));
        }
        Ok(order)
    }

    /// A single FK component can be fixed by the enclosing parent equality.
    /// No other FK or arbitrary WHERE condition makes a key unique.
    fn covers(&self, occ: u8, order: &[(Input, bool)], fixed: Option<u32>) -> Result<()> {
        ensure(
            self.source(occ)?
                .table
                .primary_key
                .iter()
                .all(|&id| Some(id) == fixed || order.iter().any(|&(f, _)| f == (occ, id))),
        )
    }

    fn keys(&mut self, root: &SelectBlock, parent: &Order) -> Result<()> {
        let order = self.order(root)?;
        ensure(order.starts_with(parent))?;
        let mut collection = None;
        for (i, join) in root.joins.iter().enumerate() {
            let edge = ScopeEdge {
                from: resolve(self.graph, root, join.from)?,
                to: resolve(self.graph, root, join.to)?,
            };
            self.edge(edge)?;
            if usize::from(edge.from.0) == i + 1 {
                ensure(collection.replace(edge.from).is_none())?;
            }
        }
        if let Some((occ, fk)) = collection {
            let prefix = if parent.is_empty() {
                self.source(0)?.table.primary_key.len()
            } else {
                parent.len()
            };
            ensure(prefix <= order.len())?;
            self.covers(0, &order[..prefix], None)?;
            self.covers(occ, &order[prefix..], Some(fk))
        } else {
            self.covers(0, &order, None)
        }
    }

    fn project(&mut self, block: &SelectBlock) -> Result<(Vec<Origin>, Vec<usize>)> {
        let mut origins = Vec::new();
        let mut counts = Vec::new();
        let mut occurrences = Vec::new();
        for (i, out) in block.outputs.iter().enumerate() {
            let (kind, nullable, origin, occurrence) = match out.value {
                Value::Field(field) => {
                    let input = resolve(self.graph, block, field)?;
                    let (col, origin) = self.input(input)?;
                    if matches!(block.role, Role::First(_)) {
                        ensure(col.kind == Kind::Int)?;
                    }
                    let extended = block.role == Role::Root
                        && input.0 != 0
                        && block
                            .joins
                            .get(usize::from(input.0) - 1)
                            .ok_or(MISMATCH)?
                            .kind
                            == JoinKind::Left;
                    (col.kind, col.nullable || extended, origin, Some(input.0))
                }
                Value::CountStar => (Kind::Int, true, (None, None), None),
                Value::Scalar(n) => {
                    if matches!(self.graph.blocks[usize::from(n)].role, Role::Count(_)) {
                        counts.push(i);
                    }
                    (Kind::Int, true, (None, None), None)
                }
            };
            ensure((out.column.kind, out.column.nullable) == (kind, nullable))?;
            for (prior, &occ) in block.outputs[..i].iter().zip(&occurrences) {
                if prior.column.name.eq_ignore_ascii_case(&out.column.name) {
                    ensure(matches!((occurrence, occ), (Some(a), Some(b)) if a != b))?;
                }
            }
            occurrences.push(occurrence);
            origins.push(origin);
        }
        Ok((origins, counts))
    }

    fn verify(&mut self, spec: &CatalogPlan) -> Result<Checked> {
        let mut parent = Vec::new();
        for block in &self.graph.blocks[1..] {
            self.predicates(block)?;
            self.project(block)?;
            match block.role {
                Role::Root => return Err(MISMATCH),
                Role::Parent => {
                    parent = self.order(block)?;
                    self.covers(0, &parent, None)?;
                }
                Role::Filtered => {}
                Role::Count(edge) => self.edge(edge)?,
                Role::First(edge) => {
                    self.edge(edge)?;
                    let order = self.order(block)?;
                    self.covers(edge.from.0, &order, Some(edge.from.1))?;
                }
            }
        }
        let root = &self.graph.blocks[0];
        self.predicates(root)?;
        self.keys(root, &parent)?;
        let (origins, scoped_counts) = self.project(root)?;
        ensure(self.fields.iter().eq(&spec.dependencies))?;
        Ok(Checked {
            ids: Relations::ordered(self.sources.iter().map(|t| t.oid)).ok_or(MISMATCH)?,
            typed_rows: true,
            physical: Vec::new(),
            scoped_counts,
            origins: Some(origins),
        })
    }
}

pub(super) async fn verify_sources(
    client: &Client,
    sources: &[&Verified<'_>],
    snapshot: &CatalogSnapshot,
    graph: &BlockPlan,
    plan: &QueryPlan,
) -> Result<Checked> {
    // shape::validate ran before any locks. Each source now carries the real
    // column layout and PK of its base table for the current transaction.
    let mut verifier = Verifier {
        graph,
        sources,
        fields: BTreeSet::new(),
        edges: Vec::new(),
    };
    let checked = verifier.verify(plan.catalog.as_deref().ok_or(MISMATCH)?)?;
    for edge in &verifier.edges {
        let from = verifier.source(edge.from.0)?;
        let to = verifier.source(edge.to.0)?;
        let key = ([from.table.id, edge.from.1], [to.table.id, edge.to.1]);
        ensure(snapshot.joins().contains(&key))?;
        verify_fk(client, from, to, edge.from.1, edge.to.1).await?;
    }
    Ok(checked)
}

#[cfg(test)]
mod tests;
