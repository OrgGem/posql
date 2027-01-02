//! Formats 7–10. Before taking locks, establish a bounded forest of expressions.
//! After checking physical columns and FK edges, derive types, dependencies,
//! slot uses, null-extension, order and cardinality without parsing emitted SQL.
mod collection;
mod scalar;
pub(crate) use collection::ListBinds;

use super::{MISMATCH, Origin, Verified, distinct, paging};
use posql_catalog::{CatalogSnapshot, Table};
use posql_core::{
    BindValue, CatalogPlan, Column, ComputeOp, JoinKind, Kind, OutputOrigin, PageBounds,
    PageDomain, ReadCmp, ReadField as Field, ReadId as Id, ReadNode, ReadOp as Op, ReadProof,
    RelationPlan,
};
pub(super) use scalar::valid_route;
use std::collections::HashSet;

type Result<T> = std::result::Result<T, &'static str>;
type Type = (Kind, bool);

fn ensure(valid: bool) -> Result<()> {
    valid.then_some(()).ok_or(MISMATCH)
}

pub(super) fn valid_shape(spec: &CatalogPlan, read: &ReadProof) -> bool {
    const MAX_NODES: usize = 128;
    let Some(rel) = &spec.relation else {
        return false;
    };
    if spec.blocks.is_some()
        || spec.join.is_some()
        || spec.scoped.is_some()
        || rel.distinct
        || rel.set.is_some()
        || !rel
            .joins
            .iter()
            .all(|j| matches!(j.kind, JoinKind::Inner | JoinKind::Left))
        || !(1..=MAX_NODES).contains(&read.nodes.len())
        || read.outputs.len() != spec.outputs.len()
        || read.groups.len() > 8
        || !distinct(&read.groups)
        || read.having.is_some() && read.groups.is_empty()
        || rel.grouped == read.groups.is_empty()
        || read.order.len() > 8
        || read
            .order
            .iter()
            .enumerate()
            .any(|(i, k)| read.order[..i].iter().any(|other| k.field == other.field))
    {
        return false;
    }
    if let Some(page) = &spec.page {
        if !page.valid_shape(&spec.params)
            || !read.order.is_empty()
            || matches!(page.bounds, PageBounds::Top { take } if take != 1)
        {
            return false;
        }
        match page.domain {
            PageDomain::UniqueLookup
                if !rel.grouped && rel.tables.len() == 1 && read.filter.is_some() => {}
            PageDomain::Join if !rel.grouped => (),
            PageDomain::JoinedGroup if rel.grouped && !rel.joins.is_empty() => (),
            _ => return false,
        }
    }
    // Every node has exactly one parent or is a root. Repeated named
    // parameters use separate leaf nodes referencing a common slot.
    // The MAX_NODES guard above must precede all indexing of these arrays.
    let mut used = [false; MAX_NODES];
    let mut depths = [0u8; MAX_NODES];
    // A missing collection marker must not silently downgrade NOT IN (17..20)
    // to the older positive IN rule, even under a Boolean subtree.
    let mut long_in = [false; MAX_NODES];
    for (i, node) in read.nodes.iter().enumerate() {
        let mut depth = 1;
        let mut child = |id: usize| {
            if id >= i || std::mem::replace(&mut used[id], true) {
                return false;
            }
            depth = depth.max(1 + depths[id]);
            depth <= 16
        };
        let ok = match &node.op {
            Op::IntList { field, .. } => rel.collection_read && child(*field),
            Op::NullInt(_) => rel.collection_read,
            Op::DatePart(_, a) | Op::ToDate(a) | Op::ToDecimal(a) => child(*a),
            Op::DateDiffDay(a, b)
            | Op::DecimalAdd(a, b)
            | Op::DecimalSub(a, b)
            | Op::DecimalMul(a, b)
            | Op::DecimalCoalesce(a, b)
            | Op::And(a, b)
            | Op::Or(a, b)
            | Op::Compare(_, a, b) => child(*a) && child(*b),
            Op::Not(a) | Op::IsNull(a) | Op::IsNotNull(a) => child(*a),
            Op::In(a, args) => {
                (1..=if rel.collection_read { 32 } else { 20 }).contains(&args.len())
                    && child(*a)
                    && args.iter().copied().all(child)
            }
            Op::Case { arms, otherwise } => {
                (1..=4).contains(&arms.len())
                    && arms.iter().all(|&(a, b)| child(a) && child(b))
                    && child(*otherwise)
            }
            Op::Field(_)
            | Op::Slot(_)
            | Op::Literal(_)
            | Op::DecimalZero(_)
            | Op::CountStar
            | Op::CountIf(..)
            | Op::Prefix(..)
            | Op::Exists { .. } => true,
        };
        if !ok {
            return false;
        }
        depths[i] = depth;
        if !rel.collection_read {
            long_in[i] = match &node.op {
                Op::In(_, items) => items.len() > 16,
                Op::And(a, b) | Op::Or(a, b) => long_in[*a] || long_in[*b],
                Op::Not(a) if long_in[*a] => return false,
                _ => false,
            };
        }
    }
    for id in read
        .outputs
        .iter()
        .copied()
        .chain(read.filter)
        .chain(read.having)
    {
        if id >= read.nodes.len() || std::mem::replace(&mut used[id], true) {
            return false;
        }
    }
    used[..read.nodes.len()].iter().all(|v| *v)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Plain,
    Prefix,
    IntList,
    Literal,
}

