//! Scoped planning. Assign physical occurrences and bind slots in source order.
//! Only the current source and (for explicit FK equality) its direct parent
//! are visible during resolution. No AST or source aliases reach emission.
mod condition;
mod cte;
mod emit;
mod page;

use super::{Bindings, Comparison, Relation, identifier, paging, relational, typed};
use crate::catalog::{Budget, Slot, profile::Profile};
use crate::{Result, UNSUPPORTED};
use posql_catalog::CatalogSnapshot;
use posql_core::{
    BindValue, Column, Kind, PageSpec, QueryPlan, ScopeEdge, ScopeField, ScopeOutput, ScopeSource,
    ScopeUse, ScopeValue, ScopedPlan, SelectScope, SubqueryOp,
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
            page: None,
        },
    };
    let previous = query
        .with
        .as_ref()
        .map(|w| resolver.definitions(w))
        .transpose()?;
    resolver.select(query, Entry::Root(previous))?;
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
    page: Option<PageSpec>,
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

// CTEs see only the immediately preceding definition. A child can
// instead see one explicitly qualified parent. These modes never mix.
enum Entry<'q> {
    Root(Option<&'q str>),
    Cte(Option<&'q str>),
    Child(Parent<'q>),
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

    fn select<'q>(&mut self, query: &'q Query, entry: Entry<'q>) -> Result<u8> {
        let id = self.plan.graph.scopes.len();
        let page_root = self.catalog.format() >= 6 && matches!(entry, Entry::Root(None));
        if id >= ScopedPlan::MAX_SCOPES
            || (!matches!(entry, Entry::Root(_)) && query.order_by.is_some())
            || (!page_root && (query.limit_clause.is_some() || query.fetch.is_some()))
        {
            return Err(UNSUPPORTED);
        }
        let (parent, previous, usage) = match entry {
            Entry::Cte(previous) => (None, previous, ScopeUse::Cte),
            Entry::Root(previous) => (None, previous, ScopeUse::Root),
            Entry::Child(parent) => {
                if self
                    .plan
                    .graph
                    .scopes
                    .first()
                    .is_some_and(|s| s.usage == ScopeUse::Cte)
                {
                    return Err(UNSUPPORTED);
                }
                // Child usage is finalized below, after resolving the edge.
                (Some(parent), None, ScopeUse::Root)
            }
        };
        let body = if matches!(entry, Entry::Root(Some(_))) {
            crate::query_body_with(query)?
        } else {
            crate::query_body(query)?
        };
        let sqlparser::ast::SetExpr::Select(select) = body else {
            return Err(UNSUPPORTED);
        };
        let groups = crate::validate_select(select)?;
        let [TableWithJoins { relation, joins }] = select.from.as_slice() else {
            return Err(UNSUPPORTED);
        };
        if !joins.is_empty()
            || (!page_root && select.top.is_some())
            || select.distinct.is_some()
            || select.having.is_some()
            || (parent.is_some() && select.projection.len() != 1)
            || (!groups.is_empty() && (usage != ScopeUse::Cte || groups.len() != 1))
        {
            return Err(UNSUPPORTED);
        }
        let top = paging::begin(self.catalog, query, select, &mut self.binds)?;
        let id = id as u8;
        let (alias, source) = if let Some(name) = previous {
            (cte::reference(relation, name)?, ScopeSource::Cte(id - 1))
        } else {
            let base = Relation::parse(self.catalog, relation)?;
            self.plan.graph.tables.push(base.table.id);
            (base.alias.ok_or(UNSUPPORTED)?, ScopeSource::Table(id))
        };
        let local = Local { id, alias };
        let mut block = Block {
            local,
            parent,
            edge: None,
        };
        self.plan.graph.scopes.push(SelectScope {
            usage,
            source,
            outputs: vec![],
            inputs: vec![],
            slots: top.into_iter().map(|slot| slot.0).collect(),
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
        if usage == ScopeUse::Cte {
            self.group(local, groups)?;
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
        if page_root && let Some(bounds) = paging::bounds(query, top, &mut self.binds)? {
            self.page(bounds)?;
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
            None if self.scope(local.id).usage == ScopeUse::Cte
                && matches!(expr, Expr::Function(_)) =>
            {
                alias.ok_or(UNSUPPORTED)?;
                self.aggregate(local, expr)?
            }
            None if let Expr::Subquery(query) = expr => {
                alias.ok_or(UNSUPPORTED)?;
                let parent = Parent {
                    source: local,
                    op: SubqueryOp::ScalarSelect,
                    key: None,
                };
                ScopeValue::Scalar(self.select(query, Entry::Child(parent))?)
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
        let i = match self.scope(id).source {
            ScopeSource::Table(i) => i,
            ScopeSource::Cte(i) => {
                let (ordinal, output) = self
                    .scope(i)
                    .outputs
                    .iter()
                    .enumerate()
                    .find(|(_, o)| o.column.name.eq_ignore_ascii_case(name))?;
                return Some((ScopeField::Cte(ordinal as u8), output.column.clone()));
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_and_named_references_share_32_distinct_slots() {
        // Isolate the slot limit from the node cap hit by 33 comparisons.
        let named = [("@n".into(), BindValue::Int(None))];
        let mut binds = Bindings::new(&named, true);
        assert_eq!(binds.named("@n").unwrap().0, 1);
        for i in 2..=32 {
            assert_eq!(binds.push(BindValue::Int(Some(1))).unwrap().0, i);
        }
        assert_eq!(binds.named("@N").unwrap().0, 1);
        assert!(binds.push(BindValue::Int(Some(1))).is_err());
        assert_eq!(binds.finish().unwrap().len(), 32);
    }
}
