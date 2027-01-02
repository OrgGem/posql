//! Real TLS sales-v2 execution tests. The Python controller alone owns DDL,
//! fixture mutations and credentials for the privileged observer.
use super::{pagination::execute, *};
use posql_core::Command;
use std::{env, fs, path::Path};
use tokio_postgres::{Config, SimpleQueryMessage, error::SqlState};

mod limits;
mod plans;

const JOIN: &str = "FROM dbo.Customers AS c INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId";
const PAGE: &str = "SELECT TOP (@take) o.Id AS OrderId, c.Id AS CustomerId, c.Name AS Name,
                    ISNULL(c.SortKey,0) AS RankKey, o.Paid AS Paid";

fn plan(sql: &str, params: &[(String, Option<i32>)]) -> QueryPlan {
    let Command::Query(plan) =
        posql_compiler::classify(SqlProfile::SalesV2, !params.is_empty(), sql, params)
            .expect("expected data command")
    else {
        panic!("session command")
    };
    plan
}

fn first(take: i32) -> QueryPlan {
    plan(
        &format!("{PAGE} {JOIN} ORDER BY o.Id ASC"),
        &[("@take".into(), Some(take))],
    )
}

fn next(take: i32, after: Option<i32>) -> QueryPlan {
    plan(
        &format!("{PAGE} {JOIN} WHERE o.Id > @after ORDER BY o.Id ASC"),
        &[("@after".into(), after), ("@take".into(), Some(take))],
    )
}

fn count() -> QueryPlan {
    plan(&format!("SELECT COUNT(*) AS Total {JOIN}"), &[])
}

async fn checked(pg: &mut Session, query: &QueryPlan, expected: usize) -> Vec<Vec<Value>> {
    let (result, rows) = execute(pg, query).await;
    assert_eq!(result, Ok(expected));
    assert_eq!(rows.len(), expected);
    rows
}

async fn rejected(pg: &mut Session, query: &QueryPlan) {
    let (result, rows) = execute(pg, query).await;
    assert!(
        result.is_err() && rows.is_empty(),
        "invalid mapping returned data or success"
    );
    assert!(pg.prepared.catalog.is_none());
}

// Observe the actual named statement rather than a hit reported by the cache.
async fn prepared_name(pg: &Session, sql: &str) -> String {
    pg.client
        .query_one(
            "SELECT quote_ident(name) FROM pg_prepared_statements
      WHERE statement=$1 AND 'int4'::regtype=ALL(parameter_types)",
            &[&sql],
        )
        .await
        .expect("one prepared statement with int4 parameters")
        .get(0)
}

async fn assert_not_prepared(pg: &Session, query: &QueryPlan) {
    let row = pg
        .client
        .query_one(
            "SELECT NOT EXISTS (SELECT FROM pg_prepared_statements WHERE statement=$1)",
            &[&query.sql],
        )
        .await
        .unwrap();
    assert!(row.get::<_, bool>(0));
}

async fn change(step: &'static str) {
    println!("G7PG {step}");
    tokio::task::spawn_blocking(move || {
        let mut reply = String::new();
        std::io::stdin().read_line(&mut reply).unwrap();
        assert_eq!(reply.trim(), step);
    })
    .await
    .unwrap();
}

async fn explain(pg: &mut Session, label: &str, query: QueryPlan, expected: usize) {
    let rows = checked(pg, &query, expected).await;
    if label == "count" {
        assert!(rows[0] == [Value::Int(2501)]);
    }
    let name = prepared_name(pg, &query.sql).await;
    plans::explain_prepared(pg, label, &query, &name).await;
}

