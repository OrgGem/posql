//! RPC-97. Only the sequential synthetic lab enables this module. Compare
//! values before compilation and after lowering. No names, SQL or values
//! from the request or the lab oracle are written to the event sink.
use crate::PROFILE;
use posql_core::{BindValue, CatalogPlan, Kind, PageBounds, QueryPlan, ReadOp, Value, emit_event};
use posql_tds::Request;
use serde_json::{Value as Json, json};
use std::sync::{
    LazyLock,
    atomic::{AtomicUsize, Ordering},
};

pub struct Observation {
    index: usize,
    expected: &'static Json,
}

pub fn before_compile(
    id: u64,
    request: u64,
    nocount: bool,
    query: &Request<BindValue>,
) -> Option<Observation> {
    static EXPECTED: LazyLock<Option<Vec<Json>>> = LazyLock::new(|| {
        let input = std::env::var("POSQL_LAB_ORM").ok()?;
        serde_json::from_str(&input).ok()
    });
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    if !*PROFILE {
        return None;
    }
    let rows = EXPECTED.as_ref()?;
    let index = NEXT.fetch_add(1, Ordering::Relaxed);
    let expected = rows.get(index)?;
    let matched = matches_wire(query, expected);
    emit_event(format_args!(
        "session={id} request={request} profile=orm_wire index={index} rpc={} nocount={nocount} matched={matched}",
        query.rpc
    ));
    Some(Observation { index, expected })
}

impl Observation {
    pub fn after_compile(self, plan: Option<&QueryPlan>) {
        let Self { index, expected } = self;
        let compiled = plan.is_some();
        // A refused query still emits a pair of events. The external oracle
        // checks its status against the actual driver result and the v6 matrix.
        let matched = plan.is_none_or(|plan| {
            plan.catalog
                .as_deref()
                .is_some_and(|spec| matches_pg(spec, expected))
        });
        emit_event(format_args!(
            "profile=orm_plan index={index} compiled={compiled} matched={matched}"
        ));
    }
}

fn same(value: &BindValue, expected: &Json) -> bool {
    // Wire type, including declared length/scale, is part of the comparison.
    match value {
        BindValue::Int(Some(n)) => expected.as_i64() == Some(i64::from(*n)),
        BindValue::NVarChar {
            units: 50,
            value: Some(s),
        } => expected.as_str() == Some(s),
        BindValue::Typed(typed)
            if typed.kind()
                == (Kind::Decimal {
                    precision: 12,
                    scale: 2,
                }) =>
        {
            matches!(typed.value(), Value::Decimal(n)
                if expected["cents"].as_i64().map(i128::from) == Some(*n))
        }
        _ => false,
    }
}

fn matches_wire(query: &Request<BindValue>, expected: &Json) -> bool {
    expected["rpc"].as_bool() == Some(query.rpc)
        && expected
            .get("sql")
            .is_none_or(|text| text.as_str() == Some(query.sql.as_str()))
        && expected["wire"].as_array().is_some_and(|args| {
            args.len() == query.params.len()
                && query.params.iter().zip(args).all(|((name, value), arg)| {
                    arg[0].as_str() == Some(name) && same(value, &arg[1])
                })
        })
}

fn matches_pg(plan: &CatalogPlan, expected: &Json) -> bool {
    let Some(slots) = expected["pg"].as_array() else {
        return false;
    };
    if slots.len() != plan.params.len()
        || !plan
            .params
            .iter()
            .zip(slots)
            .all(|(value, arg)| same(value, arg))
    {
        return false;
    }
    // Preserve the use of a slot, not just its value. In particular, one
    // slot can stand for both skip and take, or equal binds can be distinct.
    let mut roles = Vec::new();
    if let Some(read) = &plan.read {
        for node in &read.nodes {
            match node.op {
                ReadOp::Prefix(_, slot) => roles.push(json!(["prefix", slot])),
                ReadOp::CountIf(_, slot) => roles.push(json!(["count", slot])),
                ReadOp::Exists { one, yes, no } => roles.push(json!(["exists", one, yes, no])),
                _ => {}
            }
        }
    }
    if let Some(page) = &plan.page {
        roles.push(match page.bounds {
            PageBounds::Top { take } => json!(["top", take]),
            PageBounds::OffsetFetch { skip, take } => json!(["page", skip, take]),
        });
    }
    expected["roles"].as_array() == Some(&roles)
}

#[test]
fn compares_all_wire_names_types_lengths_and_values_without_coercion() {
    let expected =
        json!({"rpc":true, "sql":"test", "wire":[["@a",0],["@b",0],["@c",""],["@d",{"cents":1}]]});
    let mut query = Request {
        rpc: true,
        sql: "test".into(),
        params: vec![
            ("@a".into(), BindValue::Int(Some(0))),
            ("@b".into(), BindValue::Int(Some(0))),
            (
                "@c".into(),
                BindValue::new(Kind::NVarCharN(50), Value::Text(String::new())).unwrap(),
            ),
            (
                "@d".into(),
                BindValue::new(
                    Kind::Decimal {
                        precision: 12,
                        scale: 2,
                    },
                    Value::Decimal(1),
                )
                .unwrap(),
            ),
        ],
    };
    assert!(matches_wire(&query, &expected));
    query.params.swap(0, 1);
    assert!(!matches_wire(&query, &expected));
    query.params.swap(0, 1);
    for kind in [Kind::NVarCharN(49), Kind::NVarCharN(51)] {
        query.params[2].1 = BindValue::new(kind, Value::Text(String::new())).unwrap();
        assert!(!matches_wire(&query, &expected));
    }
    assert!(!same(&BindValue::Int(None), &json!(0)));
    assert!(!same(&query.params[3].1, &json!({"cents":2})));
    assert!(!same(&query.params[3].1, &json!(1)));
}

#[test]
fn role_mismatch_fails_even_with_equal_bind_values() {
    let catalog =
        posql_catalog::CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v6.toml"))
            .unwrap();
    let plan = posql_compiler::compile_catalog_typed(
        &catalog,
        "SELECT c.Id FROM dbo.Customers c JOIN dbo.Orders o ON c.Id=o.CustomerId \
         ORDER BY c.Id,o.Id OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY",
        &[
            ("@take".into(), BindValue::Int(Some(3))),
            ("@skip".into(), BindValue::Int(Some(3))),
        ],
    )
    .unwrap()
    .catalog
    .unwrap();
    assert!(matches_pg(
        &plan,
        &json!({"pg":[3,3],"roles":[["page",1,2]]})
    ));
    assert!(!matches_pg(
        &plan,
        &json!({"pg":[3,3],"roles":[["page",2,1]]})
    ));
    assert!(!matches_pg(
        &plan,
        &json!({"pg":[3,3],"roles":[["page",1,1]]})
    ));
}
