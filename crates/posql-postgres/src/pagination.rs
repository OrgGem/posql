//! PLAN-06 and LIVE-06. The harness owns all fixture changes. The Rust
//! connections have the same permissions, transport and buffers as the reader.

use super::{Backend, CHECK_CUSTOMERS, MISMATCH, Session};
use posql_compiler::compile;
use posql_core::{Kind, QueryPlan, Value};
use std::{collections::HashSet, env, fs, path::Path};
use tokio_postgres::{Config, SimpleQueryMessage};

fn first(take: i32) -> QueryPlan {
    compile(
        "SELECT TOP (@take) Id, Name FROM dbo.Customers ORDER BY Id ASC",
        &[("@take".to_owned(), Some(take))],
    )
    .unwrap()
}

fn after(take: i32, last: Option<i32>) -> QueryPlan {
    // Reverse declaration order to check that execution follows the plan.
    compile(
        "SELECT TOP (@take) Id, Name FROM dbo.Customers WHERE Id > @last ORDER BY Id ASC",
        &[("@last".to_owned(), last), ("@take".to_owned(), Some(take))],
    )
    .unwrap()
}

pub(super) async fn execute(
    pg: &mut Session,
    plan: &QueryPlan,
) -> (Result<usize, &'static str>, Vec<Vec<Value>>) {
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    tokio::join!(pg.execute(plan, tx), async {
        let mut values = vec![];
        while let Some(row) = rx.recv().await {
            values.push(row);
        }
        values
    })
}

// The name belongs to this PostgreSQL connection. Reuse must be visible in
// pg_prepared_statements even when the current page contains no rows.
async fn page(pg: &mut Session, plan: &QueryPlan, ids: impl IntoIterator<Item = i32>) -> String {
    let expected = ids
        .into_iter()
        .map(|id| {
            let name = match id {
                1 => Value::Null,
                2 => Value::Text("Huế".into()),
                3 => Value::Text("Đà Nẵng".into()),
                _ => Value::Text(format!("customer-{id}")),
            };
            vec![Value::Int(id), name]
        })
        .collect::<Vec<_>>();
    let (result, rows) = execute(pg, plan).await;
    assert_eq!(result, Ok(expected.len()));
    assert!(rows == expected, "unexpected page values or order");
    pg.client
        .query_one(
            "SELECT quote_ident(name) FROM pg_prepared_statements
             WHERE statement = $1 AND parameter_types = array_fill('int4'::regtype, ARRAY[$2::int4])",
            &[&plan.sql, &(plan.params.len() as i32)],
        )
        .await
        .unwrap()
        .get(0)
}

async fn explain(pg: &mut Session, take: i32, label: &str, last: i32, n: i32) {
    let plan = if last == 0 {
        first(take)
    } else {
        after(take, Some(last))
    };
    let name = page(pg, &plan, last + 1..=last + n).await;
    // Use the exact server-side statement just checked. The name is quoted
    // by PostgreSQL. Only test fixture integers go into EXPLAIN EXECUTE.
    let args = if last == 0 {
        take.to_string()
    } else {
        format!("{take},{last}")
    };
    let inspect = format!(
        "EXPLAIN (ANALYZE, BUFFERS, COSTS OFF, TIMING OFF, FORMAT JSON) EXECUTE {name}({args})"
    );
    let result = pg.client.simple_query(&inspect).await.unwrap();
    let SimpleQueryMessage::Row(row) = &result[1] else {
        panic!("missing EXPLAIN row")
    };
    // Python exports only plan nodes and counters, then removes this temp file.
    let root = env::var("POSQL_G6_EXPLAIN").unwrap();
    fs::write(
        Path::new(&root).join(format!("{take}-{label}.json")),
        row.get(0).unwrap(),
    )
    .unwrap();
}

