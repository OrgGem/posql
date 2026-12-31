//! Emit only from the resolved plan and approved physical names. Positions,
//! never client labels, identify the projected columns on the PG side.
use super::*;
use crate::catalog::{FieldRef, Inputs};
use posql_core::{
    CATALOG_MAPPING_VERSION, CatalogPlan, MAX_ROWS, OutputOrigin, PageBounds, Source,
};
use std::fmt::Write;

pub(super) fn query(
    catalog: &CatalogSnapshot,
    tables: &[&Table],
    plan: BlockPlan,
    params: Vec<BindValue>,
) -> Result<(QueryPlan, Budget)> {
    let mut emitter = Emitter {
        sql: String::new(),
        tables,
        blocks: &plan.blocks,
        inputs: Inputs::default(),
        budget: Budget::default(),
    };
    let root = &plan.blocks[0];
    emitter.select(root)?;
    write!(emitter.sql, " LIMIT {}", MAX_ROWS + 1).unwrap();
    let Emitter {
        sql,
        budget,
        inputs,
        ..
    } = emitter;
    let mut dependencies = inputs.columns;
    if dependencies.len() > 256 {
        return Err(UNSUPPORTED);
    }
    dependencies.sort_unstable();
    let columns = root.outputs.iter().map(|o| o.column.clone()).collect();
    let outputs = (0..root.outputs.len())
        .map(|i| OutputOrigin::Block { ordinal: i as u8 })
        .collect();
    Ok((
        QueryPlan {
            mapping_version: CATALOG_MAPPING_VERSION,
            source: Source::Catalog {
                table_id: plan.tables[0],
                digest: catalog.digest(),
            },
            params: Vec::new(),
            columns,
            sql,
            catalog: Some(Box::new(CatalogPlan {
                epoch: catalog.epoch(),
                blocks: Some(plan),
                scoped: None,
                relation: None,
                read: None,
                page: None,
                join: None,
                params,
                dependencies,
                outputs,
            })),
        },
        budget,
    ))
}

struct Emitter<'a> {
    sql: String,
    tables: &'a [&'a Table],
    blocks: &'a [SelectBlock],
    inputs: Inputs,
    budget: Budget,
}