async fn reuse(pg: &mut Session, backend: &Backend) {
    let j = next(2, Some(1));
    let rows = checked(pg, &j, 2).await;
    assert!(
        rows[0]
            == [
                Value::Int(2),
                Value::Int(1),
                Value::Null,
                Value::Int(0),
                Value::Bit(false)
            ]
    );
    assert!(
        rows[1]
            == [
                Value::Int(3),
                Value::Int(2),
                Value::Text("Huế".into()),
                Value::Int(2),
                Value::Null
            ]
    );
    let name = prepared_name(pg, &j.sql).await;
    let catalog = prepared_name(pg, &CHECK_SALES).await;
    let mut other = Session::connect(backend).await.unwrap();
    let row = checked(&mut other, &next(1, Some(3)), 1).await;
    assert!(row[0][0] == Value::Int(4) && row[0][4] == Value::Bit(true));
    let other_name = prepared_name(&other, &j.sql).await;

    let literal = plan("SELECT 1 AS Value", &[]);
    checked(pg, &literal, 1).await;
    let literal_name = prepared_name(pg, &literal.sql).await;
    for query in [next(2, None), next(0, Some(1)), next(1, Some(2501))] {
        checked(pg, &query, 0).await;
        assert_eq!(prepared_name(pg, &j.sql).await, name);
        checked(pg, &literal, 1).await;
        assert_eq!(prepared_name(pg, &literal.sql).await, literal_name);
    }
    let k = count();
    checked(pg, &k, 1).await;
    assert_ne!(prepared_name(pg, &k.sql).await, name);
    assert_eq!(prepared_name(pg, &CHECK_SALES).await, catalog);
    let one = plan("SELECT TOP (1) Id FROM dbo.Customers ORDER BY Id", &[]);
    checked(pg, &one, 1).await;
    assert_ne!(prepared_name(pg, CHECK_CUSTOMERS).await, catalog);
    checked(pg, &j, 2).await;
    assert_ne!(prepared_name(pg, &CHECK_SALES).await, catalog);
    assert_ne!(prepared_name(pg, &j.sql).await, name);
    checked(&mut other, &next(1, Some(1)), 1).await;
    assert_eq!(prepared_name(&other, &j.sql).await, other_name);
    assert_not_prepared(&other, &literal).await;
}

async fn table_free_reuse(pg: &mut Session) {
    let add = |value| {
        plan(
            "SELECT @a + @b AS Total",
            &[("@a".into(), value), ("@b".into(), Some(1))],
        )
    };
    let sum = add(Some(2));
    assert_not_prepared(pg, &sum).await;
    assert!(checked(pg, &sum, 1).await[0] == [Value::Int(3)]);
    let name = prepared_name(pg, &sum.sql).await;
    assert!(checked(pg, &add(None), 1).await[0] == [Value::Null]);
    assert!(checked(pg, &add(Some(41)), 1).await[0] == [Value::Int(42)]);
    assert_eq!(prepared_name(pg, &sum.sql).await, name);

    let renamed = plan(
        "SELECT @a + @b AS Other",
        &[("@a".into(), Some(8)), ("@b".into(), Some(2))],
    );
    assert!(checked(pg, &renamed, 1).await[0] == [Value::Int(10)]);
    assert_ne!(prepared_name(pg, &renamed.sql).await, name);
    assert_not_prepared(pg, &sum).await;
    checked(pg, &sum, 1).await;
    assert_not_prepared(pg, &renamed).await;
    let before_error = prepared_name(pg, &sum.sql).await;

    // Overflow on a hit removes the statement. The next execution is cold.
    rejected(pg, &add(Some(i32::MAX))).await;
    assert_not_prepared(pg, &sum).await;
    assert!(checked(pg, &sum, 1).await[0] == [Value::Int(3)]);
    assert_ne!(prepared_name(pg, &sum.sql).await, before_error);
}

