//! PG-97. The independent fixture owner performs writes and DDL. All reads
//! below use TLS and the production adapter on one least-privileged session.
use super::*;

const LAB7: &str = include_str!("../../../posql-catalog/src/lab-v7.toml");
const EMPTY: &str = "SELECT Id, RegionId FROM dbo.Customers WHERE 0=1 ORDER BY Id";
const ANY: &str = "SELECT CASE WHEN EXISTS (SELECT 1 FROM dbo.Orders o WHERE
    o.CustomerId=@n) THEN CAST(1 AS bit) ELSE CAST(0 AS bit) END";
const GET: &str = "SELECT TOP(2) Id,Name,RegionId FROM dbo.Customers WHERE Id=@n";
const LINE: &str = "SELECT TOP(2) Quantity FROM dbo.OrderLines WHERE OrderId=@n AND LineNo=1";
const GROUP: &str = "SELECT o.CustomerId,COUNT(*) AS Lines FROM dbo.Orders o
    JOIN dbo.OrderLines l ON o.Id=l.OrderId GROUP BY o.CustomerId HAVING COUNT(*)>=@n
    ORDER BY o.CustomerId OFFSET 0 ROWS FETCH NEXT 2 ROWS ONLY";
const NAME: &str =
    r"SELECT Id FROM dbo.Customers WHERE Name IS NOT NULL AND Name LIKE @p ESCAPE N'\' ORDER BY Id";
const JOIN: &str = r"SELECT c.Id AS C,o.Id AS O FROM dbo.Customers c INNER JOIN dbo.Orders o
    ON c.Id=o.CustomerId WHERE c.Name IS NOT NULL AND c.Name LIKE @p ESCAPE N'\'
    ORDER BY c.Id,o.Id OFFSET 0 ROWS FETCH NEXT 8 ROWS ONLY";

async fn step(name: &'static str) {
    change_fixture("G97PG", name).await;
}

fn bound(catalog: &CatalogSnapshot, sql: &str, n: i32) -> QueryPlan {
    let plan = super::relational::bound(catalog, sql, Some(n));
    assert!(plan.catalog.as_ref().unwrap().read.is_some());
    plan
}

fn prefix(catalog: &CatalogSnapshot, sql: &str, pattern: &str) -> Result<QueryPlan, &'static str> {
    compile(
        catalog,
        sql,
        &[(
            "@p".to_owned(),
            BindValue::NVarChar {
                units: 50,
                value: Some(pattern.into()),
            },
        )],
    )
}

#[tokio::test]
#[ignore = "requires tests/clients/orm/pg97.py"]
async fn postgres_format_seven() {
    let catalog = Arc::new(CatalogSnapshot::parse(LAB7).unwrap());
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(env::var("PGPASSWORD").unwrap())
        .application_name("posql-catalog-v7");
    let ca = fs::read(env::var("POSQL_PG_CA").unwrap()).unwrap();
    let backend = Backend::new(config, Some(&ca))
        .unwrap()
        .with_catalog(catalog.clone());
    backend.probe().await.unwrap();
    let mut pg = Session::connect(&backend).await.unwrap();
    prefix_cache(&mut pg, &catalog).await;
    outcomes(&mut pg, &catalog).await;
    drift(&backend, &mut pg, &catalog).await;
    lifecycle(&mut pg, &catalog).await;
    step("done").await;
}

