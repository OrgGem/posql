//! PG-92, CACHE-92, COUNT-92. The Python fixture owner performs all DDL.
//! This session only has the reader's grants and uses the production adapter.
mod blocks;
mod expressions;
mod paging;
mod reads;
mod relational;
mod scoped;
mod typed;

use crate::{Backend, Session, pagination::execute};
use posql_catalog::CatalogSnapshot;
use posql_compiler::compile_catalog_typed as compile;
use posql_core::{
    BindValue, Kind, QueryPlan,
    Value::{self, Bit, Int, Null, Text},
};
use std::{env, fs, sync::Arc};
use tokio_postgres::{Config, error::SqlState};

const LAB: &str = include_str!("../../posql-catalog/src/lab-v2.toml");

async fn change(step: &'static str) {
    change_fixture("G92PG", step).await;
}

async fn change_fixture(prefix: &str, step: &'static str) {
    println!("{prefix} {step}");
    tokio::task::spawn_blocking(move || {
        let mut reply = String::new();
        std::io::stdin().read_line(&mut reply).unwrap();
        assert_eq!(reply.trim(), step);
    })
    .await
    .unwrap();
}

// Compare rows, not just hit counters. Inspect the named statement using the
// reader's own connection, before and after each change of binding or OID.
async fn read(pg: &mut Session, plan: &QueryPlan, expected: &[Vec<Value>]) -> String {
    let (result, rows) = execute(pg, plan).await;
    assert_eq!(result, Ok(expected.len()));
    assert!(rows == expected, "unexpected result values or order");
    let types: Vec<_> = plan
        .catalog
        .as_ref()
        .unwrap()
        .params
        .iter()
        .map(|p| crate::codec::bind_type(p.kind()).oid())
        .collect();
    pg.client
        .query_one(
            "SELECT name FROM pg_prepared_statements
         WHERE statement = $1 AND parameter_types::oid[] = $2",
            &[&plan.sql, &types],
        )
        .await
        .unwrap()
        .get(0)
}

async fn reject(pg: &mut Session, plan: &QueryPlan) -> &'static str {
    let (result, rows) = execute(pg, plan).await;
    assert!(rows.is_empty());
    // This also fails if the transaction remains aborted.
    assert!(
        pg.client
            .query_one(
                "SELECT NOT EXISTS (SELECT FROM pg_prepared_statements WHERE statement = $1)",
                &[&plan.sql]
            )
            .await
            .unwrap()
            .get::<_, bool>(0)
    );
    result.unwrap_err()
}

async fn text(pg: &mut Session, catalog: &CatalogSnapshot) {
    let query = |n, value: Option<&str>, last| {
        compile(
            catalog,
            "SELECT Id FROM dbo.Customers WHERE Name = @n AND Id <= @last ORDER BY Id",
            &[
                ("@last".into(), BindValue::Int(last)),
                (
                    "@n".into(),
                    BindValue::NVarChar {
                        units: n,
                        value: value.map(str::to_owned),
                    },
                ),
            ],
        )
        .unwrap()
    };
    let name = read(pg, &query(50, None, Some(8)), &[]).await;
    let emoji = "🌏".repeat(25);
    for (input, max, ids) in [
        ("", Some(8), vec![4]),
        ("Huế ", Some(8), vec![2, 6]),
        ("Huế", Some(2), vec![2]),
        ("Huế", None, vec![]),
        ("Huế\t", Some(8), vec![8]),
        ("HUE", Some(8), vec![]),
        ("huế", Some(8), vec![]),
        ("Hue", Some(8), vec![]),
        (emoji.as_str(), Some(8), vec![5]),
    ] {
        let expected: Vec<_> = ids.into_iter().map(|id| vec![Int(id)]).collect();
        assert_eq!(
            name,
            read(pg, &query(50, Some(input), max), &expected).await
        );
    }
    let too_long = "A".repeat(51);
    let wide = read(pg, &query(4000, Some(&too_long), Some(8)), &[]).await;
    assert_ne!(name, wide);
    assert_eq!(
        wide,
        read(
            pg,
            &query(4000, Some(&"A".repeat(50)), Some(8)),
            &[vec![Int(7)]]
        )
        .await
    );
    let mut malformed = query(50, Some("🌏"), Some(8));
    malformed.catalog.as_mut().unwrap().params[0] = BindValue::NVarChar {
        units: 1,
        value: Some("🌏".into()),
    };
    reject(pg, &malformed).await;
}

async fn counts(pg: &mut Session, catalog: &CatalogSnapshot) {
    for count in [0, 1, 1001] {
        let plan = compile(
            catalog,
            "SELECT COUNT(*) FROM dbo.Customers WHERE Id <= @n",
            &[("@n".into(), BindValue::Int(Some(count)))],
        )
        .unwrap();
        assert_eq!(plan.columns.len(), 1);
        let out = &plan.columns[0];
        assert!(out.name.is_empty() && out.kind == Kind::Int && out.nullable);
        read(pg, &plan, &[vec![Int(count)]]).await;
    }
    let plan = compile(catalog, "SELECT COUNT(*) FROM dbo.Customers", &[]).unwrap();
    read(pg, &plan, &[vec![Int(1001)]]).await;
    // Boundary test without generating two billion records. Simulate overflow
    // at execution using a nonconstant expression in a test-only plan.
    let err = pg
        .client
        .query_one("SELECT 2147483648::bigint::integer", &[])
        .await
        .unwrap_err();
    assert_eq!(err.code(), Some(&SqlState::NUMERIC_VALUE_OUT_OF_RANGE));
    for expression in [
        "(count(*) + 2147483648)::integer",
        "NULL::integer",
        "(-1)::integer",
        "customer_id",
    ] {
        let mut invalid = plan.clone();
        invalid.sql = invalid.sql.replace("count(*)::integer", expression);
        reject(pg, &invalid).await;
    }
    read(pg, &plan, &[vec![Int(1001)]]).await;
}

