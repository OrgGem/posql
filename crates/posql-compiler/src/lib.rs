//! Compile the read-only SQL profiles. Only emit SQL from checked
//! expressions; in particular, never forward an AST fragment via Display.

mod catalog;
mod sales;

pub use catalog::{compile_catalog, compile_catalog_typed};

use posql_core::{Column, Command, Kind, MAX_COLUMNS, MAX_ROWS, QueryPlan, Source, SqlProfile};
use sqlparser::{
    ast::{
        BinaryOperator, Expr, Function, FunctionArg, FunctionArgumentList, FunctionArguments,
        GroupByExpr, Ident, ObjectNamePart, OrderBy, OrderByKind, OrderBySort, Query, Select,
        SelectFlavor, SelectItem, SetExpr, Statement, TableAlias, TableFactor, TableWithJoins, Top,
        TopQuantity, Value,
    },
    dialect::MsSqlDialect,
    keywords::Keyword,
    parser::Parser,
    tokenizer::{Token, TokenWithSpan, Tokenizer},
};
use std::fmt::Write;

type Result<T> = std::result::Result<T, &'static str>;
const UNSUPPORTED: &str = "Unsupported SELECT feature";
const INVALID_PARAM: &str = "Invalid integer parameter";
const MAX_PAGE_SIZE: i32 = {
    // Reserve one more SQL int value for detecting a response over the cap.
    assert!(MAX_ROWS < i32::MAX as usize);
    MAX_ROWS as i32
};
const CUSTOMER_FETCH_LIMIT: i32 = MAX_PAGE_SIZE + 1;
const MAX_PARAMS: usize = 32;
const MAX_TOKENS: usize = 256;

/// The physical names in this catalog are constants, never user identifiers.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    Id,
    Name,
    SortKey,
}

impl Field {
    fn resolve(id: &Ident) -> Result<Self> {
        [Self::Id, Self::Name, Self::SortKey]
            .into_iter()
            .find(|field| id.value.eq_ignore_ascii_case(field.logical()))
            .ok_or("Unknown column")
    }

    fn physical(self) -> &'static str {
        match self {
            Self::Id => "customer_id",
            Self::Name => "customer_name",
            Self::SortKey => "sort_key",
        }
    }

    fn logical(self) -> &'static str {
        match self {
            Self::Id => "Id",
            Self::Name => "Name",
            Self::SortKey => "SortKey",
        }
    }
}

// Position is one-based. The same parameter may occur more than once.
#[derive(Clone, Copy)]
enum Scalar {
    Column(Field),
    Literal(i32),
    Bind(usize),
    AddBinds(usize, usize),
}

impl Scalar {
    // Write only checked fragments into the final SQL, without temporary strings.
    fn append(self, sql: &mut String) {
        match self {
            Self::Column(f) => sql.push_str(f.physical()),
            Self::Literal(n) => write!(sql, "{n}").unwrap(),
            Self::Bind(p) => write!(sql, "${p}::integer").unwrap(),
            Self::AddBinds(a, b) => write!(sql, "${a}::integer + ${b}::integer").unwrap(),
        }
    }

    fn metadata(self, alias: Option<&Ident>) -> Result<Column> {
        let name = match alias {
            // Keep the PostgreSQL label intact (no silent identifier truncation).
            Some(id)
                if !id.value.is_empty() && id.value.len() <= 63 && !id.value.contains('\0') =>
            {
                id.value.clone()
            }
            Some(_) => return Err("Unsupported column alias"),
            None => match self {
                Self::Column(f) => f.logical().to_owned(),
                _ => String::new(),
            },
        };
        Ok(Column {
            name,
            kind: if matches!(self, Self::Column(Field::Name)) {
                Kind::NVarChar
            } else {
                Kind::Int
            },
            nullable: !matches!(self, Self::Literal(_) | Self::Column(Field::Id)),
        })
    }
}

enum Limit {
    Constant(i32),
    Bind(usize),
}

