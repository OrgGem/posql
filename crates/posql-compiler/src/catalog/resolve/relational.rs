//! Format 4 relational planning. Resolve every client identifier to a field
//! and every literal to a typed position before the PostgreSQL emission pass.
mod sources;

use super::{Bindings, Relation, identifier, typed::ExprScope};
use crate::catalog::{
    Budget, FieldRef,
    expr::{Condition, Inputs, Scalar},
};
use crate::{Result, UNSUPPORTED};
use posql_catalog::{CatalogSnapshot, Table};
use posql_core::{
    BindValue, CATALOG_MAPPING_VERSION, CatalogPlan, Column, JoinKind, Kind, MAX_ROWS,
    OutputOrigin, QueryPlan, RelationJoin, RelationPlan, Source,
};
use sources::{Sources, Visible};
use sqlparser::ast::{Expr, OrderBy, OrderByKind, OrderBySort, Query, Select, SelectItem, SetExpr};
use std::fmt::Write;

pub(in crate::catalog) fn applies(query: &Query) -> bool {
    matches!(query.body.as_ref(), SetExpr::Select(s) if s.from.iter().any(|t| !t.joins.is_empty()))
}

pub(in crate::catalog) fn compile(
    catalog: &CatalogSnapshot,
    query: &Query,
    params: &[(String, BindValue)],
) -> Result<QueryPlan> {
    let select = crate::simple_select(query)?;
    let mut binds = Bindings::new(params, true);
    let plan = BoundSelect::resolve(catalog, select, query.order_by.as_ref(), &mut binds)?;
    let params = binds.finish()?;
    plan.emit(catalog, params)
}

enum Value<'a> {
    Field(FieldRef<'a>),
    Scalar(Scalar<'a>),
}

struct Item<'a> {
    column: Column,
    value: Value<'a>,
}

impl<'a> Item<'a> {
    fn resolve(
        scope: &Visible<'_, 'a, '_>,
        item: &SelectItem,
        binds: &mut Bindings<'_>,
    ) -> Result<Self> {
        let (expr, alias) = match item {
            SelectItem::UnnamedExpr(expr) => (expr, None),
            SelectItem::ExprWithAlias { expr, alias } => (expr, Some(identifier(alias)?)),
            _ => return Err(UNSUPPORTED),
        };
        if matches!(expr, Expr::Identifier(_) | Expr::CompoundIdentifier(_)) {
            let field = scope.field(expr)?;
            binds.budget.charge(1)?;
            Ok(Self {
                column: Column {
                    name: alias.unwrap_or(&field.column.name).to_owned(),
                    kind: field.column.kind,
                    nullable: field.column.nullable || scope.extended(field.occurrence),
                },
                value: Value::Field(field),
            })
        } else {
            let scalar = scope.scalar(expr, binds, 1)?;
            Ok(Self {
                column: Column {
                    name: alias.ok_or(UNSUPPORTED)?.to_owned(),
                    kind: scalar.kind,
                    nullable: scalar.nullable,
                },
                value: Value::Scalar(scalar),
            })
        }
    }
}

#[derive(Clone, Copy)]
enum SortBy<'a> {
    Field(FieldRef<'a>),
    Projection(usize),
}

struct Sort<'a> {
    key: SortBy<'a>,
    descending: bool,
    nullable: bool,
}

fn orderable(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::TinyInt
            | Kind::SmallInt
            | Kind::Int
            | Kind::BigInt
            | Kind::Decimal { .. }
            | Kind::Bit
            | Kind::Date
            | Kind::DateTime2(_)
    )
}

