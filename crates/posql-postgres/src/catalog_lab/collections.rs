//! PG-910. Exercise collection binds on one TLS connection, including physical
//! mapping changes while a prepared statement would otherwise hit the cache.
use super::*;
use expressions::{check_drift, run_lifecycle, step};

const V9: &str = include_str!("../../../posql-catalog/src/lab-v9.toml");
const V10: &str = include_str!("../../../posql-catalog/src/lab-v10.toml");
const PREVIOUS: &str = "SELECT o.Id FROM dbo.Orders o WHERE o.PreviousOrderId IN
    (SELECT j.v FROM OPENJSON(@bag) WITH (v int '$') AS j) ORDER BY o.Id";
const HIDDEN: &str =
    "SELECT l.OrderId,l.LineNo FROM dbo.OrderLines l JOIN dbo.Products p ON p.Id=l.ProductId
    WHERE l.OrderId IN (SELECT j.v FROM OPENJSON(@bag) WITH (v int '$') j)
    AND l.Quantity IS NOT NULL ORDER BY l.OrderId,l.LineNo";
const PAY: &str = "SELECT o.Id,p.Id AS PaymentId,p.Amount FROM dbo.Orders o
    LEFT JOIN dbo.Payments p ON o.Id=p.OrderId
    WHERE o.CustomerId IN (SELECT j.v FROM OPENJSON(@bag) WITH (v int '$') j)
    ORDER BY o.Id,p.Id";

fn bag(text: &str) -> BindValue {
    BindValue::NVarChar {
        units: 4000,
        value: Some(text.to_owned()),
    }
}

fn query(snapshot: &CatalogSnapshot, sql: &str, text: &str) -> QueryPlan {
    compile(snapshot, sql, &[("@bag".into(), bag(text))]).unwrap()
}

fn ids(rows: &[i32]) -> Vec<Vec<Value>> {
    rows.iter().map(|&id| vec![Int(id)]).collect()
}

async fn arrays(pg: &mut Session, snapshot: &CatalogSnapshot) {
    let longest = format!(
        "[{}]",
        (1..=256)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    let mut name = None;
    for (input, rows) in [
        ("[]", &[][..]),
        ("[101]", &[102, 103]),
        ("[null]", &[]),
        ("[101,null]", &[102, 103]),
        (longest.as_str(), &[102, 103, 104, 106]),
    ] {
        let result = read(pg, &query(snapshot, PREVIOUS, input), &ids(rows)).await;
        assert_eq!(name.get_or_insert(result.clone()), &result);
    }
    // Independent check: PG sees one int4[] parameter, never varchar or text.
    let row = pg.client.query_one(
        "SELECT parameter_types::oid[], generic_plans, custom_plans FROM pg_prepared_statements WHERE name=$1",
        &[&name.as_ref().unwrap()],
    ).await.unwrap();
    assert_eq!(row.get::<_, Vec<u32>>(0), vec![1007]);
    assert_eq!((row.get::<_, i64>(1), row.get::<_, i64>(2)), (5, 0));

    let mut malformed = query(snapshot, PREVIOUS, "[]");
    malformed.catalog.as_mut().unwrap().params[0] = bag("[1.0]");
    assert_eq!(reject(pg, &malformed).await, crate::MISMATCH);
    let fresh = read(pg, &query(snapshot, PREVIOUS, "[102]"), &ids(&[104])).await;
    assert_ne!(name.unwrap(), fresh);
    step("array").await;

    let json = "SELECT j.v FROM OPENJSON(@bag) WITH (v int '$') AS j";
    let nullsafe = "EXISTS (SELECT 1 FROM OPENJSON(@bag) WITH (v int '$') AS j
        WHERE j.v=o.PreviousOrderId OR (j.v IS NULL AND o.PreviousOrderId IS NULL))";
    for (test, rows) in [
        (format!("o.PreviousOrderId NOT IN ({json})"), &[][..]),
        (format!("o.PreviousOrderId IN ({json})"), &[102, 103]),
        (nullsafe.to_string(), &[101, 102, 103, 105]),
        (format!("NOT {nullsafe}"), &[104, 106]),
    ] {
        let sql = format!("SELECT o.Id FROM dbo.Orders o WHERE {test} ORDER BY o.Id");
        read(pg, &query(snapshot, &sql, "[101,null]"), &ids(rows)).await;
    }

    let sql = "SELECT o.Id FROM dbo.Orders o
        WHERE o.CustomerId IN (SELECT j.v FROM OPENJSON(@bag) WITH (v int '$') j)
        AND o.Id NOT IN (SELECT x.k FROM OPENJSON(@skip) WITH (k int '$') x)
        ORDER BY o.Id";
    let bind = |a, b| {
        compile(
            snapshot,
            sql,
            &[("@skip".into(), bag(b)), ("@bag".into(), bag(a))],
        )
        .unwrap()
    };
    let first = read(pg, &bind("[1,2]", "[102,105]"), &ids(&[101, 103])).await;
    assert_eq!(first, read(pg, &bind("[102,105]", "[1,2]"), &[]).await);
    assert_eq!(
        first,
        read(pg, &bind("[2]", "[2]"), &ids(&[102, 103])).await
    );
    step("semantics").await;
}

#[tokio::test]
#[ignore = "requires tests/clients/orm/pg910.py"]
async fn postgres_format_ten() {
    let snapshot = Arc::new(CatalogSnapshot::parse(V10).unwrap());
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(env::var("PGPASSWORD").unwrap())
        .application_name("posql-catalog-v10");
    let ca = fs::read(env::var("POSQL_PG_CA").unwrap()).unwrap();
    let backend = Backend::new(config, Some(&ca))
        .unwrap()
        .with_catalog(snapshot.clone());
    backend.probe().await.unwrap();
    let mut pg = Session::connect(&backend).await.unwrap();
    arrays(&mut pg, &snapshot).await;
    check_drift(&backend, &mut pg, &snapshot, V10, |source, empty| {
        query(source, HIDDEN, if empty { "[]" } else { "[101]" })
    })
    .await;
    let pay = |s| query(&snapshot, PAY, s);
    run_lifecycle(&mut pg, pay("[]"), pay("[8]"), pay("[8,9]"), |id| {
        vec![Int(id), Null, Null]
    })
    .await;
    drop(pg);
    let prior = Arc::new(CatalogSnapshot::parse(V9).unwrap());
    assert!(snapshot.reload(V9).is_err() && prior.reload(V10).is_err());
    let old = backend.with_catalog(prior.clone());
    old.probe().await.unwrap();
    let mut rollback = Session::connect(&old).await.unwrap();
    assert!(compile(&prior, PREVIOUS, &[("@bag".into(), bag("[]"))]).is_err());
    let plan = compile(
        &prior,
        "SELECT Id FROM dbo.Orders WHERE PreviousOrderId IN (101,102) ORDER BY Id",
        &[],
    )
    .unwrap();
    read(&mut rollback, &plan, &ids(&[102, 103, 104])).await;
    step("done").await;
}