impl Limit {
    fn append(self, sql: &mut String) {
        sql.push_str(" LIMIT ");
        match self {
            Self::Constant(n) => Scalar::Literal(n),
            Self::Bind(p) => Scalar::Bind(p),
        }
        .append(sql);
    }
}

struct Binder<'a> {
    has_table: bool,
    inputs: &'a [(String, Option<i32>)],
    // One-based PG position for each RPC input, zero until its first use.
    positions: [usize; MAX_PARAMS],
    params: Vec<Option<i32>>,
}

impl<'a> Binder<'a> {
    fn new(has_table: bool, inputs: &'a [(String, Option<i32>)]) -> Self {
        Self {
            has_table,
            inputs,
            positions: [0; MAX_PARAMS],
            params: Vec::with_capacity(inputs.len()),
        }
    }

    fn finish(self) -> Result<Vec<Option<i32>>> {
        if self.params.len() != self.inputs.len() {
            return Err(INVALID_PARAM);
        }
        Ok(self.params)
    }

    fn bind(&mut self, expr: &Expr) -> Result<usize> {
        let Expr::Identifier(id) = expr else {
            return Err(INVALID_PARAM);
        };
        if id.quote_style.is_some() || !id.value.starts_with('@') || id.value.starts_with("@@") {
            return Err(INVALID_PARAM);
        }
        let input = self
            .inputs
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(&id.value))
            .ok_or(INVALID_PARAM)?;
        let pos = self.positions.get_mut(input).ok_or(INVALID_PARAM)?;
        if *pos == 0 {
            self.params.push(self.inputs[input].1);
            *pos = self.params.len();
        }
        Ok(*pos)
    }

    fn top(&mut self, top: &Top) -> Result<Limit> {
        let Top {
            with_ties: false,
            percent: false,
            quantity: Some(quantity),
        } = top
        else {
            return Err(UNSUPPORTED);
        };
        match quantity {
            TopQuantity::Constant(n) => {
                Ok(Limit::Constant(i32::try_from(*n).map_err(|_| UNSUPPORTED)?))
            }
            TopQuantity::Expr(expr @ Expr::Identifier(_)) => {
                let pos = self.bind(expr)?;
                // PostgreSQL treats LIMIT NULL as unbounded. Validate each
                // request before returning a plan, even when SQL is reused.
                let value = self.params[pos - 1];
                if !matches!(value, Some(0..=MAX_PAGE_SIZE)) {
                    return Err(INVALID_PARAM);
                }
                Ok(Limit::Bind(pos))
            }
            TopQuantity::Expr(expr) => integer(expr).map(Limit::Constant),
        }
    }

    fn scalar(&mut self, expr: &Expr) -> Result<Scalar> {
        match expr {
            Expr::Value(_) => integer(expr).map(Scalar::Literal),
            Expr::Identifier(id) if id.value.starts_with('@') => self.bind(expr).map(Scalar::Bind),
            Expr::Identifier(id) if self.has_table => Field::resolve(id).map(Scalar::Column),
            Expr::BinaryOp {
                left,
                op: BinaryOperator::Plus,
                right,
            } => Ok(Scalar::AddBinds(self.bind(left)?, self.bind(right)?)),
            _ => Err(UNSUPPORTED),
        }
    }

    fn predicate(&mut self, expr: &Expr, sql: &mut String) -> Result<()> {
        // AND is the only supported connective. Nested groups can be flattened
        // without changing NULL semantics or first-use order of the binds.
        let (left, op, right) = match expr {
            Expr::Nested(inner) => return self.predicate(inner, sql),
            Expr::BinaryOp {
                left,
                op: BinaryOperator::And,
                right,
            } => {
                self.predicate(left, sql)?;
                sql.push_str(" AND ");
                return self.predicate(right, sql);
            }
            Expr::IsNull(arg) | Expr::IsNotNull(arg) => {
                let Scalar::Column(Field::SortKey) = self.scalar(arg)? else {
                    return Err(UNSUPPORTED);
                };
                sql.push_str(Field::SortKey.physical());
                sql.push_str(if matches!(expr, Expr::IsNull(_)) {
                    " IS NULL"
                } else {
                    " IS NOT NULL"
                });
                return Ok(());
            }
            Expr::BinaryOp { left, op, right } => (left, op, right),
            _ => return Err(UNSUPPORTED),
        };
        let op = match op {
            BinaryOperator::Eq => "=",
            BinaryOperator::Gt => ">",
            BinaryOperator::GtEq => ">=",
            BinaryOperator::Lt => "<",
            BinaryOperator::LtEq => "<=",
            BinaryOperator::NotEq => "<>",
            _ => return Err(UNSUPPORTED),
        };
        let left = self.scalar(left)?;
        let right = self.scalar(right)?;
        // Text comparison requires a collation policy, outside customers-v1.
        if matches!(left, Scalar::Column(Field::Name))
            || matches!(right, Scalar::Column(Field::Name))
        {
            return Err(UNSUPPORTED);
        }
        left.append(sql);
        sql.push(' ');
        sql.push_str(op);
        sql.push(' ');
        right.append(sql);
        Ok(())
    }
}

