//! catalog-v1. Resolve all names, types and bind slots before emitting PG SQL.
//! This path shares the SELECT envelope and parser budgets with the legacy
//! profiles. It never falls back to their hard-coded table mappings.
mod expr;
mod profile;
mod resolve;
#[cfg(test)]
mod tests;

use super::{Result, UNSUPPORTED, parse, request_tokens};
use expr::{Budget, Inputs};
use posql_catalog::{CatalogSnapshot, MappedColumn, Table};
use posql_core::{
    BindValue, CATALOG_MAPPING_VERSION, CatalogJoin, CatalogPlan, Column, Kind, MAX_ROWS,
    OutputOrigin, QueryPlan, Source,
};
use sqlparser::{
    ast::{SetExpr, Statement, TableFactor},
    keywords::Keyword,
    tokenizer::{Span, Token, TokenWithSpan},
};
use std::fmt::Write;

/// Compile exactly one mapped read against the session's verified snapshot.
pub fn compile_catalog(
    catalog: &CatalogSnapshot,
    sql: &str,
    params: &[(String, Option<i32>)],
) -> Result<QueryPlan> {
    let start = profile::start(catalog.format());
    let tokens = request_tokens(sql, params)?;
    let inputs: Vec<_> = params
        .iter()
        .map(|(name, value)| (name.clone(), BindValue::Int(*value)))
        .collect();
    compile(catalog, tokens, &inputs, start)
}

/// Format 2 through 10 binds are typed even for NULL. Format 1 remains integer-only.
pub fn compile_catalog_typed(
    catalog: &CatalogSnapshot,
    sql: &str,
    params: &[(String, BindValue)],
) -> Result<QueryPlan> {
    if catalog.format() < 2 {
        return Err(UNSUPPORTED);
    }
    let start = profile::start(catalog.format());
    compile(catalog, request_tokens(sql, params)?, params, start)
}

fn compile(
    catalog: &CatalogSnapshot,
    mut tokens: Vec<TokenWithSpan>,
    params: &[(String, BindValue)],
    start: Option<std::time::Instant>,
) -> Result<QueryPlan> {
    if params
        .iter()
        .any(|(_, v)| !v.valid() || (catalog.format() < 3 && matches!(v, BindValue::Typed(_))))
    {
        return Err("Invalid catalog parameter");
    }
    if matches!(catalog.format(), 3..=10) {
        normalize_less_than_param(&mut tokens)?;
    }
    let parent_fetch = if catalog.format() >= 8 {
        normalize_block_fetch(&mut tokens)?
    } else {
        normalize_fetch(&mut tokens)?;
        None
    };
    // Dispatch before the flat planner. A parenthesized SELECT is a
    // subquery (or an unsupported derived source), never a flat UNION arm.
    let nested = matches!(catalog.format(), 5..=10) && resolve::scoped::nested(&tokens);
    let statements = parse(tokens)?;
    let [Statement::Query(query)] = statements.as_slice() else {
        return Err(UNSUPPORTED);
    };
    if let Some(span) = parent_fetch {
        // The relaxed terminator belongs only to the first derived input.
        // A FETCH in a scalar, right source or other nested query is invalid.
        let SetExpr::Select(root) = query.body.as_ref() else {
            return Err(UNSUPPORTED);
        };
        let Some(TableFactor::Derived { subquery, .. }) = root.from.first().map(|t| &t.relation)
        else {
            return Err(UNSUPPORTED);
        };
        if subquery.fetch.is_none()
            || !matches!(subquery.body.as_ref(), SetExpr::Select(s) if s.select_token.0.span == span)
        {
            return Err(UNSUPPORTED);
        }
    }
    let timer = profile::Profile::parsed(start);
    use resolve::relational::read::{collection, computed};
    if catalog.format() == 10 && collection::applies(query) {
        return computed::compile(catalog, query, params, timer, computed::Route::Collection);
    }
    if catalog.format() >= 8 && resolve::blocks::applies(query) {
        return resolve::blocks::compile(catalog, query, params, timer);
    }
    // A single derived DISTINCT source has its own closed grammar. It is
    // selected from the AST before the general scoped path, with no fallback.
    if catalog.format() >= 6 && resolve::relational::derived::applies(query) {
        return resolve::relational::derived::compile(catalog, query, params, timer);
    }
    // Format seven extends only a closed subset of SELECT. The AST picks a
    // single planner, never a sequence of attempts after a rejection.
    if matches!(catalog.format(), 9..=10) && computed::applies(catalog, query, params) {
        return computed::compile(catalog, query, params, timer, computed::Route::Expression);
    }
    if catalog.format() >= 7 && resolve::relational::read::applies(catalog, query) {
        return resolve::relational::read::compile(catalog, query, params, timer);
    }
    if nested || (matches!(catalog.format(), 5..=10) && query.with.is_some()) {
        return resolve::scoped::compile(catalog, query, params, timer);
    }
    if matches!(catalog.format(), 4..=10) && resolve::relational::applies(query) {
        return resolve::relational::compile(catalog, query, params, timer);
    }
    let plan = resolve::resolve(catalog, query, params)?;
    timer.emit(|| plan.emit())
}