#[derive(Default)]
struct Inputs {
    fields: Vec<Field>,
    slots: Vec<usize>,
}

// Logical checks cannot supply PG origins. Only the locked path returns
// origins to the caller that verifies RowDescription.
enum Sources<'a> {
    Snapshot(&'a CatalogSnapshot),
    Locked(&'a [&'a Verified<'a>]),
}

struct Check<'a> {
    proof: &'a ReadProof,
    sources: Sources<'a>,
    rel: &'a RelationPlan,
    spec: &'a CatalogPlan,
    fields: HashSet<Field>,
    roles: Vec<Option<Role>>,
    // Format 9 scalar dependencies follow first occurrence in logical
    // SELECT, ON, WHERE, ORDER BY order, regardless of emitted PG order.
    ordered_inputs: bool,
    // Accumulate a projection independently of sibling expressions.
    inputs: Inputs,
}

impl<'a> Check<'a> {
    fn node(&self, id: Id) -> Result<&'a ReadNode> {
        self.proof.nodes.get(id).ok_or(MISMATCH)
    }

    fn table(&self, index: usize) -> Result<&'a Table> {
        match self.sources {
            Sources::Snapshot(catalog) => {
                let id = *self.rel.tables.get(index).ok_or(MISMATCH)?;
                catalog.by_id(id).ok_or(MISMATCH)
            }
            Sources::Locked(tables) => Ok(tables.get(index).ok_or(MISMATCH)?.table),
        }
    }

    fn field(&mut self, field: Field) -> Result<(&'a posql_catalog::MappedColumn, Origin)> {
        let occurrence = usize::from(field.0);
        let (column, origin) = match self.sources {
            Sources::Snapshot(_) => {
                let table = self.table(occurrence)?;
                let column = table
                    .columns
                    .iter()
                    .find(|c| c.id == field.1)
                    .ok_or(MISMATCH)?;
                (column, (None, None))
            }
            Sources::Locked(tables) => {
                let table = *tables.get(occurrence).ok_or(MISMATCH)?;
                let (column, attnum) = table.column(field.1)?;
                (column, (Some(table.oid), Some(attnum)))
            }
        };
        let index = self.fields.len();
        if self.fields.insert(field) && self.ordered_inputs {
            ensure(self.spec.dependencies.get(index) == Some(&field))?;
        }
        if !self.inputs.fields.contains(&field) {
            self.inputs.fields.push(field);
        }
        Ok((column, origin))
    }

    fn field_type(&mut self, field: Field) -> Result<Type> {
        let col = self.field(field)?.0;
        Ok((col.kind, col.nullable || self.rel.null_extended(field.0)))
    }

    fn slot(&mut self, slot: usize, role: Role) -> Result<&'a BindValue> {
        let index = slot.checked_sub(1).ok_or(MISMATCH)?;
        let used = self.roles.get_mut(index).ok_or(MISMATCH)?;
        if let Some(first) = *used {
            ensure(first == role && role != Role::Literal)?;
        } else {
            *used = Some(role);
            if self.ordered_inputs {
                ensure(self.roles[..index].iter().all(Option::is_some))?;
            }
        }
        if !self.inputs.slots.contains(&slot) {
            self.inputs.slots.push(slot);
        }
        self.spec.params.get(index).ok_or(MISMATCH)
    }

    fn constant(&mut self, slot: usize, val: i32) -> Result<()> {
        ensure(*self.slot(slot, Role::Literal)? == BindValue::Int(Some(val)))
    }

    fn term(&mut self, id: Id) -> Result<Type> {
        let node = self.node(id)?;
        let ty = match node.op {
            Op::Field(field) => self.field_type(field)?,
            // Nullability belongs to the declaration. A named parameter can
            // become NULL on a later execution using this statement.
            Op::Slot(slot) => (self.slot(slot, Role::Plain)?.kind(), true),
            Op::NullInt(slot) if self.rel.collection_read => {
                ensure(*self.slot(slot, Role::Literal)? == BindValue::Int(None))?;
                (Kind::Int, true)
            }
            Op::Literal(slot) => {
                ensure(matches!(
                    self.slot(slot, Role::Literal)?,
                    BindValue::Int(Some(_))
                ))?;
                (Kind::Int, false)
            }
            _ => return Err(MISMATCH),
        };
        ensure(ty == (node.kind, node.nullable))?;
        Ok(ty)
    }

    fn prefix(&mut self, f: Field, slot: usize) -> Result<bool> {
        let col = self.field(f)?.0;
        let BindValue::NVarChar {
            units,
            value: Some(s),
        } = self.slot(slot, Role::Prefix)?
        else {
            return Err(MISMATCH);
        };
        // The bind already holds the decoded prefix. Check it could have
        // come from a valid wire pattern, including escapes and terminal %.
        let escape_count = s
            .chars()
            .filter(|c| matches!(c, '%' | '_' | '[' | '\\'))
            .count();
        ensure(
            col.ordinal_prefix
                && col.text_equality
                && col.kind.units() == Some(*units)
                && s.encode_utf16().count() + escape_count < usize::from(*units),
        )?;
        Ok(col.nullable || self.rel.null_extended(f.0))
    }

    fn predicate(&mut self, id: Id, where_clause: bool, under_not: bool) -> Result<bool> {
        let node = self.node(id)?;
        let nullable = match &node.op {
            Op::Compare(op, a, b) => {
                let (kind, left) = self.term(*a)?;
                let (other, right) = self.term(*b)?;
                ensure(
                    kind == other
                        && matches!(
                            kind,
                            Kind::Int
                                | Kind::Decimal {
                                    precision: 12,
                                    scale: 2
                                }
                        ),
                )?;
                match (&self.node(*a)?.op, &self.node(*b)?.op) {
                    (Op::Field(_), _) | (_, Op::Field(_)) => (),
                    (Op::Literal(_), Op::Literal(_)) => ensure(*op == ReadCmp::Eq)?,
                    _ => return Err(MISMATCH),
                }
                left || right
            }
            Op::IsNull(a) | Op::IsNotNull(a) => {
                let Op::Field(field) = self.node(*a)?.op else {
                    return Err(MISMATCH);
                };
                let (kind, _) = self.term(*a)?;
                ensure(kind.units().is_none() || self.field(field)?.0.text_equality)?;
                false
            }
            Op::And(a, b) | Op::Or(a, b) => {
                // Visit both sides even when the first operand permits NULL.
                self.predicate(*a, where_clause, under_not)?
                    | self.predicate(*b, where_clause, under_not)?
            }
            Op::Not(a) => self.predicate(*a, where_clause, true)?,
            Op::IntList { field, slot, one } if self.rel.collection_read && where_clause => {
                ensure(matches!(self.node(*field)?.op, Op::Field(_)))?;
                ensure(self.term(*field)?.0 == Kind::Int)?;
                if let Some(one) = one {
                    self.constant(*one, 1)?;
                }
                ensure(matches!(
                    self.slot(*slot, Role::IntList)?,
                    BindValue::NVarChar { value: Some(_), .. }
                ))?;
                one.is_none()
            }
            Op::In(a, list) => {
                ensure(self.rel.collection_read || !under_not || list.len() <= 16)?;
                ensure(matches!(self.node(*a)?.op, Op::Field(_)))?;
                let (kind, mut null) = self.term(*a)?;
                ensure(kind == Kind::Int)?;
                for &id in list {
                    ensure(matches!(
                        self.node(id)?.op,
                        Op::Slot(_) | Op::Literal(_) | Op::NullInt(_)
                    ))?;
                    let (kind, n) = self.term(id)?;
                    ensure(kind == Kind::Int)?;
                    null |= n;
                }
                null
            }
            Op::Prefix(field, slot) if where_clause => self.prefix(*field, *slot)?,
            _ => return Err(MISMATCH),
        };
        ensure((node.kind, node.nullable) == (Kind::Bit, nullable))?;
        Ok(nullable)
    }

    fn having(&mut self, id: Id) -> Result<()> {
        let node = self.node(id)?;
        let Op::Compare(_, left, right) = node.op else {
            return Err(MISMATCH);
        };
        let count = self.node(left)?;
        ensure(
            count.op == Op::CountStar
                && count.kind == Kind::Int
                && count.nullable
                && matches!(self.node(right)?.op, Op::Slot(_) | Op::Literal(_))
                && self.term(right)?.0 == Kind::Int
                && node.kind == Kind::Bit
                && node.nullable,
        )
    }

    fn case_value(&mut self, id: Id) -> Result<bool> {
        let (kind, nullable) = self.term(id)?;
        ensure(kind == Kind::Int)?;
        Ok(nullable)
    }

    fn projection(&mut self, id: Id, origin: &OutputOrigin, column: &Column) -> Result<Origin> {
        let node = self.node(id)?;
        self.inputs = Inputs::default();
        ensure((node.kind, node.nullable) == (column.kind, column.nullable))?;
        let (op, kind, nullable) = match &node.op {
            Op::Field(field) => {
                let (input, source) = self.field(*field)?;
                ensure(
                    *origin
                        == OutputOrigin::Mapped {
                            occurrence: field.0,
                            column_id: field.1,
                        }
                        && input.kind == column.kind
                        && column.nullable == (input.nullable || self.rel.null_extended(field.0))
                        && (!self.rel.grouped || self.proof.groups.contains(field)),
                )?;
                return Ok(source);
            }
            Op::CountStar => {
                ensure(
                    *origin == OutputOrigin::CountStar
                        && column.kind == Kind::Int
                        && column.nullable,
                )?;
                return Ok((None, None));
            }
            Op::CountIf(field, slot) => {
                ensure(self.field_type(*field)?.0 == Kind::Int)?;
                self.constant(*slot, 1)?;
                (ComputeOp::Count, Kind::Int, true)
            }
            Op::Case { arms, otherwise } if !self.rel.grouped => {
                let mut null = false;
                for &(when, then) in arms {
                    self.predicate(when, false, false)?;
                    null |= self.case_value(then)?;
                }
                null |= self.case_value(*otherwise)?;
                (ComputeOp::Case, Kind::Int, null)
            }
            Op::Exists { one, yes, no } => {
                ensure(
                    self.rel.tables.len() == 1
                        && self.spec.outputs.len() == 1
                        && !self.rel.grouped
                        && self.proof.order.is_empty()
                        && self.spec.page.is_none(),
                )?;
                self.constant(*one, 1)?;
                self.constant(*yes, 1)?;
                self.constant(*no, 0)?;
                (ComputeOp::Case, Kind::Bit, false)
            }
            _ => return Err(MISMATCH),
        };
        let inputs = std::mem::take(&mut self.inputs);
        let expected = OutputOrigin::Computed {
            op,
            kind,
            nullable,
            columns: inputs.fields,
            slots: inputs.slots,
        };
        ensure((column.kind, column.nullable) == (kind, nullable) && *origin == expected)?;
        Ok((None, None))
    }

    // Mirror the compiler's PK proof using the locked primary key, never
    // accepting a predicate solely on the basis of its estimated selectivity.
    fn unique_lookup(&self) -> Result<()> {
        let pk = &self.table(0)?.primary_key;
        let mut keys = HashSet::new();
        let mut todo = vec![self.proof.filter.ok_or(MISMATCH)?];
        while let Some(id) = todo.pop() {
            match self.node(id)?.op {
                Op::And(a, b) => todo.extend([a, b]),
                Op::Compare(ReadCmp::Eq, a, b) => {
                    let ((Op::Field((0, key)), Op::Slot(slot) | Op::Literal(slot))
                    | (Op::Slot(slot) | Op::Literal(slot), Op::Field((0, key)))) =
                        (&self.node(a)?.op, &self.node(b)?.op)
                    else {
                        return Err(MISMATCH);
                    };
                    ensure(matches!(
                        slot.checked_sub(1).and_then(|i| self.spec.params.get(i)),
                        Some(BindValue::Int(Some(_)))
                    ))?;
                    if pk.contains(key) {
                        ensure(keys.insert(*key))?;
                    }
                }
                _ => return Err(MISMATCH),
            }
        }
        ensure(!pk.is_empty() && keys.len() == pk.len())
    }

    fn group_order(&mut self) -> Result<()> {
        let mut order = self.proof.order.as_slice();
        for &field in &self.proof.groups {
            ensure(self.field_type(field)?.0 == Kind::Int)?;
        }
        if let Some(page) = &self.spec.page {
            order = &page.order;
            match page.bounds {
                PageBounds::Top { take } => {
                    let role = if page.domain == PageDomain::UniqueLookup {
                        Role::Literal
                    } else {
                        Role::Plain
                    };
                    self.slot(take, role)?;
                }
                PageBounds::OffsetFetch { skip, take } => {
                    self.slot(skip, Role::Plain)?;
                    self.slot(take, Role::Plain)?;
                }
            }
            let direct = || {
                self.spec
                    .outputs
                    .iter()
                    .all(|o| matches!(o, OutputOrigin::Mapped { .. }))
            };
            match page.domain {
                PageDomain::JoinedGroup => ensure(order.len() == self.proof.groups.len())?,
                PageDomain::Join => {
                    ensure(
                        direct()
                            && self.proof.outputs.iter().all(|&id| {
                                self.proof
                                    .nodes
                                    .get(id)
                                    .is_some_and(|n| n.kind == Kind::Int)
                            }),
                    )?;
                    let Sources::Locked(tables) = self.sources else {
                        return Err(MISMATCH);
                    };
                    paging::verify_order(page, self.spec, tables)?;
                }
                PageDomain::UniqueLookup => {
                    ensure(direct())?;
                    self.unique_lookup()?;
                }
                _ => return Err(MISMATCH),
            }
        }
        for key in order {
            ensure(
                self.field_type(key.field)?.0 == Kind::Int
                    && (!self.rel.grouped || self.proof.groups.contains(&key.field)),
            )?;
        }
        Ok(())
    }
}