fn integer(expr: &Expr) -> Result<i32> {
    if let Expr::Value(v) = expr
        && let Value::Number(s, false) = &v.value
    {
        return s.parse::<i32>().map_err(|_| UNSUPPORTED);
    }
    Err(UNSUPPORTED)
}

fn mapped_table(relation: &TableFactor, table: &str, alias: Option<&str>) -> bool {
    let TableFactor::Table {
        name,
        alias: actual_alias,
        args: None,
        with_hints,
        version: None,
        with_ordinality: false,
        partitions,
        json_path: None,
        sample: None,
        index_directives,
        inheritance: None,
    } = relation
    else {
        return false;
    };
    let is_name = |part: &ObjectNamePart, expected: &str| {
        matches!(part, ObjectNamePart::Identifier(id) if id.value.eq_ignore_ascii_case(expected)
            && (alias.is_none() || matches!(id.quote_style, None | Some('['))))
    };
    let alias_matches = match (alias, actual_alias) {
        (None, None) => true,
        (
            Some(expected),
            Some(TableAlias {
                explicit: true,
                name,
                columns,
                at: None,
            }),
        ) => columns.is_empty() && sales::ident(name, expected),
        _ => false,
    };
    alias_matches
        && with_hints.is_empty()
        && partitions.is_empty()
        && index_directives.is_empty()
        && matches!(name.0.as_slice(),
            [schema, name] if is_name(schema, "dbo") && is_name(name, table))
}

fn customers(from: &[TableWithJoins]) -> Result<bool> {
    match from {
        [] => Ok(false),
        [TableWithJoins { relation, joins }]
            if joins.is_empty() && mapped_table(relation, "Customers", None) =>
        {
            Ok(true)
        }
        _ => Err(UNSUPPORTED),
    }
}

/// COUNT and ISNULL have different argument lists but neither admits modifiers.
fn function<'a>(expr: &'a Expr, expected: &str) -> Result<&'a [FunctionArg]> {
    let Expr::Function(Function {
        name,
        uses_odbc_syntax: false,
        parameters: FunctionArguments::None,
        args:
            FunctionArguments::List(FunctionArgumentList {
                duplicate_treatment: None,
                args,
                clauses,
            }),
        within_group,
        filter: None,
        null_treatment: None,
        over: None,
    }) = expr
    else {
        return Err(UNSUPPORTED);
    };
    if !matches!(name.0.as_slice(), [ObjectNamePart::Identifier(id)]
        if id.quote_style.is_none() && id.value.eq_ignore_ascii_case(expected))
        || !clauses.is_empty()
        || !within_group.is_empty()
    {
        return Err(UNSUPPORTED);
    }
    Ok(args)
}

fn simple_select(query: &Query) -> Result<&Select> {
    if query.limit_clause.is_some() || query.fetch.is_some() {
        return Err(UNSUPPORTED);
    }
    select_shape(query)
}