impl Emitter<'_> {
    fn select(&mut self, block: &SelectBlock) -> Result<()> {
        self.sql.push_str("SELECT ");
        for (i, output) in block.outputs.iter().enumerate() {
            if i != 0 {
                self.sql.push_str(", ");
            }
            self.budget.charge(1)?;
            match output.value {
                BlockValue::Field(key) => {
                    self.field(key)?;
                }
                BlockValue::Scalar(child) => {
                    self.sql.push('(');
                    self.select(&self.blocks[child as usize])?;
                    self.sql.push(')');
                }
                BlockValue::CountStar => self.sql.push_str("count(*)::integer"),
            }
            write!(self.sql, r#" AS "v{i}""#).unwrap();
        }
        self.sql.push_str(" FROM ");
        self.source(block.sources[0])?;
        for (i, join) in block.joins.iter().enumerate() {
            self.budget.clauses(0, None, true)?;
            self.sql.push_str(match join.kind {
                JoinKind::Inner => " INNER JOIN ",
                JoinKind::Left => " LEFT JOIN ",
                _ => return Err(UNSUPPORTED),
            });
            self.source(block.sources[i + 1])?;
            self.sql.push_str(" ON ");
            self.field(join.from)?;
            self.sql.push_str(" = ");
            self.field(join.to)?;
        }
        let correlated = if let BlockRole::First(edge) | BlockRole::Count(edge) = block.role {
            self.budget.clauses(0, None, true)?;
            self.sql.push_str(" WHERE ");
            self.field(BlockField::Base(edge.from.0, edge.from.1))?;
            self.sql.push_str(" = ");
            self.field(BlockField::Base(edge.to.0, edge.to.1))?;
            true
        } else {
            false
        };
        for (i, &predicate) in block.predicates.iter().enumerate() {
            if !correlated && i == 0 {
                self.sql.push_str(" WHERE ");
            } else {
                self.budget.charge(1)?;
                self.sql.push_str(" AND ");
            }
            self.predicate(predicate)?;
        }
        for (i, term) in block.order.iter().enumerate() {
            self.budget.charge(1)?;
            self.sql.push_str(if i == 0 { " ORDER BY " } else { ", " });
            let (source, nullable) = self.field(term.field)?;
            self.sql
                .push_str(if term.descending { " DESC" } else { " ASC" });
            let extended = block
                .joins
                .iter()
                .zip(&block.sources[1..])
                .any(|(j, s)| j.kind == JoinKind::Left && source == *s);
            if nullable || extended {
                self.sql.push_str(if term.descending {
                    " NULLS LAST"
                } else {
                    " NULLS FIRST"
                });
            }
        }
        match block.bounds {
            Some(PageBounds::Top { take }) => {
                self.budget.charge(1)?;
                write!(self.sql, " LIMIT ${take}").unwrap();
            }
            Some(PageBounds::OffsetFetch { skip, take }) => {
                self.budget.charge(1)?;
                self.budget.charge(1)?;
                write!(self.sql, " LIMIT ${take} OFFSET ${skip}").unwrap();
            }
            None => {}
        }
        Ok(())
    }

    fn source(&mut self, source: BlockSource) -> Result<()> {
        if let BlockSource::Derived(id) = source {
            self.sql.push('(');
            self.select(&self.blocks[id as usize])?;
            write!(self.sql, ") AS d{id}").unwrap();
            return Ok(());
        }
        let BlockSource::Base(i) = source else {
            return Err(UNSUPPORTED);
        };
        write!(
            self.sql,
            "ONLY {} AS t{i}",
            self.tables[i as usize].quoted()
        )
        .unwrap();
        Ok(())
    }

    fn field(&mut self, field: BlockField) -> Result<(BlockSource, bool)> {
        if let BlockField::Derived(id, ordinal) = field {
            let output = &self.blocks[id as usize].outputs[ordinal as usize];
            write!(self.sql, r#"d{id}."v{ordinal}""#).unwrap();
            return Ok((BlockSource::Derived(id), output.column.nullable));
        }
        let BlockField::Base(occurrence, id) = field else {
            return Err(UNSUPPORTED);
        };
        let column = self.tables[occurrence as usize]
            .columns
            .iter()
            .find(|c| c.id == id)
            .ok_or(UNSUPPORTED)?;
        FieldRef { occurrence, column }.emit(&mut self.sql, &mut self.inputs);
        Ok((BlockSource::Base(occurrence), column.nullable))
    }

    fn predicate(&mut self, predicate: BlockPredicate) -> Result<()> {
        self.budget.charge(1)?;
        match predicate {
            BlockPredicate::IsNull { field, negated } => {
                self.budget.charge(2)?;
                self.field(field)?;
                self.sql
                    .push_str(if negated { " IS NOT NULL" } else { " IS NULL" });
            }
            BlockPredicate::Compare(op, a, b) => {
                self.atom(a)?;
                self.sql.push_str(match op {
                    ReadCmp::Eq => " = ",
                    ReadCmp::Ne => " <> ",
                    ReadCmp::Lt => " < ",
                    ReadCmp::Le => " <= ",
                    ReadCmp::Gt => " > ",
                    ReadCmp::Ge => " >= ",
                });
                self.atom(b)?;
            }
        }
        Ok(())
    }

    fn atom(&mut self, atom: BlockAtom) -> Result<()> {
        self.budget.charge(2)?;
        match atom {
            BlockAtom::Field(key) => {
                self.field(key)?;
            }
            BlockAtom::Slot(slot) | BlockAtom::Literal(slot) => {
                write!(self.sql, "${slot}::integer").unwrap()
            }
        }
        Ok(())
    }
}
