//! A scalar in the format 8 path has one physical input and one mandatory
//! FK to its direct parent. Siblings never share names or occurrences.
use super::*;
use sqlparser::ast::{FunctionArg, FunctionArgExpr, TopQuantity};

impl Resolver<'_, '_> {
    pub(super) fn scalar(
        &mut self,
        query: &Query,
        parent: &Scope<'_>,
        alias: &str,
    ) -> Result<BlockOutput> {
        let select = select_shape(query)?;
        let [TableWithJoins { relation, joins }] = select.from.as_slice() else {
            return Err(UNSUPPORTED);
        };
        let [item] = select.projection.as_slice() else {
            return Err(UNSUPPORTED);
        };
        if self.children.len() == 2
            || !joins.is_empty()
            || query.limit_clause.is_some()
            || query.fetch.is_some()
        {
            return Err(UNSUPPORTED);
        }
        let scope = Scope::new(self.base(relation)?);
        let input = &scope.inputs[0];
        if input.conflicts(&parent.inputs[0]) {
            return Err(UNSUPPORTED);
        }
        if let Some(top) = &select.top {
            let literal_one = match &top.quantity {
                Some(TopQuantity::Constant(1)) => true,
                Some(TopQuantity::Expr(expr)) => crate::integer(expr) == Ok(1),
                _ => false,
            };
            if !literal_one {
                return Err(UNSUPPORTED);
            }
        }
        let top = paging::begin(self.catalog, query, select, &mut self.binds)?;
        self.binds.budget.charge(2)?;
        let (expr, label) = relational::projection(item)?;
        let output = if top.is_some() {
            let Field {
                key, mut column, ..
            } = scope.field(expr)?;
            if column.kind != Kind::Int {
                return Err(UNSUPPORTED);
            }
            if let Some(label) = label {
                column.name = label.to_owned();
            }
            BlockOutput {
                column,
                value: BlockValue::Field(key),
            }
        } else {
            let [FunctionArg::Unnamed(FunctionArgExpr::Wildcard)] = crate::function(expr, "COUNT")?
            else {
                return Err(UNSUPPORTED);
            };
            BlockOutput {
                column: Column {
                    name: label.unwrap_or_default().to_owned(),
                    kind: Kind::Int,
                    nullable: true,
                },
                value: BlockValue::CountStar,
            }
        };
        let mut predicates = Vec::new();
        let filter = select.selection.as_ref().ok_or(UNSUPPORTED)?;
        let edge = predicates::resolve(
            &scope,
            Some(parent),
            filter,
            &mut self.binds,
            &mut predicates,
            2,
        )?
        .ok_or(UNSUPPORTED)?;
        let from = [input.table.id, edge.from.1];
        let to = [parent.inputs[0].table.id, edge.to.1];
        if !self.catalog.joins().contains(&(from, to)) {
            return Err(UNSUPPORTED);
        }
        let order = scope.order(query, std::slice::from_ref(&output), &mut self.binds)?;
        let role = if top.is_some() {
            let fields = order
                .iter()
                .map(|o| scope.base(o.field))
                .collect::<Result<Vec<_>>>()?;
            if fields.is_empty() || !input.covers_pk(&fields, Some(edge.from)) {
                return Err(UNSUPPORTED);
            }
            BlockRole::First(edge)
        } else if order.is_empty() {
            BlockRole::Count(edge)
        } else {
            return Err(UNSUPPORTED);
        };
        self.children.push(SelectBlock {
            role,
            sources: vec![input.source],
            outputs: vec![output],
            joins: Vec::new(),
            predicates,
            order,
            bounds: paging::bounds(query, top, &mut self.binds)?,
        });
        // The scalar result can be NULL for an empty input even if its
        // projected field is a physical NOT NULL primary key.
        Ok(BlockOutput {
            column: Column {
                name: alias.to_owned(),
                kind: Kind::Int,
                nullable: true,
            },
            value: BlockValue::Scalar(self.children.len() as u8),
        })
    }
}