// sqlparser 0.64 tokenizes Updated<@before as the PostgreSQL operator
// "<@" followed by the word "before" even in MsSqlDialect. Restore the
// two T-SQL tokens only when adjacent. The regular name, type and slot
// checks still apply. No quoted name, comment or string is re-tokenized.
fn normalize_less_than_param(tokens: &mut [TokenWithSpan]) -> Result<()> {
    let mut tokens = tokens.iter_mut();
    while let Some(token) = tokens.next() {
        if token.token == Token::ArrowAt {
            let arg = tokens.next().ok_or(UNSUPPORTED)?;
            let Token::Word(word) = &arg.token else {
                return Err(UNSUPPORTED);
            };
            if word.quote_style.is_some() || word.value.starts_with('@') {
                return Err(UNSUPPORTED);
            }
            arg.token = Token::make_word(&format!("@{}", word.value), None);
            token.token = Token::Lt;
        }
    }
    Ok(())
}

// Format 8 allows the exact same clause immediately before the closing
// parenthesis of a first-level SELECT. Keep its span for a post-parse check.
fn normalize_block_fetch(tokens: &mut [TokenWithSpan]) -> Result<Option<Span>> {
    let mut depth = 0usize;
    let mut select = None;
    let mut fetch = None;
    let mut close = None;
    for (i, t) in tokens.iter().enumerate() {
        match &t.token {
            Token::LParen => {
                if depth == 0 {
                    select = None;
                }
                depth += 1;
            }
            Token::RParen => {
                depth = depth.checked_sub(1).ok_or(UNSUPPORTED)?;
                if depth == 0 && fetch.is_some() && close.is_none() {
                    close = Some(i);
                }
            }
            Token::Word(w) if w.keyword == Keyword::SELECT && depth == 1 => select = Some(t.span),
            Token::Word(w) if w.keyword == Keyword::FETCH => {
                if fetch.is_some() || depth > 1 {
                    return Err(UNSUPPORTED);
                }
                if depth == 0 {
                    // The original normalizer rejects any second FETCH.
                    break;
                }
                fetch = Some(select.ok_or(UNSUPPORTED)?);
            }
            _ => {}
        }
    }
    if fetch.is_some() {
        let end = close.ok_or(UNSUPPORTED)?;
        if !matches!(tokens[..end].iter().rev().find(|t| !matches!(t.token,Token::Whitespace(_))).map(|t| &t.token),
            Some(Token::Word(w)) if w.keyword == Keyword::ONLY)
        {
            return Err(UNSUPPORTED);
        }
        normalize_fetch(&mut tokens[..end])?;
    } else {
        normalize_fetch(tokens)?;
    }
    Ok(fetch)
}

// sqlparser 0.64 parses FETCH quantities with parse_value rather than
// parse_expr. MSSQL tokenizes @name as a Word, not a Placeholder. Adapt only
// the quantity of a complete terminal FETCH clause. The parser otherwise
// drops FIRST/NEXT, ROW(S) and ONLY, including whether they were omitted.
fn normalize_fetch(tokens: &mut [TokenWithSpan]) -> Result<()> {
    let mut significant = tokens
        .iter_mut()
        .filter(|t| !matches!(t.token, Token::Whitespace(_)));
    let keyword = |t: &TokenWithSpan| match &t.token {
        Token::Word(w) => w.keyword,
        _ => Keyword::NoKeyword,
    };
    if !significant.any(|t| keyword(t) == Keyword::FETCH) {
        return Ok(());
    }
    if !matches!(
        significant.next().map(|t| keyword(t)),
        Some(Keyword::FIRST | Keyword::NEXT)
    ) {
        return Err(UNSUPPORTED);
    }
    let quantity = &mut significant.next().ok_or(UNSUPPORTED)?.token;
    match quantity {
        Token::Word(w) if w.quote_style.is_none() && w.value.starts_with('@') => {
            *quantity = Token::Placeholder(w.value.clone());
        }
        Token::Number(_, false) => (),
        _ => return Err(UNSUPPORTED),
    }
    if !matches!(
        significant.next().map(|t| keyword(t)),
        Some(Keyword::ROW | Keyword::ROWS)
    ) || significant
        .next()
        .is_none_or(|t| keyword(t) != Keyword::ONLY)
        || !matches!(
            significant.next().map(|t| &t.token),
            None | Some(Token::SemiColon)
        )
        || significant.next().is_some()
    {
        return Err(UNSUPPORTED);
    }
    Ok(())
}