// Validate the common SELECT envelope. Callers check paging in their own
// grammar so the two historical profiles still reject OFFSET/FETCH.
fn select_shape(query: &Query) -> Result<&Select> {
    let SetExpr::Select(select) = query_body(query)? else {
        return Err(UNSUPPORTED);
    };
    let groups = validate_select(select)?;
    if select.distinct.is_some() || !groups.is_empty() || select.having.is_some() {
        return Err(UNSUPPORTED);
    }
    Ok(select)
}

fn query_body(query: &Query) -> Result<&SetExpr> {
    if query.with.is_some() {
        return Err(UNSUPPORTED);
    }
    query_body_with(query)
}

// Only a format 5 or later catalog root can process WITH. All other callers go through
// query_body and still reject it without inspecting any CTEs.
fn query_body_with(query: &Query) -> Result<&SetExpr> {
    let Query {
        with: _,
        body,
        order_by: _,
        limit_clause: _,
        fetch: _,
        locks,
        for_clause: None,
        settings: None,
        format_clause: None,
        pipe_operators,
    } = query
    else {
        return Err(UNSUPPORTED);
    };
    if !locks.is_empty() || !pipe_operators.is_empty() {
        return Err(UNSUPPORTED);
    }
    Ok(body)
}

// The caller checks DISTINCT, GROUP BY, HAVING, paging and the query-level
// clauses for the chosen grammar. All profiles reject the same escape hatches.
fn validate_select(select: &Select) -> Result<&[Expr]> {
    let Select {
        select_token: _,
        optimizer_hints,
        distinct: _,
        select_modifiers: None,
        top: _,
        top_before_distinct: _,
        projection,
        exclude: None,
        into: None,
        from: _,
        lateral_views,
        prewhere: None,
        selection: _,
        connect_by,
        group_by: GroupByExpr::Expressions(groups, modifiers),
        cluster_by,
        distribute_by,
        sort_by,
        having: _,
        named_window,
        qualify: None,
        window_before_qualify: _,
        value_table_mode: None,
        flavor: SelectFlavor::Standard,
    } = select
    else {
        return Err(UNSUPPORTED);
    };
    if !(1..=MAX_COLUMNS).contains(&projection.len())
        || !optimizer_hints.is_empty()
        || !lateral_views.is_empty()
        || !connect_by.is_empty()
        || !modifiers.is_empty()
        || !cluster_by.is_empty()
        || !distribute_by.is_empty()
        || !sort_by.is_empty()
        || !named_window.is_empty()
    {
        return Err(UNSUPPORTED);
    }
    Ok(groups)
}

