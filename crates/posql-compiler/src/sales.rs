//! Opt-in sales-v2 grammar. Only the two checked projections below can name Orders.
use super::{
    Binder, INVALID_PARAM, Limit, MAX_PAGE_SIZE, Result, UNSUPPORTED, integer, mapped_table,
};
use posql_core::{Column, Kind, QueryPlan, SALES_MAPPING_VERSION, SessionCommand, Source};
use sqlparser::{
    ast::{
        BinaryOperator, Expr, Function, FunctionArg, FunctionArgExpr, FunctionArgumentList,
        FunctionArguments, Ident, Join, JoinConstraint, JoinOperator, ObjectNamePart, OrderBy,
        OrderByKind, OrderBySort, Query, Select, SelectItem, TableWithJoins, TopQuantity,
    },
    tokenizer::{Token, TokenWithSpan, Whitespace},
};

fn word(token: &Token, expected: &str, quote: Option<char>) -> bool {
    matches!(token, Token::Word(w) if w.quote_style == quote && w.value.eq_ignore_ascii_case(expected))
}

/// Recognise the entire batch before parsing can erase comments, quoting or extra separators.
pub(super) fn session(tokens: &[TokenWithSpan]) -> Option<SessionCommand> {
    let mut tokens = tokens
        .iter()
        .map(|t| &t.token)
        .filter(|t| {
            !matches!(
                t,
                Token::Whitespace(Whitespace::Space | Whitespace::Newline | Whitespace::Tab)
            )
        })
        .peekable();
    let first = tokens.next()?;
    let second = tokens.next()?;
    let result = if word(first, "SET", None) && word(second, "NOCOUNT", None) {
        let mode = tokens.next()?;
        let on = word(mode, "ON", None);
        if !on && !word(mode, "OFF", None) {
            return None;
        }
        SessionCommand::SetNoCount(on)
    } else if word(first, "SELECT", None) {
        let version = word(second, "@@VERSION", None);
        let database = word(second, "DB_NAME", None)
            && tokens.next() == Some(&Token::LParen)
            && tokens.next() == Some(&Token::RParen);
        if !version && !database {
            return None;
        }
        let named = tokens.next_if(|t| word(t, "AS", None)).is_some();
        if named {
            let label = if version { "Version" } else { "DatabaseName" };
            if !word(tokens.next()?, label, Some('[')) {
                return None;
            }
        }
        if version {
            SessionCommand::Version { named }
        } else {
            SessionCommand::DatabaseName { named }
        }
    } else {
        return None;
    };
    match tokens.next() {
        None => Some(result),
        Some(Token::SemiColon) if tokens.next().is_none() => Some(result),
        _ => None,
    }
}

pub(super) fn ident(id: &Ident, expected: &str) -> bool {
    matches!(id.quote_style, None | Some('[')) && id.value.eq_ignore_ascii_case(expected)
}

fn field(expr: &Expr, alias: &str, name: &str) -> bool {
    matches!(expr, Expr::CompoundIdentifier(parts)
        if matches!(parts.as_slice(), [a, n] if ident(a, alias) && ident(n, name)))
}

fn parameter(expr: &Expr, name: &str) -> bool {
    matches!(expr, Expr::Identifier(id) if id.quote_style.is_none() && id.value.eq_ignore_ascii_case(name))
}

fn check_join(from: &[TableWithJoins]) -> Result<()> {
    let [TableWithJoins { relation, joins }] = from else {
        return Err(UNSUPPORTED);
    };
    let [
        Join {
            relation: orders,
            global: false,
            join_operator:
                JoinOperator::Inner(JoinConstraint::On(Expr::BinaryOp {
                    left,
                    op: BinaryOperator::Eq,
                    right,
                })),
        },
    ] = joins.as_slice()
    else {
        return Err(UNSUPPORTED);
    };
    if !mapped_table(relation, "Customers", Some("c"))
        || !mapped_table(orders, "Orders", Some("o"))
        || !field(left, "c", "Id")
        || !field(right, "o", "CustomerId")
    {
        return Err(UNSUPPORTED);
    }
    Ok(())
}