fn resolve_order<'a>(
    order: Option<&OrderBy>,
    scope: &Visible<'_, 'a, '_>,
    items: &[Item<'a>],
    binds: &mut Bindings<'_>,
) -> Result<Vec<Sort<'a>>> {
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
    if !(1..=8).contains(&terms.len()) {
        return Err(UNSUPPORTED);
    }
    let mut keys: Vec<Sort> = Vec::with_capacity(terms.len());
    for term in terms {
        binds.budget.charge(1)?;
        if term.with_fill.is_some() || term.options.nulls_first.is_some() {
            return Err(UNSUPPORTED);
        }
        let descending = match term.options.sort {
            None | Some(OrderBySort::Asc) => false,
            Some(OrderBySort::Desc) => true,
            _ => return Err(UNSUPPORTED),
        };
        let mut alias = None;
        if let Expr::Identifier(id) = &term.expr {
            let label = identifier(id)?;
            if let Some((i, item)) = items
                .iter()
                .enumerate()
                .find(|(_, p)| p.column.name.eq_ignore_ascii_case(label))
            {
                // A conflicting source name would make this ambiguous. Prefer
                // explicit source qualification for that case.
                if scope.list.iter().any(|r| r.table.column(label).is_some()) {
                    let field = scope.field(&term.expr)?;
                    if !matches!(item.value,Value::Field(col) if field.id() == col.id()) {
                        return Err("Ambiguous ORDER BY");
                    }
                }
                alias = Some((i, item));
            }
        }
        let (key, kind, nullable) = match alias {
            Some((i, item)) if !matches!(item.value, Value::Field(_)) => (
                SortBy::Projection(i),
                item.column.kind,
                item.column.nullable,
            ),
            _ => {
                let field = if let Some((
                    _,
                    Item {
                        value: Value::Field(f),
                        ..
                    },
                )) = alias
                {
                    *f
                } else {
                    scope.field(&term.expr)?
                };
                (
                    SortBy::Field(field),
                    field.column.kind,
                    field.column.nullable || scope.extended(field.occurrence),
                )
            }
        };
        if !orderable(kind)
            || keys.iter().any(|k| match (k.key, key) {
                (SortBy::Field(a), SortBy::Field(b)) => a.id() == b.id(),
                (SortBy::Projection(a), SortBy::Projection(b)) => a == b,
                _ => false,
            })
        {
            return Err(UNSUPPORTED);
        }
        keys.push(Sort {
            key,
            descending,
            nullable,
        });
    }
    Ok(keys)
}

struct BoundSelect<'a> {
    tables: Vec<&'a Table>,
    items: Vec<Item<'a>>,
    joins: Vec<(RelationJoin, Condition<'a>)>,
    filter: Option<Condition<'a>>,
    order: Vec<Sort<'a>>,
}

impl<'a> BoundSelect<'a> {
    fn resolve(
        catalog: &'a CatalogSnapshot,
        select: &Select,
        order: Option<&OrderBy>,
        binds: &mut Bindings<'_>,
    ) -> Result<Self> {
        if select.top.is_some() {
            return Err(UNSUPPORTED);
        }
        let sources = Sources::parse(catalog, &select.from, 0)?;
        let scope = sources.scope();
        let mut items: Vec<Item> = Vec::with_capacity(select.projection.len());
        for expr in &select.projection {
            let item = Item::resolve(&scope, expr, binds)?;
            if items
                .iter()
                .any(|i| i.column.name.eq_ignore_ascii_case(&item.column.name))
            {
                return Err("Ambiguous output label");
            }
            items.push(item);
        }
        let joins = sources.bind(catalog, binds)?;
        let filter = select
            .selection
            .as_ref()
            .map(|e| scope.condition(e, binds, 1))
            .transpose()?;
        let order = resolve_order(order, &scope, &items, binds)?;
        let tables = sources.list.iter().map(|r| r.table).collect();
        Ok(Self {
            tables,
            items,
            joins,
            filter,
            order,
        })
    }