// All references point into one immutable catalog. No AST or client alias
// can enter the PG emitter. Client labels go to TDS metadata only.
struct ResolvedPlan<'a> {
    table: &'a Table,
    digest: [u8; 32],
    epoch: Option<u64>,
    typed_exprs: bool,
    join: Option<ResolvedJoin<'a>>,
    projection: Vec<Projection<'a>>,
    predicates: Vec<Predicate<'a>>,
    order: Vec<OrderKey<'a>>,
    page: Option<Page>,
    params: Vec<BindValue>,
}

struct ResolvedJoin<'a> {
    right: &'a Table,
    from: &'a MappedColumn,
    to: &'a MappedColumn,
    left: bool,
}

#[derive(Clone, Copy)]
struct FieldRef<'a> {
    occurrence: u8,
    column: &'a MappedColumn,
}

impl FieldRef<'_> {
    fn id(self) -> (u8, u32) {
        (self.occurrence, self.column.id)
    }
    fn emit(self, sql: &mut String, inputs: &mut Inputs) {
        inputs.column(self.occurrence, self.column.id);
        write!(sql, "t{}.{}", self.occurrence, self.column.quoted()).unwrap();
    }
}

enum Output<'a> {
    Mapped(FieldRef<'a>),
    CountStar,
    Computed(expr::Scalar<'a>),
}

struct Projection<'a> {
    output: Output<'a>,
    label: String,
}

struct OrderKey<'a> {
    column: &'a MappedColumn,
    descending: bool,
}

struct Page {
    take: Slot,
    skip: Option<Slot>,
}

// One-based PG position, assigned on first use in T-SQL.
#[derive(Clone, Copy)]
struct Slot(usize);

enum Integer<'a> {
    Column(&'a MappedColumn),
    Bind(Slot),
}

enum Predicate<'a> {
    Tree(Box<expr::Condition<'a>>),
    TextEqual(&'a MappedColumn, Slot),
    Compare(Integer<'a>, Comparison, Integer<'a>),
    Null {
        column: &'a MappedColumn,
        negated: bool,
    },
}

enum Comparison {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
}

impl Integer<'_> {
    fn emit(&self, sql: &mut String, inputs: &mut Inputs) {
        match self {
            Self::Column(column) => {
                inputs.column(0, column.id);
                write!(sql, "t0.{}", column.quoted()).unwrap();
            }
            Self::Bind(slot) => write!(sql, "${}::integer", slot.0).unwrap(),
        }
    }
}

impl Comparison {
    fn sql(&self) -> &'static str {
        match self {
            Self::Eq => " = ",
            Self::Ne => " <> ",
            Self::Gt => " > ",
            Self::Ge => " >= ",
            Self::Lt => " < ",
            Self::Le => " <= ",
        }
    }
}

fn text_equal(sql: &mut String, field: FieldRef, slot: Slot) {
    write!(sql, r#"(pg_catalog.rtrim(t{}.{}::text, ' ') COLLATE pg_catalog."C") = (pg_catalog.rtrim(${}::text, ' ') COLLATE pg_catalog."C")"#, field.occurrence, field.column.quoted(),slot.0).unwrap();
}

impl Predicate<'_> {
    fn emit(&self, sql: &mut String, inputs: &mut Inputs, budget: &mut Budget) -> Result<()> {
        match self {
            Self::Tree(condition) => condition.emit(sql, inputs, budget, 1)?,
            Self::TextEqual(column, slot) => {
                inputs.column(0, column.id);
                text_equal(
                    sql,
                    FieldRef {
                        occurrence: 0,
                        column,
                    },
                    *slot,
                );
            }
            Self::Compare(lhs, op, rhs) => {
                lhs.emit(sql, inputs);
                sql.push_str(op.sql());
                rhs.emit(sql, inputs);
            }
            Self::Null { column, negated } => {
                inputs.column(0, column.id);
                write!(sql, "t0.{}", column.quoted()).unwrap();
                sql.push_str(if *negated { " IS NOT NULL" } else { " IS NULL" });
            }
        }
        Ok(())
    }
}

