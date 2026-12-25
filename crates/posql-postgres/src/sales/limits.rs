//! LIMIT-81. The controller adds this test module to a temporary G8 checkout.
//! Only synthetic input and server-quoted statement names reach EXPLAIN.
use super::*;

const CUSTOMERS: i32 = 5_000_000;

fn customer_query(profile: SqlProfile, label: &str) -> QueryPlan {
    let mut params = Vec::new();
    let mut top = String::new();
    let mut clause = "ORDER BY Id";
    match label {
        "plain" => clause = "",
        "id" => {}
        "sort_key" => clause = "ORDER BY SortKey",
        "rpc" => {
            top = "TOP (@take)".into();
            params.push(("@take".into(), Some(1000)));
        }
        _ if label.starts_with("tail") => {
            let count: i32 = label[4..].parse().unwrap();
            clause = "WHERE Id > @last ORDER BY Id";
            params.push(("@last".into(), Some(CUSTOMERS - count)));
        }
        _ => top = format!("TOP ({})", label.strip_prefix("top").unwrap()),
    }
    let sql = format!("SELECT {top} Id, Name FROM dbo.Customers {clause}");
    let Command::Query(plan) =
        posql_compiler::classify(profile, !params.is_empty(), &sql, &params).unwrap()
    else {
        panic!("expected a Customers query")
    };
    assert_eq!(plan.source, Source::Customers);
    assert!(plan.params.iter().copied().eq(params.iter().map(|p| p.1)));
    plan
}

async fn explain_limits() {
    let pg = Session::connect(&plans::tls_backend()).await.unwrap();
    let root = env::var("POSQL_G7_EXPLAIN").unwrap();
    for label in [
        "plain",
        "id",
        "sort_key",
        "tail1000",
        "tail1001",
        "top0",
        "top1",
        "top256",
        "top999",
        "top1000",
        "top1001",
        "top1002",
        "top2147483647",
        "rpc",
    ] {
        let plan = customer_query(SqlProfile::CustomersV1, label);
        let types = vec![Type::INT4; plan.params.len()];
        let statement = pg.client.prepare_typed(&plan.sql, &types).await.unwrap();
        assert_eq!(statement.params(), types);
        let name: String = pg
            .client
            .query_one(
                "SELECT quote_ident(name) FROM pg_prepared_statements
                 WHERE statement = $1 AND cardinality(parameter_types) = $2::int4",
                &[&plan.sql, &(types.len() as i32)],
            )
            .await
            .unwrap()
            .get(0);
        plans::explain_prepared(&pg, label, &plan, &name).await;
        fs::write(Path::new(&root).join(format!("{label}.sql")), &plan.sql).unwrap();
        println!("G81PLAN {label} {}", types.len());
    }
}

// Use another TLS reader to inspect the completed transaction before any new
// command is issued on that backend. Return no statement text or backend IDs.
async fn observed_end(observer: &Session, pid: i32) -> String {
    observer
        .client
        .query_one(
            "SELECT CASE WHEN a.query IN ('COMMIT','ROLLBACK') THEN a.query ELSE 'other' END
             FROM pg_stat_activity a JOIN pg_stat_ssl s USING (pid)
             WHERE a.pid = $1 AND s.ssl AND a.state = 'idle' AND a.xact_start IS NULL
               AND NOT EXISTS (SELECT 1 FROM pg_locks l WHERE l.pid = a.pid)",
            &[&pid],
        )
        .await
        .expect("expected idle TLS backend without locks")
        .get(0)
}

fn check_rows(label: &str, rows: &[Vec<Value>]) {
    let mut seen = std::collections::HashSet::new();
    for (i, row) in rows.iter().enumerate() {
        let [Value::Int(id), name] = row.as_slice() else {
            panic!("bad customer row")
        };
        assert!((1..=CUSTOMERS).contains(id) && seen.insert(*id));
        let expected = match id {
            1 => Value::Null,
            2 => Value::Text("Huế".into()),
            3 => Value::Text("Đà Nẵng".into()),
            _ => Value::Text(format!("customer-{id}")),
        };
        assert_eq!(*name, expected);
        if label != "plain" {
            let pos = i as i32 + 1;
            let expected_id = match (label, pos) {
                ("sort_key", 2) => 3,
                ("sort_key", 3) => 2,
                _ if label.starts_with("tail") => {
                    CUSTOMERS - label[4..].parse::<i32>().unwrap() + pos
                }
                _ => pos,
            };
            assert_eq!(*id, expected_id);
        }
    }
}

async fn overflow(profile: SqlProfile, mapping: &str) {
    let backend = plans::tls_backend().with_sql_profile(profile);
    let observer = Session::connect(&backend).await.unwrap();
    let mut pg = Session::connect(&backend).await.unwrap();
    for (label, matched) in [
        ("tail0", 0),
        ("tail1", 1),
        ("tail999", 999),
        ("tail1000", 1000),
        ("tail1001", 1001),
        ("plain", CUSTOMERS as usize),
        ("id", CUSTOMERS as usize),
        ("sort_key", CUSTOMERS as usize),
        ("top1001", 1001),
        ("top1002", 1002),
        ("top2147483647", CUSTOMERS as usize),
    ] {
        let pid: i32 = pg
            .client
            .query_one("SELECT pg_backend_pid()", &[])
            .await
            .unwrap()
            .get(0);
        let query = customer_query(profile, label);
        let (result, rows) = execute(&mut pg, &query).await;
        let end = observed_end(&observer, pid).await;
        assert_eq!(rows.len(), matched.min(MAX_ROWS));
        check_rows(label, &rows);
        if matched > MAX_ROWS {
            assert_eq!(result, Err(TOO_LARGE));
            assert_eq!(end, "ROLLBACK");
            assert!(pg.prepared.catalog.is_none());
            drop(pg);
            pg = Session::connect(&backend).await.unwrap();
        } else {
            assert_eq!(result, Ok(matched));
            assert_eq!(end, "COMMIT");
        }
        // Continue on the same connection after success, a fresh one after error.
        let (status, again) = execute(&mut pg, &customer_query(profile, "top1")).await;
        assert_eq!(status, Ok(1));
        assert_eq!(again, [vec![Value::Int(1), Value::Null]]);
        println!("G81TX {mapping} {label} {} {end}", rows.len());
    }
}

#[tokio::test]
#[ignore = "tests/g81_pg.py creates a separate 5M Customers TLS lab"]
async fn postgres_customer_limits() {
    explain_limits().await;
    if env::var("POSQL_G81_SIDE").as_deref() == Ok("after") {
        overflow(SqlProfile::CustomersV1, "customers-v1").await;
        overflow(SqlProfile::SalesV2, "sales-v2").await;
    }
}
