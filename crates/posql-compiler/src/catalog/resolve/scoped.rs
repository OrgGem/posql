//! Format 5. Assign physical occurrences and bind slots in source order.
//! Only the current source and (for explicit FK equality) its direct parent
//! are visible during resolution. No AST or source aliases reach emission.
mod condition;
mod emit;

use super::{Bindings, Comparison, Relation, identifier, relational, typed};
use crate::catalog::{Budget, Slot, profile::Profile};
use crate::{Result, UNSUPPORTED};
use posql_catalog::CatalogSnapshot;
use posql_core::{
    BindValue, Column, Kind, QueryPlan, ScopeEdge, ScopeField, ScopeOutput, ScopeSource, ScopeUse,
    ScopeValue, ScopedPlan, SelectScope, SubqueryOp,
};
use sqlparser::{
    ast::{Expr, FunctionArg, FunctionArgExpr, Query, SelectItem, TableWithJoins},
    keywords::Keyword,
    tokenizer::{Token, TokenWithSpan},
};

pub(in crate::catalog) fn nested(tokens: &[TokenWithSpan]) -> bool {
    let mut open = false;
    for t in tokens {
        match &t.token {
            Token::Whitespace(_) => continue,
            Token::Word(w) if open && w.keyword == Keyword::SELECT => return true,
            token => open = matches!(token, Token::LParen),
        }
    }
    false
}

pub(in crate::catalog) fn compile(
    catalog: &CatalogSnapshot,
    query: &Query,
    params: &[(String, BindValue)],
    timer: Profile,
) -> Result<QueryPlan> {
    let mut resolver = Resolver {
        catalog,
        binds: Bindings::new(params, true),
        plan: BoundQuery {
            graph: ScopedPlan {
                tables: vec![],
                scopes: vec![],
            },
            filters: vec![],
            order: vec![],
        },
    };
    resolver.select(query, None)?;
    let plan = resolver.plan;
    if !plan.graph.valid_shape() {
        return Err(UNSUPPORTED);
    }
    let params = resolver.binds.finish()?;
    timer.emit(|| plan.emit(catalog, params))
}

struct BoundQuery {
    graph: ScopedPlan,
    filters: Vec<Option<Condition>>,
    order: Vec<Sort>,
}

struct Sort {
    field: ScopeField,
    descending: bool,
    nullable: bool,
}

struct Resolver<'a, 'p> {
    catalog: &'a CatalogSnapshot,
    binds: Bindings<'p>,
    plan: BoundQuery,
}

#[derive(Clone, Copy)]
struct Local<'q> {
    id: u8,
    alias: &'q str,
}

#[derive(Clone, Copy)]
struct Parent<'q> {
    source: Local<'q>,
    op: SubqueryOp,
    // Only membership predicates have the outer key outside the child.
    key: Option<ScopeField>,
}

struct Block<'q> {
    local: Local<'q>,
    parent: Option<Parent<'q>>,
    edge: Option<ScopeEdge>,
}

#[derive(Clone, Copy)]
struct Field {
    scope: u8,
    key: ScopeField,
}

enum Term {
    Field(Field),
    Bind(Slot),
    Scalar(u8),
}

enum Condition {
    And(Box<Self>, Box<Self>),
    Compare(Term, Comparison, Term),
    Null(Field, bool),
    Exists(u8, bool),
    In(Field, u8, bool),
}

impl Resolver<'_, '_> {
    fn scope(&self, id: u8) -> &SelectScope {
        &self.plan.graph.scopes[id as usize]
    }

    fn scope_mut(&mut self, id: u8) -> &mut SelectScope {
        &mut self.plan.graph.scopes[id as usize]
    }