impl ResolvedPlan<'_> {
    fn emit(self) -> Result<(QueryPlan, Budget)> {
        let mut sql = String::from("SELECT ");
        let mut inputs = Inputs::default();
        let mut budget = Budget::default();
        if self.typed_exprs {
            budget.clauses(self.order.len(), self.page.as_ref(), self.join.is_some())?;
        }
        let mut columns = Vec::with_capacity(self.projection.len());
        let mut outputs = Vec::with_capacity(self.projection.len());
        for (i, p) in self.projection.into_iter().enumerate() {
            if i != 0 {
                sql.push_str(", ");
            }
            let (kind, nullable) = match p.output {
                Output::Mapped(FieldRef { occurrence, column }) => {
                    inputs.column(occurrence, column.id);
                    budget.charge(1)?;
                    write!(sql, "t{occurrence}.{}", column.quoted()).unwrap();
                    outputs.push(OutputOrigin::Mapped {
                        occurrence,
                        column_id: column.id,
                    });
                    let null_extended =
                        occurrence == 1 && self.join.as_ref().is_some_and(|j| j.left);
                    (column.kind, column.nullable || null_extended)
                }
                Output::Computed(value) => {
                    outputs.push(value.computed(&mut sql, &mut inputs, &mut budget)?);
                    (value.kind, value.nullable)
                }
                Output::CountStar => {
                    budget.charge(1)?;
                    sql.push_str("count(*)::integer");
                    outputs.push(OutputOrigin::CountStar);
                    (Kind::Int, true)
                }
            };
            write!(sql, r#" AS "v{i}""#).unwrap();
            columns.push(Column {
                name: p.label,
                kind,
                nullable,
            });
        }
        write!(sql, " FROM ONLY {} AS t0", self.table.quoted()).unwrap();
        let join = self.join.map(|j| {
            inputs.column(0, j.from.id);
            inputs.column(1, j.to.id);
            let kind = if j.left { "LEFT" } else { "INNER" };
            write!(
                sql,
                " {kind} JOIN ONLY {} AS t1 ON t0.{} = t1.{}",
                j.right.quoted(),
                j.from.quoted(),
                j.to.quoted()
            )
            .unwrap();
            CatalogJoin {
                table_id: j.right.id,
                from_column: j.from.id,
                to_column: j.to.id,
                left: j.left,
            }
        });
        for (i, pred) in self.predicates.iter().enumerate() {
            sql.push_str(if i == 0 { " WHERE " } else { " AND " });
            pred.emit(&mut sql, &mut inputs, &mut budget)?;
        }
        for (i, key) in self.order.iter().enumerate() {
            sql.push_str(if i == 0 { " ORDER BY " } else { ", " });
            inputs.column(0, key.column.id);
            write!(sql, "t0.{}", key.column.quoted()).unwrap();
            sql.push_str(if key.descending { " DESC" } else { " ASC" });
            if key.column.nullable {
                sql.push_str(if key.descending {
                    " NULLS LAST"
                } else {
                    " NULLS FIRST"
                });
            }
        }
        if let Some(page) = self.page {
            write!(sql, " LIMIT ${}::integer", page.take.0).unwrap();
            if let Some(skip) = page.skip {
                write!(sql, " OFFSET ${}::integer", skip.0).unwrap();
            }
        } else if outputs != [OutputOrigin::CountStar] {
            // One extra row lets the executor report overflow to the client.
            write!(sql, " LIMIT {}", MAX_ROWS + 1).unwrap();
        }
        let (params, catalog) = match self.epoch {
            Some(epoch) => (
                Vec::new(),
                Some(Box::new(CatalogPlan {
                    blocks: None,
                    read: None,
                    page: None,
                    scoped: None,
                    relation: None,
                    dependencies: if self.typed_exprs {
                        inputs.columns
                    } else {
                        Vec::new()
                    },
                    epoch,
                    join,
                    params: self.params,
                    outputs,
                })),
            ),
            None => {
                let ints = self
                    .params
                    .into_iter()
                    .map(|p| match p {
                        BindValue::Int(n) => Ok(n),
                        _ => Err(UNSUPPORTED),
                    })
                    .collect::<Result<_>>()?;
                (ints, None)
            }
        };
        Ok((
            QueryPlan {
                catalog,
                source: Source::Catalog {
                    table_id: self.table.id,
                    digest: self.digest,
                },
                mapping_version: CATALOG_MAPPING_VERSION,
                sql,
                params,
                columns,
            },
            budget,
        ))
    }
}

#[cfg(test)]
mod typed_tests;

#[cfg(test)]
mod relational_tests;

#[cfg(test)]
mod scoped_tests;

#[cfg(test)]
mod paging_tests;

#[cfg(test)]
mod read_tests;

#[cfg(test)]
mod block_tests;

#[cfg(test)]
mod computed_tests;

#[cfg(test)]
mod collection_tests;
