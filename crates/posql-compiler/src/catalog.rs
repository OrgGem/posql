//! catalog-v1. Resolve all names, types and bind slots before emitting PG SQL.
//! This path shares the SELECT envelope and parser budgets with the legacy
//! profiles. It never falls back to their hard-coded table mappings.
mod resolve;
#[cfg(test)]
mod tests;

use super::{Result, UNSUPPORTED, parse, request_tokens};
use posql_catalog::{CatalogSnapshot, MappedColumn, Table};
use posql_core::{CATALOG_MAPPING_VERSION, Column, MAX_ROWS, QueryPlan, Source};
use sqlparser::{
    ast::Statement,
    keywords::Keyword,
    tokenizer::{Token, TokenWithSpan},
};
use std::fmt::Write;

/// Compile exactly one mapped read against the session's verified snapshot.
pub fn compile_catalog(
    catalog: &CatalogSnapshot,
    sql: &str,
    params: &[(String, Option<i32>)],
) -> Result<QueryPlan> {
    let mut tokens = request_tokens(sql, params)?;
    normalize_fetch(&mut tokens)?;
    let statements = parse(tokens)?;
    let [Statement::Query(query)] = statements.as_slice() else {
        return Err(UNSUPPORTED);
    };
    Ok(resolve::resolve(catalog, query, params)?.emit())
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
    projection: Vec<Projection<'a>>,
    predicates: Vec<Predicate<'a>>,
    order: Vec<OrderKey<'a>>,
    page: Option<Page>,
    params: Vec<Option<i32>>,
}

struct Projection<'a> {
    column: &'a MappedColumn,
    label: String,
}

struct OrderKey<'a> {
    column: &'a MappedColumn,
    descending: bool,
}

struct Page {
    take: IntSlot,
    skip: Option<IntSlot>,
}

// Both int literals and declared RPC parameters are bound as INT4.
#[derive(Clone, Copy)]
struct IntSlot(usize);

enum Integer<'a> {
    Column(&'a MappedColumn),
    Bind(IntSlot),
}

enum Predicate<'a> {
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
    fn emit(&self, sql: &mut String) {
        match self {
            Self::Column(column) => write!(sql, "t0.{}", column.quoted()).unwrap(),
            Self::Bind(slot) => write!(sql, "${}::integer", slot.0).unwrap(),
        }
    }
}

impl Predicate<'_> {
    fn emit(&self, sql: &mut String) {
        match self {
            Self::Compare(lhs, op, rhs) => {
                lhs.emit(sql);
                sql.push_str(match op {
                    Comparison::Eq => " = ",
                    Comparison::Ne => " <> ",
                    Comparison::Gt => " > ",
                    Comparison::Ge => " >= ",
                    Comparison::Lt => " < ",
                    Comparison::Le => " <= ",
                });
                rhs.emit(sql);
            }
            Self::Null { column, negated } => {
                write!(sql, "t0.{}", column.quoted()).unwrap();
                sql.push_str(if *negated { " IS NOT NULL" } else { " IS NULL" });
            }
        }
    }
}

impl ResolvedPlan<'_> {
    fn emit(self) -> QueryPlan {
        let mut sql = String::from("SELECT ");
        let mut columns = Vec::with_capacity(self.projection.len());
        for (i, p) in self.projection.into_iter().enumerate() {
            if i != 0 {
                sql.push_str(", ");
            }
            write!(sql, r#"t0.{} AS "v{i}""#, p.column.quoted()).unwrap();
            columns.push(Column {
                name: p.label,
                kind: p.column.kind,
                nullable: p.column.nullable,
            });
        }
        write!(sql, " FROM ONLY {} AS t0", self.table.quoted()).unwrap();
        for (i, pred) in self.predicates.iter().enumerate() {
            sql.push_str(if i == 0 { " WHERE " } else { " AND " });
            pred.emit(&mut sql);
        }
        for (i, key) in self.order.iter().enumerate() {
            sql.push_str(if i == 0 { " ORDER BY " } else { ", " });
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
        } else {
            // One extra row lets the executor report overflow to the client.
            write!(sql, " LIMIT {}", MAX_ROWS + 1).unwrap();
        }
        QueryPlan {
            catalog: None,
            source: Source::Catalog {
                table_id: self.table.id,
                digest: self.digest,
            },
            mapping_version: CATALOG_MAPPING_VERSION,
            sql,
            params: self.params,
            columns,
        }
    }
}