fn order_and_limit(
    query: &Query,
    select: &Select,
    limit: Option<Limit>,
    sql: &mut String,
) -> Result<()> {
    let mut ordered_id = false;
    let mut ordered_sort_key = false;
    if let Some(order) = &query.order_by {
        let OrderBy {
            kind: OrderByKind::Expressions(terms),
            interpolate: None,
        } = order
        else {
            return Err(UNSUPPORTED);
        };
        if select.from.is_empty() || terms.is_empty() {
            return Err(UNSUPPORTED);
        }
        for (index, term) in terms.iter().enumerate() {
            let Expr::Identifier(id) = &term.expr else {
                return Err(UNSUPPORTED);
            };
            let key = Field::resolve(id)?;
            let seen = match key {
                Field::Id => &mut ordered_id,
                Field::SortKey => &mut ordered_sort_key,
                Field::Name => return Err(UNSUPPORTED),
            };
            // In ORDER BY, both SQL dialects can resolve a name to an
            // output alias before a table column. Guard both namespaces.
            let shadowed = select.projection.iter().any(|item| {
                let SelectItem::ExprWithAlias { expr, alias } = item else {
                    return false;
                };
                let matches_key = alias.value.eq_ignore_ascii_case(key.logical())
                    || alias.value == key.physical();
                matches_key
                    && !matches!(expr, Expr::Identifier(source)
                    if source.value.eq_ignore_ascii_case(key.logical()))
            });
            if shadowed || *seen || term.with_fill.is_some() || term.options.nulls_first.is_some() {
                return Err(UNSUPPORTED);
            }
            sql.push_str(if index == 0 { " ORDER BY " } else { ", " });
            *seen = true;
            sql.push_str(key.physical());
            // The executor verifies a NOT NULL primary key on every read.
            // Only SortKey needs T-SQL's non-default NULL ordering in PG.
            sql.push_str(match (key, &term.options.sort) {
                (Field::Id, None | Some(OrderBySort::Asc)) => " ASC",
                (Field::Id, Some(OrderBySort::Desc)) => " DESC",
                (Field::SortKey, None | Some(OrderBySort::Asc)) => " ASC NULLS FIRST",
                (Field::SortKey, Some(OrderBySort::Desc)) => " DESC NULLS LAST",
                _ => return Err(UNSUPPORTED),
            });
        }
    }
    if limit.is_some() && !ordered_id {
        return Err("TOP requires deterministic ORDER BY Id");
    }
    if ordered_sort_key && matches!(limit, Some(Limit::Bind(_))) {
        return Err(UNSUPPORTED);
    }
    // Keep one extra row so the executor can report overflow instead of
    // silently truncating. Implicit limits never add an ORDER BY requirement.
    let fetch = match limit {
        Some(Limit::Constant(n)) => Limit::Constant(n.min(CUSTOMER_FETCH_LIMIT)),
        Some(bind) => bind,
        None if select.from.is_empty() => return Ok(()),
        None => Limit::Constant(CUSTOMER_FETCH_LIMIT),
    };
    fetch.append(sql);
    Ok(())
}

/// Recognize only a standalone SET NOCOUNT batch. The server calls this
/// for format 3 SQLBatch, never for RPC or the older catalog versions.
pub fn catalog_nocount(sql: &str) -> Option<posql_core::SessionCommand> {
    // Only SET can change this state. Skip a second tokenization for reads.
    if !sql.trim_start().get(..3)?.eq_ignore_ascii_case("SET") {
        return None;
    }
    let tokens = request_tokens::<()>(sql, &[]).ok()?;
    sales::session(&tokens).filter(|c| matches!(c, posql_core::SessionCommand::SetNoCount(_)))
}

/// Classify a complete decoded request. Session state lives in the TDS adapter.
pub fn classify(
    profile: SqlProfile,
    rpc: bool,
    sql: &str,
    params: &[(String, Option<i32>)],
) -> Result<Command> {
    if !rpc && !params.is_empty() {
        return Err(INVALID_PARAM);
    }
    if profile == SqlProfile::CustomersV1 {
        return compile(sql, params).map(Command::Query);
    }
    let tokens = request_tokens(sql, params)?;
    if !rpc && let Some(command) = sales::session(&tokens) {
        return Ok(Command::Session(command));
    }
    // The parser normalizes "alias = expr" and implicit aliases into the same
    // node as "expr AS alias". J and K require explicit AS on every item.
    let projected_aliases = tokens
        .iter()
        .filter_map(|t| match &t.token {
            Token::Word(word) => Some(word.keyword),
            _ => None,
        })
        .take_while(|&word| word != Keyword::FROM)
        .filter(|&word| word == Keyword::AS)
        .count();
    let statements = parse(tokens)?;
    if let [Statement::Query(query)] = statements.as_slice()
        && let SetExpr::Select(select) = query.body.as_ref()
        && select.from.iter().any(|table| !table.joins.is_empty())
    {
        if projected_aliases != select.projection.len() {
            return Err(UNSUPPORTED);
        }
        return sales::plan(query, simple_select(query)?, rpc, params).map(Command::Query);
    }
    plan(&statements, params).map(Command::Query)
}

/// Preserve the original Customers-only API and query semantics.
pub fn compile(sql: &str, params: &[(String, Option<i32>)]) -> Result<QueryPlan> {
    let tokens = request_tokens(sql, params)?;
    let statements = parse(tokens)?;
    plan(&statements, params)
}

