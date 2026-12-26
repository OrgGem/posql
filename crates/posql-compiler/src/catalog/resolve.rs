//! Name resolution, expression typing and request-local bind values.
use super::{Comparison, IntSlot, Integer, OrderKey, Page, Predicate, Projection, ResolvedPlan};
use crate::{INVALID_PARAM, MAX_PAGE_SIZE, MAX_PARAMS, Result, UNSUPPORTED, integer, select_shape};
use posql_catalog::{CatalogSnapshot, MappedColumn, Table};
use posql_core::Kind;
use sqlparser::ast::{
    BinaryOperator, Expr, Fetch, Ident, LimitClause, ObjectNamePart, Offset, OffsetRows, OrderBy,
    OrderByKind, OrderBySort, Query, SelectItem, TableAlias, TableFactor, TableWithJoins, Top,
    TopQuantity, UnaryOperator, Value,
};

pub(super) fn resolve<'a>(
    catalog: &'a CatalogSnapshot,
    query: &Query,
    params: &[(String, Option<i32>)],
) -> Result<ResolvedPlan<'a>> {
    let select = select_shape(query)?;
    let scope = Scope::new(catalog, &select.from)?;
    let mut binds = Bindings::new(params);
    // TOP is syntactically first, OFFSET/FETCH last. PG placeholder numbers
    // follow first use in T-SQL even when LIMIT precedes OFFSET in PG.
    let top = select.top.as_ref().map(|top| binds.top(top)).transpose()?;
    let projection = scope.project(&select.projection)?;
    let mut predicates = Vec::new();
    if let Some(expr) = &select.selection {
        scope.filter(expr, &mut binds, &mut predicates)?;
    }
    let order = scope.order(query.order_by.as_ref(), &projection)?;
    let page = binds.page(top, query.limit_clause.as_ref(), query.fetch.as_ref())?;
    if page.is_some()
        && !scope
            .table
            .primary_key
            .iter()
            .all(|id| order.iter().any(|key| key.column.id == *id))
    {
        return Err("Paging requires ORDER BY including the complete primary key");
    }
    Ok(ResolvedPlan {
        table: scope.table,
        digest: catalog.digest(),
        projection,
        predicates,
        order,
        page,
        params: binds.finish()?,
    })
}

fn identifier(id: &Ident) -> Result<&str> {
    let name = id.value.as_str();
    if !matches!(id.quote_style, None | Some('['))
        || !(1..=128).contains(&name.len())
        || name.as_bytes()[0].is_ascii_digit()
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(UNSUPPORTED);
    }
    Ok(name)
}

struct Scope<'a, 'q> {
    table: &'a Table,
    alias: Option<&'q str>,
}

impl<'a, 'q> Scope<'a, 'q> {
    fn new(catalog: &'a CatalogSnapshot, from: &'q [TableWithJoins]) -> Result<Self> {
        let [TableWithJoins { relation, joins }] = from else {
            return Err(UNSUPPORTED);
        };
        let TableFactor::Table {
            name,
            alias,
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
            return Err(UNSUPPORTED);
        };
        if !joins.is_empty()
            || !with_hints.is_empty()
            || !partitions.is_empty()
            || !index_directives.is_empty()
        {
            return Err(UNSUPPORTED);
        }
        let [
            ObjectNamePart::Identifier(schema),
            ObjectNamePart::Identifier(table),
        ] = name.0.as_slice()
        else {
            return Err(UNSUPPORTED);
        };
        let table = catalog
            .table(identifier(schema)?, identifier(table)?)
            .ok_or(UNSUPPORTED)?;
        let alias = match alias {
            None => None,
            Some(TableAlias {
                name,
                columns,
                at: None,
                explicit: _,
            }) if columns.is_empty() => Some(identifier(name)?),
            _ => return Err(UNSUPPORTED),
        };
        Ok(Self { table, alias })
    }

