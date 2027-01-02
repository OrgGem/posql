//! Cardinality is a property of a checked source, never of fixture contents.
use super::{
    Budget, CatalogSnapshot, Expr, Query, Read, Resolver, Select, Sources, Table, projection,
};
use crate::{Result, UNSUPPORTED, integer, simple_select};
use posql_core::{BindValue, Column, Kind, ReadCmp, ReadOp, ReadProof, RelationPlan};
use sqlparser::ast::{CastKind, DataType, SelectItem, TopQuantity};

/// SELECT CASE WHEN EXISTS (SELECT 1 ... ) THEN CAST(1 AS bit) ELSE CAST(0 AS bit) END.
/// Preserve the actual child table as the lock/authorization root.
pub(super) fn exists<'a>(
    catalog: &'a CatalogSnapshot,
    outer: &Query,
    params: &[(String, BindValue)],
) -> Result<Read<'a>> {
    let root = simple_select(outer)?;
    if root.selection.is_some()
        || root.top.is_some()
        || outer.order_by.is_some()
        || !root.from.is_empty()
    {
        return Err(UNSUPPORTED);
    }
    let [item] = root.projection.as_slice() else {
        return Err(UNSUPPORTED);
    };
    let (expr, alias) = projection(item)?;
    let Expr::Case {
        operand: None,
        conditions,
        else_result: Some(no),
        ..
    } = expr
    else {
        return Err(UNSUPPORTED);
    };
    let [arm] = conditions.as_slice() else {
        return Err(UNSUPPORTED);
    };
    let Expr::Exists {
        subquery,
        negated: false,
    } = &arm.condition
    else {
        return Err(UNSUPPORTED);
    };
    let child = simple_select(subquery)?;
    if subquery.order_by.is_some() || child.top.is_some() {
        return Err(UNSUPPORTED);
    }
    let [SelectItem::UnnamedExpr(one)] = child.projection.as_slice() else {
        return Err(UNSUPPORTED);
    };
    if integer(one)? != 1 || !bit_cast(&arm.result, 1) || !bit_cast(no, 0) {
        return Err(UNSUPPORTED);
    }
    let sources = Sources::parse(catalog, &child.from, 0)?;
    if !sources.joins.is_empty() {
        return Err(UNSUPPORTED);
    }
    let mut resolver = Resolver::new(sources.scope(), params);
    charge(&mut resolver.binds.budget)?;
    let one = resolver.binds.push(BindValue::Int(Some(1)))?.0;
    if let Some(expr) = &child.selection {
        resolver.proof.filter = Some(resolver.condition(expr, 3, true)?);
    }
    let yes = resolver.binds.push(BindValue::Int(Some(1)))?.0;
    let no = resolver.binds.push(BindValue::Int(Some(0)))?.0;
    let output = resolver.push(ReadOp::Exists { one, yes, no }, Kind::Bit, false);
    resolver.proof.outputs.push(output);
    let table = sources.list[0].table;
    Ok(Read {
        tables: vec![table],
        relation: RelationPlan {
            expression_read: false,
            collection_read: false,
            tables: vec![table.id],
            joins: Vec::new(),
            set: None,
            grouped: false,
            distinct: false,
        },
        proof: resolver.proof,
        columns: vec![Column {
            name: alias.unwrap_or("").to_owned(),
            kind: Kind::Bit,
            nullable: false,
        }],
        params: resolver.binds.finish()?,
        page: None,
    })
}

fn bit_cast(expr: &Expr, n: i32) -> bool {
    matches!(expr,Expr::Cast{kind:CastKind::Cast,expr,data_type:DataType::Bit(None),format:None} if integer(expr)==Ok(n))
}

pub(super) fn charge(budget: &mut Budget) -> Result<()> {
    // CASE, EXISTS, child constant, then two CASTs with their constants.
    for depth in [1, 2, 3, 2, 3, 2, 3] {
        budget.charge(depth)?;
    }
    Ok(())
}

/// TOP(2) without ORDER BY is harmless only for a direct projection over a
/// single table whose entire PK is fixed. PostgreSQL rechecks the same proof.
pub(super) fn verify(
    proof: &ReadProof,
    select: &Select,
    params: &[BindValue],
    tables: &[&Table],
) -> Result<()> {
    let [table] = tables else {
        return Err(UNSUPPORTED);
    };
    let literal_two = match select.top.as_ref().and_then(|t| t.quantity.as_ref()) {
        Some(TopQuantity::Constant(2)) => true,
        Some(TopQuantity::Expr(expr)) => integer(expr) == Ok(2),
        _ => false,
    };
    if !literal_two
        || proof
            .outputs
            .iter()
            .any(|&id| !matches!(proof.nodes[id].op, ReadOp::Field(_)))
    {
        return Err(UNSUPPORTED);
    }
    let mut missing = table.primary_key.clone();
    let mut pending = vec![proof.filter.ok_or(UNSUPPORTED)?];
    while let Some(id) = pending.pop() {
        match proof.nodes[id].op {
            ReadOp::And(left, right) => pending.extend([left, right]),
            ReadOp::Compare(ReadCmp::Eq, left, right) => {
                let ((ReadOp::Field((0, key)), ReadOp::Slot(slot) | ReadOp::Literal(slot))
                | (ReadOp::Slot(slot) | ReadOp::Literal(slot), ReadOp::Field((0, key)))) =
                    (&proof.nodes[left].op, &proof.nodes[right].op)
                else {
                    return Err(UNSUPPORTED);
                };
                if *slot <= 1 || !matches!(params[*slot - 1], BindValue::Int(Some(_))) {
                    return Err(UNSUPPORTED);
                }
                if table.primary_key.contains(key) {
                    let i = missing.iter().position(|v| v == key).ok_or(UNSUPPORTED)?;
                    missing.swap_remove(i);
                }
            }
            _ => return Err(UNSUPPORTED),
        }
    }
    if !missing.is_empty() || table.primary_key.is_empty() {
        return Err(UNSUPPORTED);
    }
    Ok(())
}