fn joined(catalog: &CatalogSnapshot, left: bool, max: i32) -> QueryPlan {
    let kind = if left { "LEFT" } else { "INNER" };
    compile(
        catalog,
        &format!(
            "SELECT c.Id, r.Id AS RegionId, r.Code, r.Active FROM dbo.Customers AS c
         {kind} JOIN dbo.Regions AS r ON r.Id = c.RegionId WHERE c.Id <= @max ORDER BY c.Id"
        ),
        &[("@max".into(), BindValue::Int(Some(max)))],
    )
    .unwrap()
}

async fn joins(backend: &Backend, pg: &mut Session, catalog: &CatalogSnapshot) {
    let plan = joined(catalog, true, 3);
    let mut expected = vec![
        vec![Int(1), Null, Null, Null],
        vec![Int(2), Int(10), Text("North".into()), Bit(true)],
        vec![Int(3), Int(20), Text("South".into()), Bit(false)],
    ];
    read(pg, &joined(catalog, false, 1), &[]).await;
    read(pg, &joined(catalog, false, 3), &expected[1..]).await;
    // Empty pages must still check physical table, attnum and null-extension.
    let empty = joined(catalog, true, 0);
    for bad_id in [r#"t0."customer_id""#, r#"t0."region_id""#] {
        let mut invalid = empty.clone();
        invalid.sql = invalid.sql.replacen(r#"t1."region_id""#, bad_id, 1);
        reject(pg, &invalid).await;
    }
    let mut invalid = empty.clone();
    invalid.sql = invalid
        .sql
        .replacen(r#"t0."customer_id""#, r#"t0."region_id""#, 1);
    reject(pg, &invalid).await;
    for col in 1..=3 {
        let mut invalid = empty.clone();
        invalid.columns[col].nullable = false;
        reject(pg, &invalid).await;
    }
    let name = read(pg, &plan, &expected).await;
    assert_eq!(name, read(pg, &empty, &[]).await);
    change("right_oid").await;
    expected[1][2] = Text("West".into());
    let next = read(pg, &plan, &expected).await;
    assert_ne!(name, next);
    change("left_oid").await;
    expected[0] = vec![Int(1), Int(20), Text("South".into()), Bit(false)];
    assert_ne!(next, read(pg, &plan, &expected).await);
    for step in [
        "fk_missing",
        "fk_unvalidated",
        "fk_target",
        "fk_column",
        "left_select",
        "right_select",
        "collation",
        "inherited_write",
        "right_null",
    ] {
        change(step).await;
        assert!(backend.probe().await.is_err());
        reject(pg, &plan).await;
        change("restore").await;
        backend.probe().await.unwrap();
        read(pg, &plan, &expected).await;
    }
}

#[tokio::test]
#[ignore = "requires tests/clients/orm/pg92.py"]
async fn postgres_format_two() {
    // Reverse physical lock order while keeping logical sources unchanged.
    let input = LAB.replace(r#""regions""#, r#""A.Region""#);
    let catalog = Arc::new(CatalogSnapshot::parse(&input).unwrap());
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(env::var("PGPASSWORD").unwrap())
        .application_name("posql-catalog-lab");
    let ca = fs::read(env::var("POSQL_PG_CA").unwrap()).unwrap();
    let backend = Backend::new(config, Some(&ca))
        .unwrap()
        .with_catalog(catalog.clone());
    backend.probe().await.unwrap();
    let mut pg = Session::connect(&backend).await.unwrap();
    text(&mut pg, &catalog).await;
    counts(&mut pg, &catalog).await;
    joins(&backend, &mut pg, &catalog).await;

    let next_input = input.replace("columns = [\n  { id = 101",
        "columns = [\n  { id = 104, name = \"Sort\", column = \"sort_key\", pg = \"int4\", tds = \"int\", nullable = true },\n  { id = 101");
    let next = Arc::new(catalog.reload(&next_input).unwrap());
    assert_eq!(next.epoch(), catalog.epoch() + 1);
    let backend = backend.with_catalog(next.clone());
    backend.probe().await.unwrap();
    let mut fresh = Session::connect(&backend).await.unwrap();
    let old_plan = joined(&catalog, true, 0);
    let new_plan = joined(&next, true, 0);
    reject(&mut fresh, &old_plan).await;
    reject(&mut pg, &new_plan).await;
    let mut stale = new_plan.clone();
    stale.catalog.as_mut().unwrap().epoch = catalog.epoch();
    reject(&mut fresh, &stale).await;
    read(&mut fresh, &new_plan, &[]).await;
    read(
        &mut fresh,
        &compile(&next, "SELECT Sort FROM dbo.Customers WHERE Id = 2", &[]).unwrap(),
        &[vec![Int(2)]],
    )
    .await;
    drop(fresh);
    change("done").await;
}