/// Called only after valid_shape and physical verification, on cache hits too.
pub(super) fn verify(
    proof: &ReadProof,
    spec: &CatalogPlan,
    rel: &RelationPlan,
    sources: &[&Verified<'_>],
    columns: &[Column],
) -> Result<Vec<Origin>> {
    ensure(
        sources
            .iter()
            .map(|source| source.table.id)
            .eq(rel.tables.iter().copied()),
    )?;
    verify_read(proof, spec, rel, Sources::Locked(sources), columns)
}

fn verify_read(
    proof: &ReadProof,
    spec: &CatalogPlan,
    rel: &RelationPlan,
    sources: Sources<'_>,
    columns: &[Column],
) -> Result<Vec<Origin>> {
    let scalar = scalar::uses_expressions(proof);
    let mut check = Check {
        ordered_inputs: scalar || rel.collection_read,
        proof,
        spec,
        rel,
        sources,
        roles: vec![None; spec.params.len()],
        fields: HashSet::new(),
        inputs: Inputs::default(),
    };
    let mut origins = Vec::new();
    let mut count = 0;
    for ((&id, origin), column) in proof.outputs.iter().zip(&spec.outputs).zip(columns) {
        origins.push(if scalar {
            check.scalar_projection(id, origin, column)?
        } else {
            check.projection(id, origin, column)?
        });
        if matches!(check.node(id)?.op, Op::CountStar | Op::CountIf(..)) {
            count += 1;
        }
    }
    for edge in &rel.joins {
        if let Sources::Snapshot(catalog) = check.sources {
            let from = check.table(usize::from(edge.from.0))?;
            let to = check.table(usize::from(edge.to.0))?;
            ensure(
                catalog
                    .joins()
                    .contains(&([from.id, edge.from.1], [to.id, edge.to.1])),
            )?;
        }
        check.field(edge.from)?;
        check.field(edge.to)?;
    }
    if !rel.grouped && count != 0 {
        ensure(count == origins.len() && proof.order.is_empty() && spec.page.is_none())?;
    }
    if let Some(id) = proof.filter {
        if scalar {
            check.scalar_filter(id)?;
        } else {
            check.predicate(id, true, false)?;
        }
    }
    if let Some(id) = proof.having {
        check.having(id)?;
    }
    if scalar || rel.collection_read {
        check.scalar_order()?;
    }
    check.group_order()?;
    ensure(
        check.roles.iter().all(Option::is_some)
            && check.fields.len() == spec.dependencies.len()
            && spec.dependencies.iter().all(|f| check.fields.contains(f)),
    )?;
    Ok(origins)
}

#[cfg(test)]
mod tests;
