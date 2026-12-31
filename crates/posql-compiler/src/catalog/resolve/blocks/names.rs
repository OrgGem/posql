//! Resolution and key coverage are based on physical occurrences, never on
//! the spelling or position of an output label.
use super::*;

pub(super) struct Input<'a> {
    pub table: &'a Table,
    pub qualifier: String,
    pub aliased: bool,
    pub occurrence: u8,
    pub source: BlockSource,
    pub exports: Vec<BlockOutput>,
}

pub(super) struct Field {
    pub key: BlockField,
    pub base: ReadField,
    pub column: Column,
}

impl Input<'_> {
    pub fn conflicts(&self, other: &Self) -> bool {
        self.qualifier.eq_ignore_ascii_case(&other.qualifier)
            || (self.table.id == other.table.id && (!self.aliased || !other.aliased))
    }

    fn lookup(&self, name: &str) -> Option<Field> {
        if let BlockSource::Derived(id) = self.source {
            let (ordinal, output) = self
                .exports
                .iter()
                .enumerate()
                .find(|(_, o)| o.column.name.eq_ignore_ascii_case(name))?;
            let BlockValue::Field(BlockField::Base(occurrence, column)) = output.value else {
                return None;
            };
            return Some(Field {
                key: BlockField::Derived(id, ordinal as u8),
                base: (occurrence, column),
                column: output.column.clone(),
            });
        }
        let column = self.table.column(name)?;
        Some(Field {
            key: BlockField::Base(self.occurrence, column.id),
            base: (self.occurrence, column.id),
            column: Column {
                name: column.name.clone(),
                kind: column.kind,
                nullable: column.nullable,
            },
        })
    }

    pub fn covers_pk(&self, fields: &[ReadField], fixed: Option<ReadField>) -> bool {
        self.table.primary_key.iter().all(|&key| {
            let field = (self.occurrence, key);
            Some(field) == fixed || fields.contains(&field)
        })
    }
}

pub(super) struct Scope<'a> {
    pub inputs: Vec<Input<'a>>,
    pub joins: Vec<BlockJoin>,
}

impl<'a> Scope<'a> {
    pub fn new(first: Input<'a>) -> Self {
        Self {
            inputs: vec![first],
            joins: Vec::new(),
        }
    }

    fn lookup(&self, expr: &Expr) -> Result<Option<Field>> {
        let (schema, qualifier, name) = match expr {
            Expr::Identifier(id) => (None, None, identifier(id)?),
            Expr::CompoundIdentifier(ids) => match ids.as_slice() {
                [q, id] => (None, Some(identifier(q)?), identifier(id)?),
                [s, q, id] => (Some(identifier(s)?), Some(identifier(q)?), identifier(id)?),
                _ => return Err(UNSUPPORTED),
            },
            _ => return Err(UNSUPPORTED),
        };
        let mut found = None;
        for (i, input) in self.inputs.iter().enumerate() {
            if schema
                .is_some_and(|s| input.aliased || !s.eq_ignore_ascii_case(&input.table.logical[0]))
                || qualifier.is_some_and(|q| !q.eq_ignore_ascii_case(&input.qualifier))
            {
                continue;
            }
            if let Some(mut field) = input.lookup(name) {
                if found.is_some() {
                    return Err("Ambiguous column");
                }
                if !matches!(
                    field.column.kind,
                    Kind::Int | Kind::Bit | Kind::NVarChar | Kind::NVarCharN(_)
                ) {
                    return Err(UNSUPPORTED);
                }
                if i > 0
                    && self
                        .joins
                        .get(i - 1)
                        .is_some_and(|j| j.kind == JoinKind::Left)
                {
                    field.column.nullable = true;
                }
                found = Some(field);
            }
        }
        Ok(found)
    }

    pub fn field(&self, expr: &Expr) -> Result<Field> {
        self.lookup(expr)?.ok_or(UNSUPPORTED)
    }

    pub fn base(&self, field: BlockField) -> Result<ReadField> {
        match field {
            BlockField::Base(i, id) => Ok((i, id)),
            BlockField::Derived(id, ordinal) => {
                let export = self
                    .inputs
                    .iter()
                    .find(|input| input.source == BlockSource::Derived(id))
                    .and_then(|input| input.exports.get(ordinal as usize))
                    .ok_or(UNSUPPORTED)?;
                let BlockValue::Field(BlockField::Base(occurrence, column)) = export.value else {
                    return Err(UNSUPPORTED);
                };
                Ok((occurrence, column))
            }
        }
    }

    pub fn order(
        &self,
        query: &Query,
        outputs: &[BlockOutput],
        binds: &mut Bindings<'_>,
    ) -> Result<Vec<BlockOrder>> {
        let mut order = Vec::new();
        let mut seen = Vec::new();
        for (expr, descending) in relational::order_terms(query.order_by.as_ref(), binds)? {
            let input = self.lookup(expr)?;
            let mut key = input.map(|f| (f.key, f.column.kind));
            if let Expr::Identifier(id) = expr {
                let label = identifier(id)?;
                let mut matches = outputs
                    .iter()
                    .filter(|o| o.column.name.eq_ignore_ascii_case(label));
                if let Some(output) = matches.next() {
                    let BlockValue::Field(field) = output.value else {
                        return Err(UNSUPPORTED);
                    };
                    if matches.next().is_some() || key.is_some_and(|(k, _)| k != field) {
                        return Err("Ambiguous ORDER BY");
                    }
                    key = Some((field, output.column.kind));
                }
            }
            let Some((field, Kind::Int)) = key else {
                return Err(UNSUPPORTED);
            };
            let physical = self.base(field)?;
            if seen.contains(&physical) {
                return Err(UNSUPPORTED);
            }
            seen.push(physical);
            order.push(BlockOrder { field, descending });
        }
        Ok(order)
    }

    pub fn check_order(&self, block: &SelectBlock, children: &[SelectBlock]) -> Result<()> {
        let keys = block
            .order
            .iter()
            .map(|o| self.base(o.field))
            .collect::<Result<Vec<_>>>()?;
        let first = &self.inputs[0];
        if !first.covers_pk(&keys, None) {
            return Err(UNSUPPORTED);
        }
        let prefix = if let Some(parent) = children.iter().find(|b| b.role == BlockRole::Parent) {
            if parent.order.len() > keys.len()
                || parent.order.iter().enumerate().any(|(i, inner)| {
                    inner.field != BlockField::Base(keys[i].0, keys[i].1)
                        || inner.descending != block.order[i].descending
                })
            {
                return Err(UNSUPPORTED);
            }
            parent.order.len()
        } else {
            first.table.primary_key.len()
        };
        let mut collection = false;
        for (join, right) in self.joins.iter().zip(&self.inputs[1..]) {
            let fk = self.base(join.from)?;
            if fk.0 == right.occurrence {
                // FK -> PK in the reverse direction can multiply each row.
                // Only the joining FK is fixed within a parent group.
                let (parent, child) = keys.split_at_checked(prefix).ok_or(UNSUPPORTED)?;
                if collection || !first.covers_pk(parent, None) || !right.covers_pk(child, Some(fk))
                {
                    return Err(UNSUPPORTED);
                }
                collection = true;
            }
        }
        Ok(())
    }
}