    fn select<'q>(&mut self, query: &'q Query, parent: Option<Parent<'q>>) -> Result<u8> {
        let id = self.plan.graph.scopes.len();
        if id >= ScopedPlan::MAX_SCOPES || (parent.is_some() && query.order_by.is_some()) {
            return Err(UNSUPPORTED);
        }
        let id = id as u8;
        let select = crate::simple_select(query)?;
        let [TableWithJoins { relation, joins }] = select.from.as_slice() else {
            return Err(UNSUPPORTED);
        };
        if !joins.is_empty()
            || select.top.is_some()
            || (parent.is_some() && select.projection.len() != 1)
        {
            return Err(UNSUPPORTED);
        }
        let source = Relation::parse(self.catalog, relation)?;
        let local = Local {
            id,
            alias: source.alias.ok_or(UNSUPPORTED)?,
        };
        let mut block = Block {
            local,
            parent,
            edge: None,
        };
        self.plan.graph.tables.push(source.table.id);
        self.plan.graph.scopes.push(SelectScope {
            usage: ScopeUse::Root, // finalized after checking the child edge
            source: ScopeSource::Table(id),
            outputs: vec![],
            inputs: vec![],
            slots: vec![],
            group: None,
        });
        self.plan.filters.push(None);
        for item in &select.projection {
            let output = self.project(&mut block, item)?;
            let outputs = &mut self.scope_mut(id).outputs;
            if outputs
                .iter()
                .any(|o| o.column.name.eq_ignore_ascii_case(&output.column.name))
            {
                return Err(UNSUPPORTED);
            }
            outputs.push(output);
        }
        if let Some(expr) = &select.selection {
            self.plan.filters[id as usize] = Some(self.condition(&mut block, expr, 1)?);
        }
        if let Some(parent) = parent {
            self.scope_mut(id).usage = ScopeUse::Child {
                parent: parent.source.id,
                op: parent.op,
                edge: block.edge.ok_or(UNSUPPORTED)?,
            };
        }
        for (expr, descending) in relational::order_terms(query.order_by.as_ref(), &mut self.binds)?
        {
            let (field, nullable) = self.order_key(local, expr)?;
            if self.plan.order.iter().any(|s| s.field == field) {
                return Err(UNSUPPORTED);
            }
            self.plan.order.push(Sort {
                field,
                descending,
                nullable,
            });
        }
        Ok(id)
    }

    fn project<'q>(&mut self, block: &mut Block<'q>, item: &'q SelectItem) -> Result<ScopeOutput> {
        let (expr, alias) = relational::projection(item)?;
        self.binds.budget.charge(1)?;
        let local = block.local;
        let mut column = Column {
            name: String::new(),
            kind: Kind::Int,
            nullable: true,
        };
        let value = match block.parent.map(|p| p.op) {
            Some(SubqueryOp::Exists | SubqueryOp::NotExists) => {
                if alias.is_some() || crate::integer(expr)? != 1 {
                    return Err(UNSUPPORTED);
                }
                column.nullable = false;
                ScopeValue::One(self.slot(local.id, expr)?.0)
            }
            Some(SubqueryOp::ScalarSelect | SubqueryOp::ScalarWhere)
                if matches!(expr, Expr::Function(_)) =>
            {
                self.aggregate(local, expr)?
            }
            None if let Expr::Subquery(query) = expr => {
                alias.ok_or(UNSUPPORTED)?;
                let parent = Parent {
                    source: local,
                    op: SubqueryOp::ScalarSelect,
                    key: None,
                };
                ScopeValue::Scalar(self.select(query, Some(parent))?)
            }
            _ => {
                let (field, source) = self.field(local, expr)?;
                column = source;
                if let Some(Parent {
                    source,
                    key: Some(key),
                    ..
                }) = block.parent
                {
                    block.edge = Some(self.foreign_key(
                        field,
                        Field {
                            scope: source.id,
                            key,
                        },
                    )?);
                }
                ScopeValue::Field(field.key)
            }
        };
        if let Some(label) = alias {
            column.name = label.into();
        }
        Ok(ScopeOutput { value, column })
    }

    fn aggregate(&mut self, local: Local<'_>, expr: &Expr) -> Result<ScopeValue> {
        if let Ok([FunctionArg::Unnamed(FunctionArgExpr::Wildcard)]) =
            crate::function(expr, "COUNT")
        {
            return Ok(ScopeValue::CountStar);
        }
        let [FunctionArg::Unnamed(FunctionArgExpr::Expr(arg))] = crate::function(expr, "MAX")?
        else {
            return Err(UNSUPPORTED);
        };
        self.binds.budget.charge(2)?;
        Ok(ScopeValue::Max(self.field(local, arg)?.0.key))
    }

    fn lookup(&self, id: u8, name: &str) -> Option<(ScopeField, Column)> {
        let ScopeSource::Table(i) = self.scope(id).source else {
            return None;
        };
        let table = self.catalog.by_id(self.plan.graph.tables[i as usize])?;
        let field = table.column(name)?;
        Some((
            ScopeField::Base(field.id),
            Column {
                name: field.name.clone(),
                kind: field.kind,
                nullable: field.nullable,
            },
        ))
    }

    fn field(&mut self, local: Local<'_>, expr: &Expr) -> Result<(Field, Column)> {
        let name = match expr {
            Expr::Identifier(name) => identifier(name)?,
            Expr::CompoundIdentifier(parts) => {
                let [owner, name] = parts.as_slice() else {
                    return Err(UNSUPPORTED);
                };
                if !identifier(owner)?.eq_ignore_ascii_case(local.alias) {
                    return Err(UNSUPPORTED);
                }
                identifier(name)?
            }
            _ => return Err(UNSUPPORTED),
        };
        let (key, column) = self.lookup(local.id, name).ok_or(UNSUPPORTED)?;
        if column.kind != Kind::Int {
            return Err(UNSUPPORTED);
        }
        let inputs = &mut self.scope_mut(local.id).inputs;
        if !inputs.contains(&key) {
            inputs.push(key);
        }
        Ok((
            Field {
                scope: local.id,
                key,
            },
            column,
        ))
    }

    fn order_key(&mut self, local: Local<'_>, expr: &Expr) -> Result<(ScopeField, bool)> {
        if let Expr::Identifier(id) = expr {
            let label = identifier(id)?;
            if let Some(o) = self
                .scope(local.id)
                .outputs
                .iter()
                .find(|o| o.column.name.eq_ignore_ascii_case(label))
            {
                let ScopeValue::Field(key) = o.value else {
                    return Err(UNSUPPORTED);
                };
                if self
                    .lookup(local.id, label)
                    .is_some_and(|(other, _)| other != key)
                {
                    return Err(UNSUPPORTED);
                }
                return Ok((key, o.column.nullable));
            }
        }
        let (field, column) = self.field(local, expr)?;
        Ok((field.key, column.nullable))
    }

    fn slot(&mut self, id: u8, expr: &Expr) -> Result<Slot> {
        let slot = match expr {
            Expr::Identifier(_) => self.binds.value(expr)?,
            _ => self
                .binds
                .push(BindValue::Int(Some(typed::literal_int(expr)?)))?,
        };
        let slots = &mut self.scope_mut(id).slots;
        if !slots.contains(&slot.0) {
            slots.push(slot.0);
        }
        Ok(slot)
    }
}