// Isolate each pair of walks on a fresh connection and count actual
// statement identities, separately from the throughput benchmark.
async fn walk_twice(backend: &Backend, size: i32, literal: bool) {
    let mut pg = Session::connect(backend).await.unwrap();
    let mut selects = HashSet::new();
    let mut catalogs = HashSet::<String>::new();
    for pass in 1..=2 {
        let mut offset = 0;
        loop {
            let plan = match (literal, offset) {
                (false, 0) => first(size),
                (false, _) => after(size, Some(offset)),
                (true, 0) => compile(
                    &format!("SELECT TOP ({size}) Id, Name FROM dbo.Customers ORDER BY Id ASC"),
                    &[],
                ).unwrap(),
                (true, _) => compile(
                    &format!("SELECT TOP ({size}) Id, Name FROM dbo.Customers WHERE Id > @last ORDER BY Id ASC"),
                    &[("@last".to_owned(), Some(offset))],
                ).unwrap(),
            };
            let end = (offset + size).min(2501);
            selects.insert(page(&mut pg, &plan, offset + 1..=end).await);
            catalogs.insert(
                pg.client
                    .query_one(
                        "SELECT name FROM pg_prepared_statements WHERE statement = $1",
                        &[&CHECK_CUSTOMERS],
                    )
                    .await
                    .unwrap()
                    .get(0),
            );
            if offset == end {
                break;
            }
            offset = end;
        }
        assert_eq!(selects.len(), pass * 2);
        assert_eq!(catalogs.len(), 1);
    }
}

async fn change(step: &'static str) {
    println!("G6PG {step}");
    tokio::task::spawn_blocking(move || {
        let mut reply = String::new();
        std::io::stdin().read_line(&mut reply).unwrap();
        assert_eq!(reply.trim(), step);
    })
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "tests/g6_pg.py creates a disposable TLS database and changes the fixture"]
async fn postgres_pages() {
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(env::var("PGPASSWORD").unwrap())
        .application_name("posql-pages");
    let ca = fs::read(env::var("POSQL_PG_CA").unwrap()).unwrap();
    let backend = Backend::new(config, Some(&ca)).unwrap();
    let mut pg = Session::connect(&backend).await.unwrap();

    for (size, middle, last, tail) in [(256, 1280, 2304, 197), (1000, 1000, 2000, 501)] {
        explain(&mut pg, size, "first", 0, size).await;
        explain(&mut pg, size, "middle", middle, size).await;
        explain(&mut pg, size, "last", last, tail).await;
        walk_twice(&backend, size, true).await;
        walk_twice(&backend, size, false).await;
    }

    let mut other = Session::connect(&backend).await.unwrap();
    let first_name = page(&mut pg, &first(16), 1..=16).await;
    let next = page(&mut pg, &after(256, Some(16)), 17..=272).await;
    assert_ne!(first_name, next);
    page(&mut other, &after(2, Some(1)), [2, 3]).await;
    assert_eq!(
        page(&mut pg, &after(1000, Some(272)), 273..=1272).await,
        next
    );
    for plan in [after(16, None), after(0, Some(1)), after(1, Some(2501))] {
        assert_eq!(page(&mut pg, &plan, []).await, next);
    }
    assert_eq!(page(&mut pg, &after(1, Some(2500)), [2501]).await, next);
    assert_ne!(page(&mut pg, &first(1), [1]).await, first_name);
    assert_ne!(page(&mut pg, &after(2, Some(0)), [1, 2]).await, next);
    drop(other);

    change("live").await;
    page(&mut pg, &first(2), [1, 3]).await;
    change("commit").await;
    page(&mut pg, &after(2, Some(3)), [4, 5]).await;
    let before = page(&mut pg, &after(2, Some(5)), []).await;
    change("replace").await;
    let replaced = page(&mut pg, &after(2, Some(5)), []).await;
    assert_ne!(before, replaced, "must prepare after a relation OID change");
    assert_eq!(page(&mut pg, &after(2, Some(0)), [2]).await, replaced);
    drop(pg);

    // Warm one fresh session per failure, then request the empty terminal
    // page with the same SQL. No row can stand in for a metadata check.
    for step in [
        "mapping",
        "metadata",
        "revoke",
        "write",
        "type",
        "key",
        "invalid_table",
    ] {
        let mut pg = Session::connect(&backend).await.unwrap();
        page(&mut pg, &after(2, Some(0)), [2]).await;
        let mut empty = after(2, Some(2));
        match step {
            "mapping" => empty.mapping_version = "other",
            "metadata" => empty.columns[1].kind = Kind::Int,
            _ => change(step).await,
        }
        let expected = match step {
            "mapping" | "metadata" => MISMATCH,
            "revoke" => "PostgreSQL table access denied",
            _ => "PostgreSQL schema or permissions mismatch",
        };
        assert_eq!(
            execute(&mut pg, &empty).await,
            (Err(expected), vec![]),
            "{step}"
        );
        assert!(pg.prepared.catalog.is_none());
        drop(pg);
        if !matches!(step, "mapping" | "metadata") {
            change("restore").await;
        }
    }
}