async fn prefix_cache(pg: &mut Session, catalog: &CatalogSnapshot) {
    step("text").await;
    let name = read(pg, &prefix(catalog, NAME, "no-match%").unwrap(), &[]).await;
    for (pattern, ids) in [
        (r"\%\_\[%", vec![10]),
        (r"\\%", vec![11]),
        ("😀%", vec![8]),
        ("Huế %", vec![4, 13]),
        ("Huế%", vec![2, 4, 13]),
        ("Hue\u{302}\u{301}%", vec![9]),
        ("hu%", vec![5]),
        ("%", (2..=13).collect()),
        (&format!("{}%", "A".repeat(49)), vec![12]),
    ] {
        let rows = ids.into_iter().map(|n| vec![Int(n)]).collect::<Vec<_>>();
        assert_eq!(
            name,
            read(pg, &prefix(catalog, NAME, pattern).unwrap(), &rows).await
        );
    }
    for bad in ["x%y%", r"x\", "a_%", &format!("{}%", "😀".repeat(25))] {
        assert!(prefix(catalog, NAME, bad).is_err());
    }
    assert_eq!(
        name,
        read(
            pg,
            &prefix(catalog, NAME, "Huế%").unwrap(),
            &[vec![Int(2)], vec![Int(4)], vec![Int(13)]]
        )
        .await
    );

    let join = prefix(catalog, JOIN, "Huế%").unwrap();
    let rows = [
        vec![Int(2), Int(102)],
        vec![Int(2), Int(103)],
        vec![Int(4), Int(106)],
    ];
    let name = read(pg, &join, &rows).await;
    step("rename").await;
    assert_eq!(name, read(pg, &join, &rows[..2]).await);
    step("undo").await;
    assert_eq!(name, read(pg, &join, &rows).await);
    // Simulate a faulty producer changing an input that is not projected.
    let mut malformed = join.clone();
    malformed
        .catalog
        .as_mut()
        .unwrap()
        .dependencies
        .retain(|&f| f != (0, 102));
    assert_eq!(reject(pg, &malformed).await, crate::MISMATCH);
    assert_ne!(name, read(pg, &join, &rows).await);
}

async fn outcomes(pg: &mut Session, catalog: &CatalogSnapshot) {
    let any = bound(catalog, ANY, 99);
    let first = read(pg, &any, &[vec![Bit(false)]]).await;
    assert_eq!(
        first,
        read(pg, &bound(catalog, ANY, 1), &[vec![Bit(true)]]).await
    );
    let mut missing = any.clone();
    missing.sql = format!("SELECT * FROM ({}) AS synthetic LIMIT 0", any.sql);
    assert_eq!(reject(pg, &missing).await, crate::MISMATCH);
    let get = |n| bound(catalog, GET, n);
    let first = read(pg, &get(99), &[]).await;
    for (id, name) in [(1, Null), (7, Text(String::new()))] {
        assert_eq!(
            first,
            read(pg, &get(id), &[vec![Int(id), name, Null]]).await
        );
    }
    let counted = bound(
        catalog,
        "SELECT c.Id,COUNT(CASE WHEN o.Id IS NOT NULL THEN 1 END) AS Orders
        FROM dbo.Customers c LEFT JOIN dbo.Orders o ON o.CustomerId=c.Id
        WHERE c.Id<=@n GROUP BY c.Id ORDER BY c.Id",
        5,
    );
    let rows = (1..=5)
        .zip([2, 2, 1, 1, 0])
        .map(|(id, n)| vec![Int(id), Int(n)])
        .collect::<Vec<_>>();
    read(pg, &counted, &rows).await;

    let grouped = bound(catalog, GROUP, 1);
    read(pg, &grouped, &[vec![Int(1), Int(3)], vec![Int(2), Int(3)]]).await;
    // Exercise the actual PG int8 -> int4 cast in the prepared query by
    // offsetting just this test's count, avoiding a two-billion-row fixture.
    let mut overflow = grouped;
    overflow.sql = overflow
        .sql
        .replacen("count(*)::integer", "(count(*)+2147483648)::integer", 1);
    assert!(overflow.sql.contains("2147483648"));
    let types = [const { tokio_postgres::types::Type::INT4 }; 3];
    let statement = pg
        .client
        .prepare_typed(&overflow.sql, &types)
        .await
        .unwrap();
    let err = pg
        .client
        .query(&statement, &[&1i32, &0i32, &2i32])
        .await
        .unwrap_err();
    assert_eq!(err.code(), Some(&SqlState::NUMERIC_VALUE_OUT_OF_RANGE));
    drop(statement);
    assert!(matches!(
        reject(pg, &overflow).await,
        "PostgreSQL query failed" | "PostgreSQL read failed"
    ));
}