async fn types(pg: &Session) {
    // COUNT in PostgreSQL is int8. Exercise the narrowing boundary independently.
    let cast = "SELECT $1::bigint::integer";
    assert_eq!(
        pg.client
            .query_one(cast, &[&2147483647i64])
            .await
            .unwrap()
            .get::<_, i32>(0),
        i32::MAX
    );
    let overflow = pg
        .client
        .query_one(cast, &[&2147483648i64])
        .await
        .unwrap_err();
    assert_eq!(overflow.code(), Some(&SqlState::NUMERIC_VALUE_OUT_OF_RANGE));
    let row = pg
        .client
        .query_one("SELECT TRUE, FALSE, NULL::bool", &[])
        .await
        .unwrap();
    let columns = vec![
        Column {
            name: "Paid".into(),
            kind: Kind::Bit,
            nullable: true
        };
        3
    ];
    let mut budget = 7;
    assert!(
        decode_row(&row, &columns, &mut budget).unwrap()
            == [Value::Bit(true), Value::Bit(false), Value::Null]
    );
    assert_eq!(budget, 0);
    assert_eq!(decode_row(&row, &columns, &mut 6), Err(TOO_LARGE));
}

// The gateway always closes an interrupted TDS session. Test the lower
// level PG guard separately, keeping the session alive with no caller polling
// the dropped request. A second connection observes the real locks.
async fn rollback(pg: &mut Session, backend: &Backend) {
    let observer = Session::connect(backend).await.unwrap();
    let pid: i32 = pg
        .client
        .query_one("SELECT pg_backend_pid()", &[])
        .await
        .unwrap()
        .get(0);
    let state = || async {
        let row = observer
            .client
            .query_one(
                "SELECT a.state='idle' AND a.xact_start IS NULL,
                    (SELECT count(*) FROM pg_locks l WHERE l.pid=$1 AND l.granted
                       AND l.mode='AccessShareLock'
                       AND l.relation IN ('public.customers'::regclass,'public.orders'::regclass))
             FROM pg_stat_activity a WHERE a.pid=$1",
                &[&pid],
            )
            .await
            .unwrap();
        (row.get::<_, bool>(0), row.get::<_, i64>(1))
    };
    let page = first(2);
    let literal = plan("SELECT 1 AS Value", &[]);
    checked(pg, &literal, 1).await;
    let before_drop = prepared_name(pg, &literal.sql).await;
    {
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let read = pg.execute(&page, tx);
        pin_mut!(read);
        tokio::select! {
            biased;
            result = &mut read => panic!("read completed despite backpressure: {result:?}"),
            row = rx.recv() => assert_eq!(row.unwrap()[0], Value::Int(1)),
        }
        assert_eq!(state().await, (false, 2));
    }
    assert!(matches!(pg.cleanup, Cleanup::Pending(_)));
    assert!(pg.prepared.catalog.is_none());
    timeout(Duration::from_secs(3), async {
        while state().await != (true, 0) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("dropped read kept locks or an open transaction");
    assert_not_prepared(pg, &literal).await;
    checked(pg, &literal, 1).await;
    assert_ne!(prepared_name(pg, &literal.sql).await, before_drop);
    assert!(matches!(pg.cleanup, Cleanup::Idle));

    // Ordinary failures complete ROLLBACK inline, including empty reads.
    let mut invalid = first(0);
    invalid.columns[4].kind = Kind::Int;
    rejected(pg, &invalid).await;
    assert!(matches!(pg.cleanup, Cleanup::Idle));
    assert_eq!(state().await, (true, 0));
    checked(pg, &page, 2).await;
}

#[tokio::test]
#[ignore = "tests/g7_pg.py creates disposable PostgreSQL tables and changes them between reads"]
async fn postgres_sales() {
    let default = plans::tls_backend();
    let backend = default.clone().with_sql_profile(SqlProfile::SalesV2);
    backend.probe().await.unwrap();
    let mut legacy = Session::connect(&default).await.unwrap();
    rejected(&mut legacy, &count()).await;
    drop(legacy);

    let mut pg = Session::connect(&backend).await.unwrap();
    types(&pg).await;
    rollback(&mut pg, &backend).await;
    reuse(&mut pg, &backend).await;
    table_free_reuse(&mut pg).await;
    for take in [256, 1000] {
        explain(&mut pg, &format!("first{take}"), first(take), take as usize).await;
        explain(
            &mut pg,
            &format!("middle{take}"),
            next(take, Some(1000)),
            take as usize,
        )
        .await;
        explain(&mut pg, &format!("empty{take}"), next(take, Some(2501)), 0).await;
    }
    explain(&mut pg, "count", count(), 1).await;
    let j = next(2, Some(1));
    checked(&mut pg, &j, 2).await;
    let mut name = prepared_name(&pg, &j.sql).await;
    for step in ["replace_customers", "replace_orders"] {
        change(step).await;
        checked(&mut pg, &next(2, Some(2501)), 0).await;
        let current = prepared_name(&pg, &j.sql).await;
        assert_ne!(current, name, "replaced relation reused SELECT");
        name = current;
    }
    let mut invalid = next(2, Some(2501));
    invalid.columns[4].kind = Kind::Int;
    rejected(&mut pg, &invalid).await;
    checked(&mut pg, &j, 2).await;
    invalid = count();
    invalid.mapping_version = posql_core::MAPPING_VERSION;
    rejected(&mut pg, &invalid).await;
    drop(pg);

    for step in [
        "customers_select",
        "orders_select",
        "customers_write",
        "orders_write",
        "customers_type",
        "orders_type",
        "customers_key",
        "orders_key",
        "customers_nullable",
        "orders_nullable",
        "customers_collation",
        "orders_missing",
        "customers_unique",
        "customers_composite",
        "customers_id_nullable",
        "orders_unique",
        "orders_composite",
        "orders_id_nullable",
    ] {
        let mut pg = Session::connect(&backend).await.unwrap();
        checked(&mut pg, &j, 2).await;
        change(step).await;
        // Check the old prepared SELECT first. Then test the zero limit and
        // aggregate independently, neither may bypass an invalid mapping.
        rejected(&mut pg, &next(2, Some(2501))).await;
        rejected(&mut pg, &first(0)).await;
        rejected(&mut pg, &j).await;
        rejected(&mut pg, &count()).await;
        assert!(backend.probe().await.is_err());
        if step.starts_with("orders_") {
            default.probe().await.unwrap();
            checked(
                &mut pg,
                &plan("SELECT TOP (1) Id FROM dbo.Customers ORDER BY Id", &[]),
                1,
            )
            .await;
        } else {
            assert!(default.probe().await.is_err());
            rejected(
                &mut pg,
                &plan("SELECT TOP (2) Id FROM dbo.Customers ORDER BY Id DESC", &[]),
            )
            .await;
        }
        drop(pg);
        change("restore").await;
        backend.probe().await.unwrap();
    }

    change("nullable_sort").await;
    for backend in [&default, &backend] {
        check_sort_key(backend).await;
    }
}

// Both nullable ties and non-null ties use Id as the independent tiebreaker.
async fn check_sort_key(backend: &Backend) {
    let mut pg = Session::connect(backend).await.unwrap();
    let keys = [None, Some(2), Some(2), Some(-1), None, Some(0)];
    for (order, ids) in [
        ("SortKey ASC, Id DESC", [5, 1, 4, 6, 3, 2]),
        ("SortKey DESC, Id ASC", [2, 3, 6, 4, 1, 5]),
    ] {
        for (top, size) in [("", 6), ("TOP (3) ", 3)] {
            let sql = format!("SELECT {top}Id, SortKey FROM dbo.Customers ORDER BY {order}");
            let Command::Query(query) =
                posql_compiler::classify(backend.sql_profile, false, &sql, &[]).unwrap()
            else {
                panic!("expected an ordered SELECT")
            };
            let rows = checked(&mut pg, &query, size).await;
            for (row, id) in rows.iter().zip(ids) {
                let sort_key = keys[id as usize - 1].map_or(Value::Null, Value::Int);
                assert!(row.as_slice() == [Value::Int(id), sort_key]);
            }
        }
    }
}
