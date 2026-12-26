//! Production read adapter on an isolated format 4 database. All DDL and
//! grants are the responsibility of the Python fixture owner.
use super::*;

const LAB4: &str = include_str!("../../../posql-catalog/src/lab-v4.toml");
const SELF: &str = "SELECT o.Id, p.Id AS PriorId FROM dbo.Orders o LEFT JOIN dbo.Orders p
 ON o.PreviousOrderId=p.Id WHERE o.Id <= @n ORDER BY o.Id";
const PAYMENTS: &str = "SELECT p.Id FROM dbo.Orders o INNER JOIN dbo.Payments p
 ON p.OrderId=o.Id WHERE p.Id <= @n ORDER BY p.Id";
const LINES: &str = "SELECT l.LineNo FROM dbo.OrderLines l INNER JOIN dbo.Orders o
 ON l.OrderId=o.Id WHERE o.Id <= @n ORDER BY l.LineNo";

async fn step(name: &'static str) {
    change_fixture("G94PG", name).await;
}

fn bound(catalog: &CatalogSnapshot, sql: &str, value: Option<i32>) -> QueryPlan {
    compile(catalog, sql, &[("@n".into(), BindValue::Int(value))])
        .unwrap_or_else(|err| panic!("failed to compile fixture {sql} with {err}"))
}

async fn joins(backend: &Backend, pg: &mut Session, catalog: &CatalogSnapshot) {
    let mut other = Session::connect(backend).await.unwrap();
    let forward = bound(catalog, PAYMENTS, Some(102));
    let backward = bound(
        catalog,
        "SELECT p.Id FROM dbo.Payments p INNER JOIN dbo.Orders o
 ON o.Id=p.OrderId WHERE p.Id <= @n ORDER BY p.Id",
        Some(102),
    );
    let ids = [vec![Int(101)], vec![Int(102)]];
    let (first, second) = tokio::join!(read(pg, &forward, &ids), read(&mut other, &backward, &ids));
    let (a, b) = tokio::join!(read(pg, &backward, &ids), read(&mut other, &forward, &ids));
    assert_ne!(first, a);
    assert_ne!(second, b);
    drop(other);

    for (keyword, filter, expected) in [
        ("RIGHT", "", 8),
        ("FULL", "", 11),
        ("LEFT", " AND p.Id<=102", 7),
        ("LEFT", " WHERE p.Id<=102", 2),
    ] {
        let sql = format!(
            "SELECT o.Id AS Oid, p.Id AS Pid FROM dbo.Orders o {keyword} JOIN dbo.Payments p ON p.OrderId=o.Id{filter}"
        );
        let plan = compile(catalog, &sql, &[]).unwrap();
        let (result, rows) = execute(pg, &plan).await;
        assert_eq!(result, Ok(expected));
        if keyword == "FULL" {
            assert_eq!(rows.iter().filter(|r| r[0] == Null).count(), 2);
            assert_eq!(rows.iter().filter(|r| r[1] == Null).count(), 3);
        }
    }
}