    // Resolve every reference, including non-projected columns in predicates
    // and sorting. An alias hides the original table name.
    fn column(&self, expr: &Expr) -> Result<&'a MappedColumn> {
        let name = match expr {
            Expr::Identifier(id) => identifier(id)?,
            Expr::CompoundIdentifier(ids) => match ids.as_slice() {
                [qualifier, id]
                    if identifier(qualifier)?
                        .eq_ignore_ascii_case(self.alias.unwrap_or(&self.table.logical[1])) =>
                {
                    identifier(id)?
                }
                [schema, table, id]
                    if self.alias.is_none()
                        && identifier(schema)?.eq_ignore_ascii_case(&self.table.logical[0])
                        && identifier(table)?.eq_ignore_ascii_case(&self.table.logical[1]) =>
                {
                    identifier(id)?
                }
                _ => return Err(UNSUPPORTED),
            },
            _ => return Err(UNSUPPORTED),
        };
        self.table.column(name).ok_or(UNSUPPORTED)
    }

    fn project(&self, items: &[SelectItem]) -> Result<Vec<Projection<'a>>> {
        let mut columns: Vec<Projection<'_>> = Vec::with_capacity(items.len());
        for item in items {
            let (expr, alias) = match item {
                SelectItem::UnnamedExpr(expr) => (expr, None),
                SelectItem::ExprWithAlias { expr, alias } => (expr, Some(identifier(alias)?)),
                _ => return Err(UNSUPPORTED),
            };
            let column = self.column(expr)?;
            let name = alias.unwrap_or(&column.name);
            if columns.iter().any(|p| p.label.eq_ignore_ascii_case(name)) {
                return Err("Ambiguous output label");
            }
            columns.push(Projection {
                column,
                label: name.to_owned(),
            });
        }
        Ok(columns)
    }

    fn order(
        &self,
        order: Option<&OrderBy>,
        projection: &[Projection<'a>],
    ) -> Result<Vec<OrderKey<'a>>> {
        let Some(order) = order else {
            return Ok(Vec::new());
        };
        let OrderBy {
            kind: OrderByKind::Expressions(terms),
            interpolate: None,
        } = order
        else {
            return Err(UNSUPPORTED);
        };
        if terms.is_empty() {
            return Err(UNSUPPORTED);
        }
        let mut keys: Vec<OrderKey<'_>> = Vec::with_capacity(terms.len());
        for term in terms {
            // Only an unqualified ORDER BY name can designate an output label.
            // Refuse conflicting meanings instead of relying on PG lookup.
            let column = if let Expr::Identifier(id) = &term.expr
                && let Some(p) = projection
                    .iter()
                    .find(|p| p.label.eq_ignore_ascii_case(&id.value))
            {
                if self
                    .table
                    .column(identifier(id)?)
                    .is_some_and(|base| base.id != p.column.id)
                {
                    return Err("Ambiguous ORDER BY");
                }
                p.column
            } else {
                self.column(&term.expr)?
            };
            if column.kind != Kind::Int
                || keys.iter().any(|key| key.column.id == column.id)
                || term.with_fill.is_some()
                || term.options.nulls_first.is_some()
            {
                return Err(UNSUPPORTED);
            }
            let descending = match term.options.sort {
                None | Some(OrderBySort::Asc) => false,
                Some(OrderBySort::Desc) => true,
                _ => return Err(UNSUPPORTED),
            };
            keys.push(OrderKey { column, descending });
        }
        Ok(keys)
    }

    fn operand(&self, expr: &Expr, binds: &mut Bindings<'_>) -> Result<Integer<'a>> {
        match expr {
            Expr::Identifier(id) if id.value.starts_with('@') => {
                binds.value(expr).map(Integer::Bind)
            }
            Expr::Identifier(_) | Expr::CompoundIdentifier(_) => {
                let column = self.column(expr)?;
                if column.kind != Kind::Int {
                    return Err(UNSUPPORTED);
                }
                Ok(Integer::Column(column))
            }
            _ => binds.value(expr).map(Integer::Bind),
        }
    }

    fn filter(
        &self,
        expr: &Expr,
        binds: &mut Bindings<'_>,
        out: &mut Vec<Predicate<'a>>,
    ) -> Result<()> {
        match expr {
            Expr::Nested(expr) => self.filter(expr, binds, out),
            Expr::BinaryOp {
                left,
                op: BinaryOperator::And,
                right,
            } => {
                self.filter(left, binds, out)?;
                self.filter(right, binds, out)
            }
            Expr::IsNull(arg) | Expr::IsNotNull(arg) => {
                let column = self.column(arg)?;
                if column.kind == Kind::NVarChar {
                    return Err(UNSUPPORTED);
                }
                out.push(Predicate::Null {
                    column,
                    negated: matches!(expr, Expr::IsNotNull(_)),
                });
                Ok(())
            }
            Expr::BinaryOp { left, op, right } => {
                let op = match op {
                    BinaryOperator::Eq => Comparison::Eq,
                    BinaryOperator::NotEq => Comparison::Ne,
                    BinaryOperator::Gt => Comparison::Gt,
                    BinaryOperator::GtEq => Comparison::Ge,
                    BinaryOperator::Lt => Comparison::Lt,
                    BinaryOperator::LtEq => Comparison::Le,
                    _ => return Err(UNSUPPORTED),
                };
                out.push(Predicate::Compare(
                    self.operand(left, binds)?,
                    op,
                    self.operand(right, binds)?,
                ));
                Ok(())
            }
            _ => Err(UNSUPPORTED),
        }
    }
}