    fn emit(self, catalog: &CatalogSnapshot, params: Vec<BindValue>) -> Result<QueryPlan> {
        let relation = RelationPlan {
            tables: self.tables.iter().map(|t| t.id).collect(),
            joins: self.joins.iter().map(|(edge, _)| *edge).collect(),
            set: None,
            grouped: false,
            distinct: false,
        };
        let mut out = Emitter::default();
        out.sql.push_str("SELECT ");
        for (i, item) in self.items.iter().enumerate() {
            if i > 0 {
                out.sql.push_str(", ");
            }
            let origin = match &item.value {
                Value::Field(field) => {
                    out.budget.charge(1)?;
                    field.emit(&mut out.sql, &mut out.inputs);
                    OutputOrigin::Mapped {
                        occurrence: field.occurrence,
                        column_id: field.column.id,
                    }
                }
                Value::Scalar(expr) => {
                    expr.computed(&mut out.sql, &mut out.inputs, &mut out.budget)?
                }
            };
            write!(out.sql, r#" AS "v{i}""#).unwrap();
            out.outputs.push(origin);
            out.columns.push(item.column.clone());
        }
        write!(out.sql, " FROM ONLY {} AS t0", self.tables[0].quoted()).unwrap();
        for (i, (edge, on)) in self.joins.iter().enumerate() {
            let join = match edge.kind {
                JoinKind::Inner => "INNER",
                JoinKind::Left => "LEFT",
                JoinKind::Right => "RIGHT",
                JoinKind::Full => "FULL",
            };
            let index = i + 1;
            write!(
                out.sql,
                " {join} JOIN ONLY {} AS t{index} ON ",
                self.tables[index].quoted()
            )
            .unwrap();
            on.emit(&mut out.sql, &mut out.inputs, &mut out.budget, 1)?;
        }
        out.filter(self.filter.as_ref())?;
        out.order(&self.order)?;
        out.finish(catalog, relation, params)
    }
}

#[derive(Default)]
struct Emitter {
    sql: String,
    inputs: Inputs,
    budget: Budget,
    columns: Vec<Column>,
    outputs: Vec<OutputOrigin>,
}

impl Emitter {
    fn filter(&mut self, filter: Option<&Condition<'_>>) -> Result<()> {
        if let Some(filter) = filter {
            self.sql.push_str(" WHERE ");
            filter.emit(&mut self.sql, &mut self.inputs, &mut self.budget, 1)?;
        }
        Ok(())
    }

    fn order(&mut self, order: &[Sort<'_>]) -> Result<()> {
        for (i, key) in order.iter().enumerate() {
            self.budget.charge(1)?;
            self.sql.push_str(if i == 0 { " ORDER BY " } else { ", " });
            match key.key {
                SortBy::Field(field) => field.emit(&mut self.sql, &mut self.inputs),
                SortBy::Projection(i) => write!(self.sql, r#""v{i}""#).unwrap(),
            }
            self.sql
                .push_str(if key.descending { " DESC" } else { " ASC" });
            if key.nullable {
                self.sql.push_str(if key.descending {
                    " NULLS LAST"
                } else {
                    " NULLS FIRST"
                });
            }
        }
        Ok(())
    }

    fn finish(
        mut self,
        catalog: &CatalogSnapshot,
        relation: RelationPlan,
        params: Vec<BindValue>,
    ) -> Result<QueryPlan> {
        if !relation.valid_shape() {
            return Err(UNSUPPORTED);
        }
        write!(self.sql, " LIMIT {}", MAX_ROWS + 1).unwrap();
        Ok(QueryPlan {
            source: Source::Catalog {
                table_id: relation.tables[0],
                digest: catalog.digest(),
            },
            mapping_version: CATALOG_MAPPING_VERSION,
            sql: self.sql,
            columns: self.columns,
            params: Vec::new(),
            catalog: Some(Box::new(CatalogPlan {
                epoch: catalog.epoch(),
                dependencies: self.inputs.columns,
                join: None,
                relation: Some(relation),
                params,
                outputs: self.outputs,
            })),
        })
    }
}