async fn drift(backend: &Backend, pg: &mut Session, catalog: &CatalogSnapshot) {
    let empty = compile(catalog, EMPTY, &[]).unwrap();
    let absent = bound(catalog, ANY, 99);
    let hidden = prefix(catalog, JOIN, "missing%").unwrap();
    let lookup = bound(catalog, LINE, 101);
    let group = bound(catalog, GROUP, 9);
    let quantity = [vec![Int(1)]];
    for (label, plan, rows) in [
        ("empty_select", &empty, &[][..]),
        ("exists_select", &absent, &[vec![Bit(false)]][..]),
        ("prefix_type", &hidden, &[][..]),
        ("prefix_collation", &hidden, &[][..]),
        ("pk_missing", &lookup, &quantity),
        ("pk_order", &lookup, &quantity),
        ("fk_missing", &group, &[][..]),
        ("fk_unvalidated", &group, &[][..]),
        ("hidden_write", &group, &[][..]),
    ] {
        let name = read(pg, plan, rows).await;
        assert_eq!(name, read(pg, plan, rows).await);
        step(label).await;
        let mismatch = backend.probe().await.unwrap_err();
        assert_eq!(mismatch, "PostgreSQL schema or permissions mismatch");
        assert_eq!(reject(pg, plan).await, mismatch);
        assert_eq!(reject(pg, plan).await, mismatch);
        step("restore").await;
        backend.probe().await.unwrap();
        assert_ne!(name, read(pg, plan, rows).await);
    }

    let name = read(pg, &lookup, &quantity).await;
    step("oid").await;
    let changed = read(pg, &lookup, &quantity).await;
    assert_ne!(name, changed);
    assert_eq!(changed, read(pg, &lookup, &quantity).await);
    step("attnum").await;
    // The previous cached description refers to another physical column.
    assert_eq!(reject(pg, &lookup).await, crate::MISMATCH);
    assert_ne!(changed, read(pg, &lookup, &quantity).await);

    step("extra").await;
    let input=LAB7.replace("{ id = 501",r#"{ id = 506, name = "Extra", column = "extra", pg = "int4", tds = "int", nullable = true },
        { id = 501"#);
    let next = Arc::new(catalog.reload(&input).unwrap());
    assert_eq!(next.epoch(), catalog.epoch() + 1);
    let updated = bound(&next, LINE, 101);
    let backend = backend.clone().with_catalog(next);
    backend.probe().await.unwrap();
    let mut fresh = Session::connect(&backend).await.unwrap();
    read(&mut fresh, &updated, &quantity).await;
    reject(&mut fresh, &lookup).await;
    reject(pg, &updated).await;
    read(pg, &lookup, &quantity).await;
}

async fn lifecycle(pg: &mut Session, catalog: &CatalogSnapshot) {
    let empty = compile(catalog, EMPTY, &[]).unwrap();
    for signal in ["cancel", "timeout"] {
        step("lock").await;
        let token = pg.client.cancel_token();
        let tls = pg.tls.clone().unwrap();
        let ((result, rows), ()) = tokio::join!(execute(pg, &empty), async {
            step(signal).await;
            if signal == "cancel" {
                token.cancel_query(tls).await.unwrap();
            }
        });
        assert!(result.is_err() && rows.is_empty());
        step("unlock").await;
        read(pg, &empty, &[]).await;
    }
    step("many").await;
    let sql = "SELECT Id FROM dbo.Customers WHERE 1=1 AND Id>1000 AND Id<=@n ORDER BY Id";
    super::relational::stream(pg, catalog, sql).await;
    // Each row contains one ROW token and 11 nvarchar(50) payloads.
    let projection = (1..=11)
        .map(|n| format!("Name AS n{n}"))
        .collect::<Vec<_>>()
        .join(",");
    let sql = sql.replace("SELECT Id", &format!("SELECT {projection}"));
    let plan = bound(catalog, &sql, 2000);
    let (result, rows) = execute(pg, &plan).await;
    assert_eq!(result, Err(crate::TOO_LARGE));
    assert_eq!(rows.len(), crate::MAX_ROW_BYTES / (1 + 11 * 102));
    read(pg, &empty, &[]).await;
}