async fn cache(pg: &mut Session, catalog: &CatalogSnapshot) {
    let plan = bound(catalog, SELF, Some(102));
    let rows = [vec![Int(101), Null], vec![Int(102), Int(101)]];
    let name = read(pg, &plan, &rows).await;
    assert_eq!(
        name,
        read(pg, &bound(catalog, SELF, Some(101)), &rows[..1]).await
    );
    let empty = bound(catalog, SELF, None);
    assert_eq!(name, read(pg, &empty, &[]).await);
    let statement = pg
        .client
        .query_one(
            "SELECT generic_plans,custom_plans FROM pg_prepared_statements WHERE name=$1",
            &[&name],
        )
        .await
        .unwrap();
    assert_eq!(
        (statement.get::<_, i64>(0), statement.get::<_, i64>(1)),
        (3, 0)
    );

    // Check both the logical descriptor and the real PG RowDescription on
    // empty reads. No row decoder is available to catch incorrect metadata.
    let mut invalid = empty.clone();
    invalid.columns[1].nullable = false;
    reject(pg, &invalid).await;
    let mut invalid = empty.clone();
    let spec = invalid.catalog.as_mut().unwrap();
    spec.dependencies.retain(|input| *input != (0, 403));
    reject(pg, &invalid).await;
    let mut invalid = empty.clone();
    let edge = &mut invalid
        .catalog
        .as_mut()
        .unwrap()
        .relation
        .as_mut()
        .unwrap()
        .joins[0];
    std::mem::swap(&mut edge.from, &mut edge.to);
    reject(pg, &invalid).await;
    let mut invalid = empty.clone();
    invalid.sql = empty
        .sql
        .replacen(r#"t0."order_id""#, r#"t0."customer_id""#, 1);
    assert_ne!(invalid.sql, empty.sql);
    reject(pg, &invalid).await;
    let mut invalid = bound(catalog, PAYMENTS, None);
    invalid.sql = invalid
        .sql
        .replacen(r#"t1."payment_id""#, r#"t0."order_id""#, 1);
    reject(pg, &invalid).await;
    let mut long = plan;
    long.sql.push_str(&" ".repeat(8192));
    for _ in 0..2 {
        let (result, got) = execute(pg, &long).await;
        assert_eq!(result, Ok(2));
        assert!(rows == got.as_slice());
        assert!(
            pg.client
                .query_one(
                    "SELECT NOT EXISTS (SELECT FROM pg_prepared_statements WHERE statement=$1)",
                    &[&long.sql]
                )
                .await
                .unwrap()
                .get::<_, bool>(0)
        );
    }
    assert_eq!(
        pg.client
            .query_one("SHOW plan_cache_mode", &[])
            .await
            .unwrap()
            .get::<_, &str>(0),
        "auto"
    );
}

fn query(catalog: &CatalogSnapshot, sql: &str) -> QueryPlan {
    compile(catalog, sql, &[]).unwrap_or_else(|e| panic!("cannot compile fixture {sql} with {e}"))
}

async fn groups(pg: &mut Session, catalog: &CatalogSnapshot) {
    use Value::Decimal;
    let sums = "SELECT OrderId,COALESCE(SUM(Quantity),0) AS Units, COALESCE(SUM(LineTotal),0.0) AS Total, MIN(Quantity) AS Low, MAX(Quantity) AS High FROM dbo.OrderLines WHERE OrderId <= @n GROUP BY OrderId ORDER BY OrderId";
    let empty = bound(catalog, sums, None);
    let name = read(pg, &empty, &[]).await;
    let expected = [
        vec![Int(101), Int(3), Decimal(1998), Int(1), Int(2)],
        vec![Int(102), Int(1), Decimal(1000), Int(1), Int(1)],
        vec![Int(103), Int(4), Decimal(-1020), Int(1), Int(3)],
    ];
    assert_eq!(
        name,
        read(pg, &bound(catalog, sums, Some(103)), &expected).await
    );
    let mut wrong = empty.clone();
    wrong.sql = empty.sql.replace("numeric(38,2)", "numeric(38,3)");
    assert_ne!(wrong.sql, empty.sql);
    reject(pg, &wrong).await;
    let mut nonzero = empty.clone();
    nonzero.catalog.as_mut().unwrap().params[0] = BindValue::Int(Some(1));
    reject(pg, &nonzero).await;

    for (sql, expected) in [
        (
            "SELECT COUNT(*) AS C, COUNT(Amount) AS K, SUM(Amount) AS S, MIN(Amount) AS L, MAX(Amount) AS H FROM dbo.Payments WHERE Id < 100",
            vec![vec![Int(0), Int(0), Null, Null, Null]],
        ),
        (
            "SELECT COUNT(*) FROM dbo.Payments WHERE Id < 100 GROUP BY OrderId",
            vec![],
        ),
        (
            "SELECT COUNT(*) FROM dbo.Payments HAVING COUNT(*) > 8",
            vec![],
        ),
        (
            "SELECT COUNT(*) FROM dbo.Payments GROUP BY OrderId ORDER BY OrderId",
            vec![vec![Int(2)], vec![Int(2)], vec![Int(1)], vec![Int(3)]],
        ),
        (
            "SELECT CustomerId, COUNT(*) AS Orders FROM dbo.Orders GROUP BY CustomerId HAVING COUNT(*) >= 2 ORDER BY CustomerId",
            vec![vec![Int(1), Int(2)], vec![Int(2), Int(2)]],
        ),
        (
            "SELECT o.Id,COUNT(*) AS C,COUNT(p.Amount) AS Paid,MAX(p.Amount) AS High FROM dbo.Orders o LEFT JOIN dbo.Payments p ON o.Id=p.OrderId GROUP BY o.Id HAVING COUNT(p.Id) > 0 ORDER BY o.Id",
            vec![
                vec![Int(101), Int(2), Int(2), Decimal(1000)],
                vec![Int(102), Int(1), Int(0), Null],
                vec![Int(104), Int(3), Int(3), Decimal(800)],
            ],
        ),
        (
            "SELECT CAST(CustomerId AS bigint) AS K, COUNT(*) AS C FROM dbo.Orders GROUP BY CustomerId HAVING MAX(Id) >= 105 ORDER BY CustomerId",
            vec![
                vec![Value::BigInt(1), Int(2)],
                vec![Value::BigInt(4), Int(1)],
            ],
        ),
    ] {
        read(pg, &query(catalog, sql), &expected).await;
    }
    // Simulate COUNT(*) overflow, not a two-billion row fixture. Keep the
    // cast inside the aggregate expression as generated for SELECT/HAVING.
    for sql in [
        "SELECT COUNT(*) FROM dbo.Orders",
        "SELECT CustomerId FROM dbo.Orders GROUP BY CustomerId HAVING COUNT(*) > 0",
    ] {
        let mut overflow = query(catalog, sql);
        assert!(overflow.sql.contains("count(*)::integer"));
        overflow.sql = overflow
            .sql
            .replace("count(*)::integer", "(count(*)+2147483648)::integer");
        reject(pg, &overflow).await;
    }
    let by_key = query(
        catalog,
        "SELECT CustomerId,COUNT(*) AS C FROM dbo.Orders GROUP BY CustomerId",
    );
    for fake in ["NULL::integer", "(-1)::integer"] {
        let mut wrong = by_key.clone();
        wrong.sql = by_key.sql.replace("count(*)::integer", fake);
        reject(pg, &wrong).await;
    }
    reject(
        pg,
        &query(
            catalog,
            "SELECT SUM(Sku) AS Total FROM dbo.Products WHERE Id <= 2",
        ),
    )
    .await;
}

async fn drift(backend: &Backend, pg: &mut Session, catalog: &CatalogSnapshot) {
    for (name, sql) in [
        ("key_removed", LINES),
        ("key_order", LINES),
        ("not_valid", LINES),
        ("false_self", SELF),
        ("wrong_target", PAYMENTS),
        ("wrong_check", PAYMENTS),
        ("scale", PAYMENTS),
        ("select_revoked", PAYMENTS),
        ("inherited_write", PAYMENTS),
    ] {
        let empty = bound(catalog, sql, None);
        read(pg, &empty, &[]).await;
        step(name).await;
        assert!(backend.probe().await.is_err());
        reject(pg, &empty).await;
        step("restore").await;
        backend.probe().await.unwrap();
        read(pg, &empty, &[]).await;
    }
    let plan = bound(catalog, PAYMENTS, Some(102));
    let ids = [vec![Int(101)], vec![Int(102)]];
    let old = read(pg, &plan, &ids).await;
    step("replace").await;
    backend.probe().await.unwrap();
    let new = read(pg, &plan, &ids).await;
    assert_ne!(old, new);
    assert_eq!(new, read(pg, &plan, &ids).await);

    step("add").await;
    let input=LAB4.replace("{ id = 601",r#"{ id = 604, name = "Extra", column = "extra", pg = "int4", tds = "int", nullable = true },
  { id = 601"#);
    let updated = Arc::new(catalog.reload(&input).unwrap());
    assert_eq!(updated.epoch(), catalog.epoch() + 1);
    let newer = backend.clone().with_catalog(updated.clone());
    newer.probe().await.unwrap();
    let mut fresh = Session::connect(&newer).await.unwrap();
    let next = bound(&updated, PAYMENTS, Some(102));
    assert_eq!(next.sql, plan.sql);
    read(&mut fresh, &next, &ids).await;
    reject(pg, &next).await;
    reject(&mut fresh, &plan).await;
    read(pg, &plan, &ids).await;
    read(&mut fresh, &next, &ids).await;
}

#[tokio::test]
#[ignore = "requires tests/clients/orm/pg94.py"]
async fn postgres_format_four() {
    let catalog = Arc::new(CatalogSnapshot::parse(LAB4).unwrap());
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(env::var("PGPASSWORD").unwrap())
        .application_name("posql-catalog-v4");
    let ca = fs::read(env::var("POSQL_PG_CA").unwrap()).unwrap();
    let backend = Backend::new(config, Some(&ca))
        .unwrap()
        .with_catalog(catalog.clone());
    backend.probe().await.unwrap();
    let mut pg = Session::connect(&backend).await.unwrap();
    joins(&backend, &mut pg, &catalog).await;
    cache(&mut pg, &catalog).await;
    groups(&mut pg, &catalog).await;
    drift(&backend, &mut pg, &catalog).await;
    step("done").await;
}