fn projection<'a>(item: &'a SelectItem, name: &str) -> Result<&'a Expr> {
    match item {
        SelectItem::ExprWithAlias { expr, alias } if ident(alias, name) => Ok(expr),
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

fn check_order(order: Option<&OrderBy>) -> Result<()> {
    let Some(OrderBy {
        kind: OrderByKind::Expressions(terms),
        interpolate: None,
    }) = order
    else {
        return Err(UNSUPPORTED);
    };
    let [term] = terms.as_slice() else {
        return Err(UNSUPPORTED);
    };
    if !field(&term.expr, "o", "Id")
        || !matches!(term.options.sort, Some(OrderBySort::Asc))
        || term.options.nulls_first.is_some()
        || term.with_fill.is_some()
    {
        return Err(UNSUPPORTED);
    }
    Ok(())
}

fn column(name: &str, kind: Kind, nullable: bool) -> Column {
    Column {
        name: name.to_owned(),
        kind,
        nullable,
    }
}

const PAGE: &str = "SELECT o.order_id AS \"OrderId\", c.customer_id AS \"CustomerId\", \
    c.customer_name AS \"Name\", COALESCE(c.sort_key, 0) AS \"RankKey\", o.is_paid AS \"Paid\"";
const COUNT: &str = "SELECT count(*)::integer AS \"Total\"";
const JOIN: &str = " FROM ONLY public.customers AS c INNER JOIN ONLY public.orders AS o \
    ON c.customer_id = o.customer_id";

fn page_columns(items: &[SelectItem]) -> Result<Vec<Column>> {
    let [order, customer, name, rank, paid] = items else {
        return Err(UNSUPPORTED);
    };
    let rank = function(projection(rank, "RankKey")?, "ISNULL")?;
    let [
        FunctionArg::Unnamed(FunctionArgExpr::Expr(key)),
        FunctionArg::Unnamed(FunctionArgExpr::Expr(zero)),
    ] = rank
    else {
        return Err(UNSUPPORTED);
    };
    if !field(projection(order, "OrderId")?, "o", "Id")
        || !field(projection(customer, "CustomerId")?, "c", "Id")
        || !field(projection(name, "Name")?, "c", "Name")
        || !field(key, "c", "SortKey")
        || integer(zero)? != 0
        || !field(projection(paid, "Paid")?, "o", "Paid")
    {
        return Err(UNSUPPORTED);
    }
    Ok(vec![
        column("OrderId", Kind::Int, false),
        column("CustomerId", Kind::Int, false),
        column("Name", Kind::NVarChar, true),
        column("RankKey", Kind::Int, false),
        column("Paid", Kind::Bit, true),
    ])
}

pub(super) fn plan(
    query: &Query,
    select: &Select,
    rpc: bool,
    inputs: &[(String, Option<i32>)],
) -> Result<QueryPlan> {
    check_join(&select.from)?;
    let mut binder = Binder {
        has_table: true,
        inputs,
        positions: vec![],
    };
    let (projection_sql, columns, limit) = if let Some(top) = &select.top {
        check_order(query.order_by.as_ref())?;
        if let Some(TopQuantity::Expr(Expr::Identifier(id))) = &top.quantity
            && !id.value.eq_ignore_ascii_case("@take")
        {
            return Err(INVALID_PARAM);
        }
        let limit = binder.top(top)?;
        // G6 allowed oversized literal TOP for delayed errors. New J pages never do.
        if matches!(limit, Limit::Constant(n) if !(0..=MAX_PAGE_SIZE).contains(&n)) {
            return Err(UNSUPPORTED);
        }
        (PAGE, page_columns(&select.projection)?, Some(limit))
    } else {
        let [item] = select.projection.as_slice() else {
            return Err(UNSUPPORTED);
        };
        let args = function(projection(item, "Total")?, "COUNT")?;
        if query.order_by.is_some()
            || !matches!(args, [FunctionArg::Unnamed(FunctionArgExpr::Wildcard)])
        {
            return Err(UNSUPPORTED);
        }
        (COUNT, vec![column("Total", Kind::Int, true)], None)
    };

    let mut sql = format!("{projection_sql}{JOIN}");
    if let Some(selection) = &select.selection {
        let Expr::BinaryOp {
            left,
            op: BinaryOperator::Gt,
            right,
        } = selection
        else {
            return Err(UNSUPPORTED);
        };
        if !field(left, "o", "Id") || !parameter(right, "@after") {
            return Err(UNSUPPORTED);
        }
        let position = binder.bind(right)?;
        sql.push_str(&format!(" WHERE o.order_id > ${position}::integer"));
    }
    if let Some(limit) = limit {
        sql.push_str(" ORDER BY o.order_id ASC NULLS FIRST LIMIT ");
        match limit {
            Limit::Constant(n) => sql.push_str(&n.to_string()),
            Limit::Bind(pos) => sql.push_str(&format!("${pos}::integer")),
        }
    }
    if binder.positions.len() != inputs.len() || rpc == inputs.is_empty() {
        return Err(INVALID_PARAM);
    }
    Ok(QueryPlan {
        source: Source::CustomersOrders,
        mapping_version: SALES_MAPPING_VERSION,
        sql,
        params: binder.positions.into_iter().map(|i| inputs[i].1).collect(),
        columns,
    })
}

#[cfg(test)]
mod tests;