fn request_tokens<T>(sql: &str, params: &[(String, T)]) -> Result<Vec<TokenWithSpan>> {
    if sql.len() > 8192 || params.len() > MAX_PARAMS {
        return Err(UNSUPPORTED);
    }
    tokenize(sql)
}

fn tokenize(sql: &str) -> Result<Vec<TokenWithSpan>> {
    // A reservation hint only. Preserve all whitespace, comments and spans.
    let mut tokens = Vec::with_capacity((sql.len() / 2).min(MAX_TOKENS));
    Tokenizer::new(&MsSqlDialect {}, sql)
        .tokenize_with_location_into_buf(&mut tokens)
        .map_err(|_| "Invalid T-SQL")?;
    // Bound flat expressions independently of parser depth. Reject LIMIT ALL
    // here because sqlparser 0.64 drops that clause from the AST.
    let mut previous = Keyword::NoKeyword;
    for (index, token) in tokens
        .iter()
        .filter(|t| !matches!(t.token, Token::Whitespace(_)))
        .enumerate()
    {
        let keyword = match &token.token {
            Token::Word(word) => word.keyword,
            _ => Keyword::NoKeyword,
        };
        if index >= MAX_TOKENS || (previous == Keyword::LIMIT && keyword == Keyword::ALL) {
            return Err(UNSUPPORTED);
        }
        previous = keyword;
    }
    Ok(tokens)
}

fn parse(tokens: Vec<TokenWithSpan>) -> Result<Vec<Statement>> {
    Parser::new(&MsSqlDialect {})
        .with_recursion_limit(16)
        .with_tokens_with_locations(tokens)
        .parse_statements()
        .map_err(|_| "Invalid T-SQL")
}

fn plan(statements: &[Statement], params: &[(String, Option<i32>)]) -> Result<QueryPlan> {
    let [Statement::Query(query)] = statements else {
        return Err(UNSUPPORTED);
    };
    let select = simple_select(query)?;
    let mut binder = Binder::new(customers(&select.from)?, params);
    // TOP is the first expression in T-SQL, even though LIMIT is emitted last.
    let limit = select.top.as_ref().map(|top| binder.top(top)).transpose()?;
    let mut columns = Vec::with_capacity(select.projection.len());
    // The projection is bounded by MAX_COLUMNS. Leave space for common
    // table clauses, while allowing longer expressions and aliases to grow.
    let clauses = if binder.has_table { 128 } else { 8 };
    let mut sql = String::with_capacity(clauses + 32 * select.projection.len());
    sql.push_str("SELECT ");
    for item in &select.projection {
        let (expr, alias) = match item {
            SelectItem::ExprWithAlias { expr, alias } => (expr, Some(alias)),
            SelectItem::UnnamedExpr(expr) => (expr, None),
            _ => return Err(UNSUPPORTED),
        };
        let scalar = binder.scalar(expr)?;
        let column = scalar.metadata(alias)?;
        if !columns.is_empty() {
            sql.push_str(", ");
        }
        scalar.append(&mut sql);
        if !column.name.is_empty() {
            sql.push_str(" AS \"");
            for part in column.name.split_inclusive('"') {
                sql.push_str(part);
                if part.ends_with('"') {
                    sql.push('"');
                }
            }
            sql.push('"');
        }
        columns.push(column);
    }
    if binder.has_table {
        // Unmapped inheritance children do not share the parent primary key.
        sql.push_str(" FROM ONLY public.customers");
    }
    if let Some(expr) = &select.selection {
        sql.push_str(" WHERE ");
        binder.predicate(expr, &mut sql)?;
    }
    order_and_limit(query, select, limit, &mut sql)?;
    Ok(QueryPlan {
        catalog: None,
        mapping_version: posql_core::MAPPING_VERSION,
        source: if binder.has_table {
            Source::Customers
        } else {
            Source::NoTable
        },
        sql,
        params: binder.finish()?,
        columns,
    })
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod workload;