struct Bindings<'a> {
    inputs: &'a [(String, Option<i32>)],
    slots: [Option<IntSlot>; MAX_PARAMS],
    values: Vec<Option<i32>>,
}

impl<'a> Bindings<'a> {
    fn new(inputs: &'a [(String, Option<i32>)]) -> Self {
        Self {
            inputs,
            slots: [None; MAX_PARAMS],
            values: Vec::with_capacity(inputs.len()),
        }
    }

    fn finish(self) -> Result<Vec<Option<i32>>> {
        // Counting values is insufficient: literals consume slots too.
        if self.slots[..self.inputs.len()].iter().any(Option::is_none) {
            return Err(INVALID_PARAM);
        }
        Ok(self.values)
    }

    fn push(&mut self, value: Option<i32>) -> Result<IntSlot> {
        if self.values.len() == MAX_PARAMS {
            return Err(INVALID_PARAM);
        }
        self.values.push(value);
        Ok(IntSlot(self.values.len()))
    }

    fn named(&mut self, name: &str) -> Result<IntSlot> {
        let ident = name.strip_prefix('@').ok_or(INVALID_PARAM)?;
        if name.len() > 128
            || ident.is_empty()
            || ident.as_bytes()[0].is_ascii_digit()
            || !ident
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(INVALID_PARAM);
        }
        let index = self
            .inputs
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(name))
            .ok_or(INVALID_PARAM)?;
        if let Some(slot) = self.slots[index] {
            return Ok(slot);
        }
        let slot = self.push(self.inputs[index].1)?;
        self.slots[index] = Some(slot);
        Ok(slot)
    }

    fn value(&mut self, expr: &Expr) -> Result<IntSlot> {
        match expr {
            Expr::Identifier(id) if id.quote_style.is_none() => self.named(&id.value),
            Expr::Value(v) if let Value::Placeholder(name) = &v.value => self.named(name),
            Expr::UnaryOp {
                op: UnaryOperator::Minus,
                expr,
            } => self.push(Some(-integer(expr)?)),
            _ => self.push(Some(integer(expr)?)),
        }
    }

    fn checked(&self, slot: IntSlot, min: i32, max: i32) -> Result<IntSlot> {
        match self.values[slot.0 - 1] {
            Some(n) if (min..=max).contains(&n) => Ok(slot),
            _ => Err(INVALID_PARAM),
        }
    }

    fn top(&mut self, top: &Top) -> Result<IntSlot> {
        let Top {
            with_ties: false,
            percent: false,
            quantity: Some(quantity),
        } = top
        else {
            return Err(UNSUPPORTED);
        };
        let slot = match quantity {
            TopQuantity::Constant(n) => {
                self.push(Some(i32::try_from(*n).map_err(|_| UNSUPPORTED)?))?
            }
            TopQuantity::Expr(expr) => self.value(expr)?,
        };
        self.checked(slot, 0, MAX_PAGE_SIZE)
    }

    fn page(
        &mut self,
        top: Option<IntSlot>,
        limit: Option<&LimitClause>,
        fetch: Option<&Fetch>,
    ) -> Result<Option<Page>> {
        match (top, limit, fetch) {
            (None, None, None) => Ok(None),
            (Some(take), None, None) => Ok(Some(Page { take, skip: None })),
            (
                None,
                Some(LimitClause::LimitOffset {
                    limit: None,
                    offset:
                        Some(Offset {
                            value,
                            rows: OffsetRows::Row | OffsetRows::Rows,
                        }),
                    limit_by,
                }),
                Some(Fetch {
                    with_ties: false,
                    percent: false,
                    quantity: Some(quantity),
                }),
            ) if limit_by.is_empty() => {
                let skip = self.value(value)?;
                let take = self.value(quantity)?;
                Ok(Some(Page {
                    take: self.checked(take, 1, MAX_PAGE_SIZE)?,
                    skip: Some(self.checked(skip, 0, i32::MAX)?),
                }))
            }
            _ => Err(UNSUPPORTED),
        }
    }
}
