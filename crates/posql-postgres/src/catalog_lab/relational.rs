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

pub(super) fn bound(catalog: &CatalogSnapshot, sql: &str, value: Option<i32>) -> QueryPlan {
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

async fn scalar_cache(pg: &mut Session, catalog: &CatalogSnapshot) {
    use Value::{BigInt, SmallInt};
    let r12 = |unit, count| {
        compile(
            catalog,
            "SELECT Id, CAST(Id AS bigint) AS Wide, COALESCE(Stock,@unit) AS Quantity,
         CASE WHEN Active = CAST(1 AS bit) THEN 1 ELSE 0 END AS State
         FROM dbo.Products WHERE Id <= @n ORDER BY Id",
            &[
                (
                    "@unit".to_owned(),
                    BindValue::new(Kind::SmallInt, SmallInt(unit)).unwrap(),
                ),
                ("@n".to_owned(), BindValue::Int(Some(count))),
            ],
        )
        .unwrap()
    };
    let small = r12(-1, 1);
    let big = r12(i16::MIN, 6);
    let first = [vec![Int(1), BigInt(1), SmallInt(-1), Int(0)]];
    let all = [i16::MIN, i16::MIN, -1, 0, i16::MAX, 2]
        .into_iter()
        .enumerate()
        .map(|(i, q)| {
            let id = i as i32 + 1;
            vec![
                Int(id),
                BigInt(i64::from(id)),
                SmallInt(q),
                Int(i32::from(matches!(id, 2 | 4))),
            ]
        })
        .collect::<Vec<_>>();
    let name = read(pg, &small, &first).await;
    for _ in 0..3 {
        assert_eq!(name, read(pg, &big, &all).await);
        assert_eq!(name, read(pg, &small, &first).await);
    }
    let plan = bound(
        catalog,
        "SELECT CASE WHEN Id > @n THEN 1 ELSE 2147483647+1 END AS Safe FROM dbo.Products WHERE Id=1",
        Some(0),
    );
    read(pg, &plan, &[vec![Int(1)]]).await;
    let after = read(pg, &small, &first).await;
    assert_ne!(after, name);
    let bad = bound(
        catalog,
        "SELECT CASE WHEN Id > @n THEN 1 ELSE 2147483647+1 END AS Safe FROM dbo.Products WHERE Id=1",
        Some(1),
    );
    assert_eq!(bad.sql, plan.sql);
    read(pg, &plan, &[vec![Int(1)]]).await;
    reject(pg, &bad).await;
    assert_eq!(
        pg.client
            .query_one("SHOW plan_cache_mode", &[])
            .await
            .unwrap()
            .get::<_, &str>(0),
        "auto"
    );
    read(pg, &plan, &[vec![Int(1)]]).await;
}

async fn averages(pg: &mut Session, catalog: &CatalogSnapshot) {
    use Value::Decimal;
    let r21 = "SELECT OrderId, AVG(Amount) AS Mean FROM dbo.Payments WHERE Id <= @n GROUP BY OrderId ORDER BY OrderId";
    let name = read(pg, &bound(catalog, r21, None), &[]).await;
    let expected = [
        vec![Null, Decimal(1_000_000)],
        vec![Int(101), Decimal(9_990_000)],
        vec![Int(102), Null],
        vec![Int(104), Decimal(3_336_667)],
    ];
    assert_eq!(
        name,
        read(pg, &bound(catalog, r21, Some(108)), &expected).await
    );
    read(
        pg,
        &query(
            catalog,
            "SELECT DISTINCT RegionId FROM dbo.Customers ORDER BY RegionId",
        ),
        &[vec![Null], vec![Int(10)], vec![Int(20)]],
    )
    .await;
    read(
        pg,
        &query(
            catalog,
            "SELECT AVG(Amount) AS A FROM dbo.Payments WHERE Id < 100",
        ),
        &[vec![Null]],
    )
    .await;
    reject(
        pg,
        &query(
            catalog,
            "SELECT AVG(Sku) AS A FROM dbo.Products WHERE Id <= 2",
        ),
    )
    .await;
}

async fn boundaries(backend: &Backend, pg: &mut Session, catalog: &CatalogSnapshot) {
    use Value::Decimal;
    step("boundaries").await;
    // Both signs exactly halfway between representable values at scale 6.
    read(pg,&query(catalog,"SELECT OrderId,COUNT(*) AS K,AVG(Amount) AS A FROM dbo.Payments WHERE OrderId >= 201 GROUP BY OrderId ORDER BY OrderId"),
         &[vec![Int(201),Int(20000),Decimal(1)],vec![Int(202),Int(20000),Decimal(-1)],vec![Int(203),Int(3),Decimal(-3_336_667)]]).await;
    read(
        pg,
        &query(
            catalog,
            "SELECT AVG(Quantity) AS A FROM dbo.OrderLines WHERE OrderId = 201",
        ),
        &[vec![Int(-1)]],
    )
    .await;
    for op in ["SUM", "AVG"] {
        reject(
            pg,
            &query(
                catalog,
                &format!("SELECT {op}(Quantity) AS A FROM dbo.OrderLines WHERE OrderId = 202"),
            ),
        )
        .await;
    }

    // A second catalog maps an exact NUMERIC(38,2) column. A large SUM
    // must overflow even if its quotient is representable. The second AVG
    // has a valid input total but overflows its output at scale 6.
    let source=LAB4.replace("{ id = 601",r#"{ id = 605, name = "Huge", column = "huge", pg = "numeric(38,2)", tds = "decimal(38,2)", nullable = true },
  { id = 601"#);
    let extended = Arc::new(catalog.reload(&source).unwrap());
    let larger = backend.clone().with_catalog(extended.clone());
    larger.probe().await.unwrap();
    let mut wide = Session::connect(&larger).await.unwrap();
    for sql in [
        "SELECT SUM(Huge) AS A FROM dbo.Payments WHERE OrderId = 201",
        "SELECT AVG(Huge) AS A FROM dbo.Payments WHERE OrderId = 201",
        "SELECT AVG(Huge) AS A FROM dbo.Payments WHERE OrderId = 202",
    ] {
        reject(&mut wide, &query(&extended, sql)).await;
    }
    read(
        &mut wide,
        &query(
            &extended,
            "SELECT SUM(Huge) AS A FROM dbo.Payments WHERE OrderId = 202",
        ),
        &[vec![Decimal(10i128.pow(34))]],
    )
    .await;
}

pub(super) async fn stream(pg: &mut Session, catalog: &CatalogSnapshot, sql: &str) {
    let full = bound(catalog, sql, Some(2000));
    let too_many = bound(catalog, sql, Some(2001));
    let first = bound(catalog, sql, Some(1001));
    let expected = (1..=1000).map(|n| vec![Int(n + 1000)]).collect::<Vec<_>>();
    read(pg, &full, &expected).await;
    let (result, rows) = execute(pg, &too_many).await;
    assert_eq!(result, Err(crate::TOO_LARGE));
    assert!(rows == expected);
    let before = read(pg, &first, &expected[..1]).await;
    // Stop the consumer on a saturated queue. Session rollback must leave
    // no cached statement and the next transaction must be usable.
    let (tx, mut rx) = tokio::sync::mpsc::channel(1);
    let (result, ()) = tokio::join!(pg.execute(&full, tx), async {
        assert!(rx.recv().await.as_deref() == Some(&[Int(1001)][..]));
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            while rx.is_empty() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        drop(rx);
    });
    assert_eq!(result, Err(crate::CLOSED));
    assert_ne!(before, read(pg, &first, &expected[..1]).await);
}

const UNION: &str = "SELECT PreviousOrderId AS K FROM dbo.Orders WHERE Id <= @n UNION SELECT OrderId AS Other FROM dbo.Payments WHERE Id <= @n ORDER BY K";

async fn sets(pg: &mut Session, catalog: &CatalogSnapshot) {
    use Value::{BigInt, SmallInt};
    for (op, expected) in [
        ("UNION", vec![Null, Int(101), Int(102), Int(104), Int(105)]),
        (
            "UNION ALL",
            vec![
                Null,
                Null,
                Null,
                Null,
                Int(101),
                Int(101),
                Int(101),
                Int(101),
                Int(102),
                Int(102),
                Int(104),
                Int(104),
                Int(104),
                Int(105),
            ],
        ),
        ("EXCEPT", vec![Int(105)]),
        ("INTERSECT", vec![Null, Int(101), Int(102)]),
    ] {
        let sql = UNION.replace("UNION", op);
        let empty = bound(catalog, &sql, None);
        let name = read(pg, &empty, &[]).await;
        let expected = expected.into_iter().map(|v| vec![v]).collect::<Vec<_>>();
        assert_eq!(
            name,
            read(pg, &bound(catalog, &sql, Some(108)), &expected).await
        );
        // Two repeated logical tables and asymmetric null-extension.
        let widen = format!(
            "SELECT Tier AS K,Sku FROM dbo.Products WHERE Id=1 {op} SELECT Stock AS H,Id FROM dbo.Products WHERE Id=1 ORDER BY K"
        );
        let q = query(catalog, &widen);
        let required = vec![SmallInt(0), BigInt(i64::MIN)];
        let expected = match op {
            "INTERSECT" => vec![],
            "EXCEPT" => vec![required],
            _ => vec![vec![Null, BigInt(1)], required],
        };
        assert_eq!(q.columns[0].nullable, op.starts_with("UNION"));
        read(pg, &q, &expected).await;
    }
    let single = query(
        catalog,
        "SELECT Amount AS K FROM dbo.Payments WHERE Id=101 UNION ALL SELECT LineTotal FROM dbo.OrderLines WHERE OrderId < 100 ORDER BY K",
    );
    read(pg, &single, &[vec![Value::Decimal(1000)]]).await;
    let mut bad = bound(catalog, UNION, None);
    let spec = bad.catalog.as_mut().unwrap();
    let posql_core::OutputOrigin::Computed { columns, .. } = &mut spec.outputs[0] else {
        unreachable!()
    };
    columns.reverse();
    reject(pg, &bad).await;
    let mut bad = bound(catalog, UNION, None);
    bad.catalog
        .as_mut()
        .unwrap()
        .dependencies
        .retain(|c| *c != (1, 602));
    reject(pg, &bad).await;
}

async fn many_sets(pg: &mut Session, catalog: &CatalogSnapshot) {
    // Both operands have more than 1,000 identical values before the late
    // different value. An accidental branch-local LIMIT would lose it.
    let sql = "SELECT OrderId AS K FROM dbo.Payments WHERE Id>1000 UNION SELECT OrderId FROM dbo.Payments WHERE Id>21000 ORDER BY K";
    read(
        pg,
        &query(catalog, sql),
        &[vec![Int(201)], vec![Int(202)], vec![Int(203)]],
    )
    .await;
    let first = "SELECT Id AS K FROM dbo.Payments WHERE Id>1000 AND Id<=1500 AND Id <= @n UNION ALL SELECT Id FROM dbo.Payments WHERE Id>1500 AND Id <= @n ORDER BY K";
    stream(pg, catalog, first).await;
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
        ("select_revoked", UNION),
        ("inherited_write", UNION),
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
    scalar_cache(&mut pg, &catalog).await;
    averages(&mut pg, &catalog).await;
    sets(&mut pg, &catalog).await;
    drift(&backend, &mut pg, &catalog).await;
    boundaries(&backend, &mut pg, &catalog).await;
    stream(&mut pg,&catalog,"SELECT p.Id FROM dbo.Orders o JOIN dbo.Payments p ON o.Id=p.OrderId WHERE p.Id > 1000 AND p.Id <= @n ORDER BY p.Id").await;
    many_sets(&mut pg, &catalog).await;
    step("done").await;
}
