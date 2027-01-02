//! Name resolution, expression typing and request-local bind values.
pub(super) mod blocks;
mod paging;
pub(super) mod relational;
pub(super) mod scoped;
mod typed;
use super::{
    Comparison, FieldRef, Integer, OrderKey, Output, Page, Predicate, Projection, ResolvedJoin,
    ResolvedPlan, Slot,
};
use crate::{INVALID_PARAM, MAX_PAGE_SIZE, MAX_PARAMS, Result, UNSUPPORTED, integer, select_shape};
use posql_catalog::{CatalogSnapshot, MappedColumn, Table};
use posql_core::{BindValue, Kind};
use sqlparser::ast::{
    BinaryOperator, Expr, Fetch, FunctionArg, FunctionArgExpr, Ident, JoinConstraint, JoinOperator,
    LimitClause, ObjectNamePart, Offset, OffsetRows, OrderBy, OrderByKind, OrderBySort, Query,
    SelectItem, TableAlias, TableFactor, TableWithJoins, Top, TopQuantity, UnaryOperator, Value,
};
use typed::ExprScope;

pub(super) fn resolve<'a>(
    catalog: &'a CatalogSnapshot,
    query: &Query,
    params: &[(String, BindValue)],
) -> Result<ResolvedPlan<'a>> {
    let select = select_shape(query)?;
    let (scope, join) = Scope::new(catalog, &select.from)?;
    let mut binds = Bindings::new(params, matches!(catalog.format(), 3..=10));
    // TOP is syntactically first, OFFSET/FETCH last. PG placeholder numbers
    // follow first use in T-SQL even when LIMIT precedes OFFSET in PG.
    let top = select.top.as_ref().map(|top| binds.top(top)).transpose()?;
    let typed_exprs = matches!(catalog.format(), 3..=10);
    let projection = scope.project(&select.projection, catalog.format(), &mut binds)?;
    let mut predicates = Vec::new();
    if let Some(expr) = &select.selection {
        if typed_exprs && join.is_none() {
            predicates.push(Predicate::Tree(Box::new(
                scope.condition(expr, &mut binds, 1)?,
            )));
        } else {
            scope.filter(expr, &mut binds, &mut predicates, 1)?;
        }
    }
    let order = scope.order(query.order_by.as_ref(), &projection)?;
    if matches!(catalog.format(), 4..=10) && order.len() > 8 {
        return Err(UNSUPPORTED);
    }
    let page = binds.page(top, query.limit_clause.as_ref(), query.fetch.as_ref())?;
    if typed_exprs {
        binds
            .budget
            .clauses(order.len(), page.as_ref(), join.is_some())?;
    }
    if (join.is_some() && page.is_some())
        || (projection
            .iter()
            .any(|p| matches!(p.output, Output::CountStar))
            && (page.is_some() || !order.is_empty()))
    {
        return Err(UNSUPPORTED);
    }
    if page.is_some()
        && !scope
            .primary
            .table
            .primary_key
            .iter()
            .all(|id| order.iter().any(|key| key.column.id == *id))
    {
        return Err("Paging requires ORDER BY including the complete primary key");
    }
    Ok(ResolvedPlan {
        table: scope.primary.table,
        typed_exprs,
        epoch: (catalog.format() >= 2).then(|| catalog.epoch()),
        join,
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

struct Relation<'a, 'q> {
    table: &'a Table,
    alias: Option<&'q str>,
}

impl<'a, 'q> Relation<'a, 'q> {
    fn parse(catalog: &'a CatalogSnapshot, relation: &'q TableFactor) -> Result<Self> {
        let (name, alias) = Self::parts(relation)?;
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
        Ok(Self { table, alias })
    }

    fn parts(
        relation: &'q TableFactor,
    ) -> Result<(&'q sqlparser::ast::ObjectName, Option<&'q str>)> {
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
        if !with_hints.is_empty() || !partitions.is_empty() || !index_directives.is_empty() {
            return Err(UNSUPPORTED);
        }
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
        Ok((name, alias))
    }

    fn qualifier(&self) -> &str {
        self.alias.unwrap_or(&self.table.logical[1])
    }
}

struct Scope<'a, 'q> {
    primary: Relation<'a, 'q>,
    joined: Option<Relation<'a, 'q>>,
}

impl<'a, 'q> Scope<'a, 'q> {
    fn new(
        catalog: &'a CatalogSnapshot,
        from: &'q [TableWithJoins],
    ) -> Result<(Self, Option<ResolvedJoin<'a>>)> {
        let [TableWithJoins { relation, joins }] = from else {
            return Err(UNSUPPORTED);
        };
        let primary = Relation::parse(catalog, relation)?;
        let join = match joins.as_slice() {
            [] => {
                return Ok((
                    Self {
                        primary,
                        joined: None,
                    },
                    None,
                ));
            }
            [join] if !join.global && catalog.format() >= 2 => join,
            _ => return Err(UNSUPPORTED),
        };
        let joined = Relation::parse(catalog, &join.relation)?;
        if primary.table.id == joined.table.id
            || primary.alias.is_none()
            || joined.alias.is_none()
            || primary.qualifier().eq_ignore_ascii_case(joined.qualifier())
        {
            return Err(UNSUPPORTED);
        }
        let (left_join, constraint) = match &join.join_operator {
            JoinOperator::Inner(c) => (false, c),
            JoinOperator::Left(c) | JoinOperator::LeftOuter(c) => (true, c),
            _ => return Err(UNSUPPORTED),
        };
        let JoinConstraint::On(Expr::BinaryOp {
            left,
            op: BinaryOperator::Eq,
            right,
        }) = constraint
        else {
            return Err(UNSUPPORTED);
        };
        let right_table = joined.table;
        let scope = Self {
            primary,
            joined: Some(joined),
        };
        let lhs = scope.column(left)?;
        let rhs = scope.column(right)?;
        let (from, to) = match (lhs.occurrence, rhs.occurrence) {
            (0, 1) => (lhs.column, rhs.column),
            (1, 0) => (rhs.column, lhs.column),
            _ => return Err(UNSUPPORTED),
        };
        let pair = ([scope.primary.table.id, from.id], [right_table.id, to.id]);
        if !catalog.joins().contains(&pair) {
            return Err(UNSUPPORTED);
        }
        Ok((
            scope,
            Some(ResolvedJoin {
                right: right_table,
                from,
                to,
                left: left_join,
            }),
        ))
    }

    // Resolve every reference, including non-projected columns in predicates
    // and sorting. An alias hides the original table name.
    fn column(&self, expr: &Expr) -> Result<FieldRef<'a>> {
        let (qualifier, name) = match expr {
            Expr::Identifier(id) => (None, identifier(id)?),
            Expr::CompoundIdentifier(ids) => match ids.as_slice() {
                [q, id] => (Some(identifier(q)?), identifier(id)?),
                [schema, table, id]
                    if self.primary.alias.is_none()
                        && identifier(schema)?
                            .eq_ignore_ascii_case(&self.primary.table.logical[0]) =>
                {
                    (Some(identifier(table)?), identifier(id)?)
                }
                _ => return Err(UNSUPPORTED),
            },
            _ => return Err(UNSUPPORTED),
        };
        let mut matches = self
            .relations()
            .filter(|(_, r)| qualifier.is_none_or(|q| q.eq_ignore_ascii_case(r.qualifier())))
            .filter_map(|(occurrence, r)| {
                r.table
                    .column(name)
                    .map(|column| FieldRef { occurrence, column })
            });
        let field = matches.next().ok_or(UNSUPPORTED)?;
        if matches.next().is_some() {
            return Err("Ambiguous column");
        }
        Ok(field)
    }

    fn relations(&self) -> impl Iterator<Item = (u8, &Relation<'a, 'q>)> {
        std::iter::once((0, &self.primary)).chain(self.joined.iter().map(|r| (1, r)))
    }

    // Filters and ORDER BY in this profile are restricted to the left input.
    fn left_column(&self, expr: &Expr) -> Result<&'a MappedColumn> {
        match self.column(expr)? {
            FieldRef {
                occurrence: 0,
                column,
            } => Ok(column),
            _ => Err(UNSUPPORTED),
        }
    }

    fn project(
        &self,
        items: &[SelectItem],
        format: u32,
        binds: &mut Bindings<'_>,
    ) -> Result<Vec<Projection<'a>>> {
        let mut columns: Vec<Projection<'_>> = Vec::with_capacity(items.len());
        for item in items {
            let (expr, alias) = match item {
                SelectItem::UnnamedExpr(expr) => (expr, None),
                SelectItem::ExprWithAlias { expr, alias } => (expr, Some(identifier(alias)?)),
                _ => return Err(UNSUPPORTED),
            };
            if format >= 2
                && items.len() == 1
                && self.joined.is_none()
                && let Ok([FunctionArg::Unnamed(FunctionArgExpr::Wildcard)]) =
                    crate::function(expr, "COUNT")
            {
                binds.budget.charge(1)?;
                return Ok(vec![Projection {
                    output: Output::CountStar,
                    label: alias.unwrap_or_default().to_owned(),
                }]);
            }
            let (output, name) =
                if matches!(expr, Expr::Identifier(_) | Expr::CompoundIdentifier(_)) {
                    let field = self.column(expr)?;
                    if self.joined.is_some()
                        && !matches!(field.column.kind, Kind::Int | Kind::NVarChar | Kind::Bit)
                    {
                        return Err(UNSUPPORTED);
                    }
                    binds.budget.charge(1)?;
                    (Output::Mapped(field), alias.unwrap_or(&field.column.name))
                } else if matches!(format, 3..=10) && self.joined.is_none() {
                    let name = alias.ok_or(UNSUPPORTED)?;
                    (Output::Computed(self.scalar(expr, binds, 1)?), name)
                } else {
                    return Err(UNSUPPORTED);
                };
            if columns.iter().any(|p| p.label.eq_ignore_ascii_case(name)) {
                return Err("Ambiguous output label");
            }
            columns.push(Projection {
                output,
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
                let Output::Mapped(FieldRef {
                    occurrence: 0,
                    column,
                }) = p.output
                else {
                    return Err(UNSUPPORTED);
                };
                let name = identifier(id)?;
                if self.relations().any(|(_, r)| {
                    r.table
                        .column(name)
                        .is_some_and(|base| base.id != column.id)
                }) {
                    return Err("Ambiguous ORDER BY");
                }
                column
            } else {
                self.left_column(&term.expr)?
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
                let column = self.left_column(expr)?;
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
        depth: usize,
    ) -> Result<()> {
        if binds.bounded {
            binds.budget.charge(depth)?;
        }
        match expr {
            Expr::Nested(expr) => self.filter(expr, binds, out, depth + 1),
            Expr::BinaryOp {
                left,
                op: BinaryOperator::And,
                right,
            } => {
                self.filter(left, binds, out, depth + 1)?;
                self.filter(right, binds, out, depth + 1)
            }
            Expr::IsNull(arg) | Expr::IsNotNull(arg) => {
                if binds.bounded {
                    binds.budget.charge(depth + 1)?;
                }
                let column = self.left_column(arg)?;
                if (column.kind == Kind::NVarChar && !column.text_equality)
                    || (self.joined.is_some() && column.kind != Kind::Int)
                {
                    return Err(UNSUPPORTED);
                }
                out.push(Predicate::Null {
                    column,
                    negated: matches!(expr, Expr::IsNotNull(_)),
                });
                Ok(())
            }
            Expr::BinaryOp { left, op, right } => {
                if binds.bounded {
                    binds.budget.charge(depth + 1)?;
                    binds.budget.charge(depth + 1)?;
                }
                let op = Comparison::parse(op)?;
                if matches!(op, Comparison::Eq) && self.joined.is_none() {
                    for (field, value) in [(left, right), (right, left)] {
                        if let Expr::Identifier(id) = value.as_ref()
                            && id.quote_style.is_none()
                            && id.value.starts_with('@')
                            && let Ok(column) = self.left_column(field)
                            && column.text_equality
                        {
                            let slot = binds.named(&id.value)?;
                            if !matches!(binds.values[slot.0 - 1], BindValue::NVarChar { .. }) {
                                return Err(INVALID_PARAM);
                            }
                            out.push(Predicate::TextEqual(column, slot));
                            return Ok(());
                        }
                    }
                }
                let lhs = self.operand(left, binds)?;
                let rhs = self.operand(right, binds)?;
                // Every JOIN comparison must reference a left-side int column.
                if self.joined.is_some()
                    && matches!((&lhs, &rhs), (Integer::Bind(_), Integer::Bind(_)))
                {
                    return Err(UNSUPPORTED);
                }
                out.push(Predicate::Compare(lhs, op, rhs));
                Ok(())
            }
            _ => Err(UNSUPPORTED),
        }
    }
}

impl Comparison {
    fn parse(op: &BinaryOperator) -> Result<Self> {
        Ok(match op {
            BinaryOperator::Eq => Self::Eq,
            BinaryOperator::NotEq => Self::Ne,
            BinaryOperator::Gt => Self::Gt,
            BinaryOperator::GtEq => Self::Ge,
            BinaryOperator::Lt => Self::Lt,
            BinaryOperator::LtEq => Self::Le,
            _ => return Err(UNSUPPORTED),
        })
    }
}

struct Bindings<'a> {
    bounded: bool,
    budget: super::Budget,
    references: usize,
    inputs: &'a [(String, BindValue)],
    slots: [Option<Slot>; MAX_PARAMS],
    values: Vec<BindValue>,
}

impl<'a> Bindings<'a> {
    fn new(inputs: &'a [(String, BindValue)], bounded: bool) -> Self {
        Self {
            bounded,
            budget: super::Budget::default(),
            references: 0,
            inputs,
            slots: [None; MAX_PARAMS],
            values: Vec::with_capacity(inputs.len()),
        }
    }

    fn finish(self) -> Result<Vec<BindValue>> {
        // Counting values is insufficient: literals consume slots too.
        if self.slots[..self.inputs.len()].iter().any(Option::is_none) {
            return Err(INVALID_PARAM);
        }
        Ok(self.values)
    }

    fn push(&mut self, value: BindValue) -> Result<Slot> {
        if self.values.len() == MAX_PARAMS {
            return Err(INVALID_PARAM);
        }
        self.values.push(value);
        Ok(Slot(self.values.len()))
    }

    fn named(&mut self, name: &str) -> Result<Slot> {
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
        let slot = self.push(self.inputs[index].1.clone())?;
        self.slots[index] = Some(slot);
        Ok(slot)
    }

    fn value(&mut self, expr: &Expr) -> Result<Slot> {
        let slot = match expr {
            Expr::Identifier(id) if id.quote_style.is_none() => self.named(&id.value),
            Expr::Value(v) if let Value::Placeholder(name) = &v.value => self.named(name),
            Expr::UnaryOp {
                op: UnaryOperator::Minus,
                expr,
            } => self.push(BindValue::Int(Some(-integer(expr)?))),
            _ => self.push(BindValue::Int(Some(integer(expr)?))),
        }?;
        if !matches!(self.values[slot.0 - 1], BindValue::Int(_)) {
            return Err(INVALID_PARAM);
        }
        Ok(slot)
    }

    fn checked(&self, slot: Slot, min: i32, max: i32) -> Result<Slot> {
        match self.values[slot.0 - 1] {
            BindValue::Int(Some(n)) if (min..=max).contains(&n) => Ok(slot),
            _ => Err(INVALID_PARAM),
        }
    }

    fn top(&mut self, top: &Top) -> Result<Slot> {
        let Top {
            with_ties: false,
            percent: false,
            quantity: Some(quantity),
        } = top
        else {
            return Err(UNSUPPORTED);
        };
        let slot = match quantity {
            TopQuantity::Constant(n) => self.push(BindValue::Int(Some(
                i32::try_from(*n).map_err(|_| UNSUPPORTED)?,
            )))?,
            TopQuantity::Expr(expr) => self.value(expr)?,
        };
        self.checked(slot, 0, MAX_PAGE_SIZE)
    }

    fn page(
        &mut self,
        top: Option<Slot>,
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
