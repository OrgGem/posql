//! Closed SQL vocabulary. Source aliases and result ordinals are generated,
//! and physical names come exclusively from the verified catalog.
use super::*;
use posql_core::{CATALOG_MAPPING_VERSION, CatalogPlan, OutputOrigin, Source};
use std::fmt::Write;

struct Emitter<'a> {
    sql: String,
    catalog: &'a CatalogSnapshot,
    plan: &'a BoundQuery,
    budget: Budget,
}

impl BoundQuery {
    pub(super) fn emit(
        self,
        catalog: &CatalogSnapshot,
        params: Vec<BindValue>,
    ) -> Result<(QueryPlan, Budget)> {
        let root = self.graph.root().ok_or(UNSUPPORTED)?;
        let mut emitter = Emitter {
            sql: String::new(),
            catalog,
            plan: &self,
            budget: Budget::default(),
        };
        let mut root_id = 0;
        for (i, scope) in self.graph.scopes.iter().enumerate() {
            if scope.usage != ScopeUse::Cte {
                break;
            }
            emitter.sql.push_str(if i == 0 { "WITH " } else { ", " });
            write!(emitter.sql, "w{i} AS (").unwrap();
            emitter.select(i as u8)?;
            emitter.sql.push(')');
            root_id += 1;
        }
        if root_id > 0 {
            emitter.sql.push(' ');
        }
        emitter.select(root_id)?;
        paging::emit(&mut emitter.sql, &mut emitter.budget, self.page.as_ref())?;
        let Emitter { sql, budget, .. } = emitter;
        let mut dependencies = vec![];
        for scope in &self.graph.scopes {
            for &field in &scope.inputs {
                if let (ScopeSource::Table(i), ScopeField::Base(id)) = (scope.source, field) {
                    dependencies.push((i, id));
                }
            }
        }
        let columns = root.outputs.iter().map(|o| o.column.clone()).collect();
        let outputs = (0..root.outputs.len())
            .map(|i| OutputOrigin::Scoped { ordinal: i as u8 })
            .collect();
        Ok((
            QueryPlan {
                source: Source::Catalog {
                    table_id: self.graph.tables[0],
                    digest: catalog.digest(),
                },
                mapping_version: CATALOG_MAPPING_VERSION,
                sql,
                columns,
                params: vec![],
                catalog: Some(Box::new(CatalogPlan {
                    blocks: None,
                    read: None,
                    page: self.page,
                    scoped: Some(self.graph),
                    join: None,
                    relation: None,
                    dependencies,
                    epoch: catalog.epoch(),
                    outputs,
                    params,
                })),
            },
            budget,
        ))
    }
}

impl Emitter<'_> {
    fn select(&mut self, id: u8) -> Result<()> {
        let scope = &self.plan.graph.scopes[id as usize];
        self.sql.push_str("SELECT ");
        for (i, output) in scope.outputs.iter().enumerate() {
            if i != 0 {
                self.sql.push_str(", ");
            }
            self.budget.charge(1)?;
            match output.value {
                ScopeValue::Field(key) => self.field(Field { scope: id, key })?,
                ScopeValue::One(slot) => write!(self.sql, "${slot}::int4").unwrap(),
                ScopeValue::CountStar => self.sql.push_str("count(*)::int4"),
                ScopeValue::Max(key) => {
                    self.budget.charge(2)?;
                    self.sql.push_str("max(");
                    self.field(Field { scope: id, key })?;
                    self.sql.push(')');
                }
                ScopeValue::Scalar(child) => self.scalar(child)?,
            }
            write!(self.sql, r#" AS "v{i}""#).unwrap();
        }
        match scope.source {
            ScopeSource::Table(i) => {
                let table = self
                    .catalog
                    .by_id(self.plan.graph.tables[i as usize])
                    .ok_or(UNSUPPORTED)?;
                write!(self.sql, " FROM ONLY {} AS t{id}", table.quoted()).unwrap();
            }
            ScopeSource::Cte(i) => write!(self.sql, " FROM w{i} AS t{id}").unwrap(),
        }
        if let Some(condition) = &self.plan.filters[id as usize] {
            self.sql.push_str(" WHERE ");
            self.condition(condition, 1)?;
        }
        if let Some(key) = scope.group {
            self.budget.charge(1)?;
            self.sql.push_str(" GROUP BY ");
            self.field(Field { scope: id, key })?;
        }
        if scope.usage == ScopeUse::Root {
            for (i, sort) in self.plan.order.iter().enumerate() {
                self.budget.charge(1)?;
                self.sql.push_str(if i == 0 { " ORDER BY " } else { ", " });
                self.field(Field {
                    scope: id,
                    key: sort.field,
                })?;
                self.sql
                    .push_str(if sort.descending { " DESC" } else { " ASC" });
                if sort.nullable {
                    self.sql.push_str(if sort.descending {
                        " NULLS LAST"
                    } else {
                        " NULLS FIRST"
                    });
                }
            }
        }
        Ok(())
    }

    fn field(&mut self, field: Field) -> Result<()> {
        let id = field.scope;
        let column = match field.key {
            ScopeField::Base(column) => column,
            ScopeField::Cte(ordinal) => {
                write!(self.sql, r#"t{id}."v{ordinal}""#).unwrap();
                return Ok(());
            }
        };
        let table = self
            .catalog
            .by_id(self.plan.graph.tables[id as usize])
            .ok_or(UNSUPPORTED)?;
        let col = table
            .columns
            .iter()
            .find(|c| c.id == column)
            .ok_or(UNSUPPORTED)?;
        write!(self.sql, "t{id}.{}", col.quoted()).unwrap();
        Ok(())
    }

    // Keep the native scalar expression so zero rows become NULL and
    // multiple rows raise cardinality violation instead of truncating.
    fn scalar(&mut self, child: u8) -> Result<()> {
        self.sql.push('(');
        self.select(child)?;
        self.sql.push(')');
        Ok(())
    }

    fn term(&mut self, value: &Term, depth: usize) -> Result<()> {
        self.budget.charge(depth)?;
        match value {
            Term::Field(field) => self.field(*field)?,
            Term::Scalar(child) => self.scalar(*child)?,
            Term::Bind(slot) => write!(self.sql, "${}::int4", slot.0).unwrap(),
        }
        Ok(())
    }

    fn condition(&mut self, condition: &Condition, depth: usize) -> Result<()> {
        self.budget.charge(depth)?;
        let depth = depth + 1;
        match condition {
            Condition::And(a, b) => {
                self.condition(a, depth)?;
                self.sql.push_str(" AND ");
                self.condition(b, depth)?;
            }
            Condition::Compare(a, op, b) => {
                self.term(a, depth)?;
                self.sql.push_str(op.sql());
                self.term(b, depth)?;
            }
            Condition::Null(field, negated) => {
                self.budget.charge(depth)?;
                self.field(*field)?;
                self.sql
                    .push_str(if *negated { " IS NOT NULL" } else { " IS NULL" });
            }
            Condition::Exists(child, negated) => {
                self.sql
                    .push_str(if *negated { "NOT EXISTS (" } else { "EXISTS (" });
                self.select(*child)?;
                self.sql.push(')');
            }
            Condition::In(field, child, negated) => {
                self.budget.charge(depth)?;
                self.field(*field)?;
                self.sql
                    .push_str(if *negated { " NOT IN (" } else { " IN (" });
                self.select(*child)?;
                self.sql.push(')');
            }
        }
        Ok(())
    }
}
