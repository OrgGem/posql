//! PG-95 and CACHE-95. The reader can observe real PG wire descriptions
//! independently of the compiler, including statements which produce no rows.
use super::relational::{bound, stream};
mod plans;

use super::*;
use posql_core::{ScopeField, ScopeSource, ScopeUse};
use tokio_postgres::types::Type;

const LAB5: &str = include_str!("../../../posql-catalog/src/lab-v5.toml");

async fn step(name: &'static str) {
    change_fixture("G95PG", name).await;
}

async fn describe(pg: &Session) {
    let row = pg
        .client
        .query_one(
            "SELECT 'public.orders'::regclass::oid, 'public.shipments'::regclass::oid",
            &[],
        )
        .await
        .unwrap();
    let order = (Some(row.get::<_, u32>(0)), Some(1));
    let shipment = (Some(row.get::<_, u32>(1)), Some(2));
    let computed = (None, None);
    let samples = [
        ("SELECT o.order_id,
              (SELECT s.delivered_day FROM ONLY public.shipments s WHERE s.order_id=o.order_id),
              (SELECT count(*)::int4 FROM ONLY public.shipments s WHERE s.order_id=o.order_id),
              (SELECT max(s.delivered_day) FROM ONLY public.shipments s WHERE s.order_id=o.order_id)
          FROM ONLY public.orders o WHERE o.order_id > 101 AND o.order_id <= $1",
         vec![order,computed,computed,computed], 5),
        ("WITH x AS (SELECT s.order_id,max(s.delivered_day) AS last_day
                       FROM ONLY public.shipments s GROUP BY s.order_id)
          SELECT x.order_id,x.last_day FROM x WHERE x.order_id <= $1",
         vec![shipment,computed], 4),
        ("WITH x AS (SELECT s.order_id FROM ONLY public.shipments s WHERE s.delivered_day IS NOT NULL),
              y AS (SELECT x.order_id,count(*)::int4 AS delivered FROM x GROUP BY x.order_id)
          SELECT y.order_id,y.delivered FROM y WHERE y.order_id <= $1",
         vec![shipment,computed], 3),
    ];
    for (sql, expected, rows) in samples {
        let stmt = pg.client.prepare(sql).await.unwrap();
        let actual: Vec<_> = stmt
            .columns()
            .iter()
            .map(|c| {
                assert_eq!(c.type_(), &Type::INT4);
                assert_eq!(c.type_modifier(), -1);
                (c.table_oid(), c.column_id())
            })
            .collect();
        assert_eq!(actual, expected);
        for (n, wanted) in [(100i32, 0), (106, rows)] {
            assert_eq!(pg.client.query(&stmt, &[&n]).await.unwrap().len(), wanted);
        }
    }
}

#[tokio::test]
#[ignore = "requires tests/clients/orm/pg95.py"]
async fn postgres_format_five() {
    let catalog = Arc::new(CatalogSnapshot::parse(LAB5).unwrap());
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(env::var("PGPASSWORD").unwrap())
        .application_name("posql-catalog-v5");
    let ca = fs::read(env::var("POSQL_PG_CA").unwrap()).unwrap();
    let backend = Backend::new(config, Some(&ca))
        .unwrap()
        .with_catalog(catalog.clone());
    backend.probe().await.unwrap();
    let mut pg = Session::connect(&backend).await.unwrap();
    if env::var("G95_PLANS").unwrap() == "1" {
        plans::diagnose(&mut pg, &catalog).await;
        step("done").await;
        return;
    }
    describe(&pg).await;
    if env::var("G95_DESCRIBE").unwrap() == "0" {
        scoped_reads(&backend, &mut pg, &catalog).await;
        drift(&backend, &mut pg, &catalog).await;
    }
    step("done").await;
}

const EXISTS: &str = "SELECT o.Id FROM dbo.Orders o WHERE o.Id<=@n AND EXISTS (
 SELECT 1 FROM dbo.Shipments s WHERE s.OrderId=o.Id AND s.DeliveredDay IS NOT NULL) ORDER BY o.Id";
const REVERSE: &str = "SELECT s.OrderId FROM dbo.Shipments s WHERE s.DeliveredDay IS NOT NULL
 AND EXISTS (SELECT 1 FROM dbo.Orders o WHERE s.OrderId=o.Id AND o.Id<=@n) ORDER BY s.OrderId";
const QUANTITY: &str =
    "SELECT o.Id,(SELECT l.Quantity FROM dbo.OrderLines l WHERE l.OrderId=o.Id) AS Q
 FROM dbo.Orders o WHERE o.Id=@n";
const COUNT: &str = "SELECT o.Id,(SELECT COUNT(*) FROM dbo.Shipments s WHERE s.OrderId=o.Id) AS N
 FROM dbo.Orders o WHERE o.Id<=@n ORDER BY o.Id";
const CTE: &str = include_str!("../../../../docs/g9.5/cte.sql");

async fn scoped_reads(backend: &Backend, pg: &mut Session, catalog: &CatalogSnapshot) {
    let rows = [vec![Int(101)], vec![Int(104)], vec![Int(106)]];
    let forward = bound(catalog, EXISTS, Some(106));
    let reverse = bound(catalog, REVERSE, Some(106));
    let mut other = Session::connect(backend).await.unwrap();
    let (a, b) = tokio::join!(read(pg, &forward, &rows), read(&mut other, &reverse, &rows));
    let (c, d) = tokio::join!(read(pg, &reverse, &rows), read(&mut other, &forward, &rows));
    assert_ne!(a, c);
    assert_ne!(b, d);
    drop(other);
    let name = read(pg, &forward, &rows).await;
    for (n, len) in [(Some(102), 1), (None, 0), (Some(106), 3)] {
        assert_eq!(
            name,
            read(pg, &bound(catalog, EXISTS, n), &rows[..len]).await
        );
    }

    let empty = bound(catalog, EXISTS, None);
    for wrong in ["customer_id", "order_id+0", "NULL::int4", "order_id::int8"] {
        let mut bad = empty.clone();
        bad.sql = format!("SELECT {wrong} FROM ONLY public.orders WHERE order_id<=$1 AND $2=1");
        reject(pg, &bad).await;
    }
    let mut bad = empty.clone();
    let graph = bad.catalog.as_mut().unwrap().scoped.as_mut().unwrap();
    if let ScopeUse::Child { edge, .. } = &mut graph.scopes[1].usage {
        edge.from.1 = 703; // valid dependency, not the mapped FK
    }
    reject(pg, &bad).await;
    let mut bad = empty.clone();
    bad.catalog
        .as_mut()
        .unwrap()
        .scoped
        .as_mut()
        .unwrap()
        .scopes[1]
        .source = ScopeSource::Table(0);
    reject(pg, &bad).await;

    for (n, q) in [(104, Null), (102, Int(1))] {
        read(pg, &bound(catalog, QUANTITY, Some(n)), &[vec![Int(n), q]]).await;
    }
    let multiple = bound(catalog, QUANTITY, Some(101));
    let error = pg
        .client
        .query(&multiple.sql, &[&101i32])
        .await
        .unwrap_err();
    assert_eq!(error.code(), Some(&SqlState::CARDINALITY_VIOLATION));
    reject(pg, &multiple).await;
    read(
        pg,
        &bound(catalog, QUANTITY, Some(102)),
        &[vec![Int(102), Int(1)]],
    )
    .await;

    let count = bound(catalog, COUNT, Some(103));
    read(
        pg,
        &count,
        &[
            vec![Int(101), Int(2)],
            vec![Int(102), Int(1)],
            vec![Int(103), Int(0)],
        ],
    )
    .await;
    read(pg, &bound(catalog, COUNT, None), &[]).await;
    // Simulated COUNT values. No scan over two billion rows.
    for value in ["NULL::int4", "-1::int4", "2147483648::int8::int4"] {
        let mut bad = count.clone();
        bad.sql = format!("SELECT order_id,{value} FROM ONLY public.orders WHERE order_id<=$1");
        if value.starts_with("214") {
            assert_eq!(
                pg.client
                    .query(&bad.sql, &[&103i32])
                    .await
                    .unwrap_err()
                    .code(),
                Some(&SqlState::NUMERIC_VALUE_OUT_OF_RANGE)
            );
        }
        reject(pg, &bad).await;
    }
    cte_reads(pg, catalog).await;
}

async fn cte_reads(pg: &mut Session, catalog: &CatalogSnapshot) {
    let (t1, t2) = CTE
        .strip_prefix("-- T1")
        .unwrap()
        .split_once("-- T2")
        .unwrap();
    read(
        pg,
        &bound(catalog, t1, Some(102)),
        &[vec![Int(101), Int(5)], vec![Int(102), Null]],
    )
    .await;
    let totals = bound(catalog, t2, Some(104));
    let name = read(
        pg,
        &totals,
        &[vec![Int(101), Int(1)], vec![Int(104), Int(1)]],
    )
    .await;
    let empty = bound(catalog, t2, None);
    assert_eq!(name, read(pg, &empty, &[]).await);
    for bad_source in [ScopeSource::Table(0), ScopeSource::Cte(2)] {
        let mut bad = empty.clone();
        bad.catalog
            .as_mut()
            .unwrap()
            .scoped
            .as_mut()
            .unwrap()
            .scopes[1]
            .source = bad_source;
        reject(pg, &bad).await;
    }
    let mut bad = empty.clone();
    bad.catalog
        .as_mut()
        .unwrap()
        .scoped
        .as_mut()
        .unwrap()
        .scopes[2]
        .inputs
        .push(ScopeField::Cte(2));
    reject(pg, &bad).await;
    for (bad_id, bad_sum) in [
        ("order_id+0", "0"),
        ("shipment_id", "0"),
        ("order_id", "shipment_id"),
    ] {
        let mut bad = empty.clone();
        bad.sql =
            format!("SELECT {bad_id},{bad_sum} FROM ONLY public.shipments WHERE order_id<=$1");
        reject(pg, &bad).await;
    }
    let mut negative = totals.clone();
    negative.sql = "SELECT order_id,-1::int4 FROM ONLY public.shipments WHERE order_id<=$1".into();
    reject(pg, &negative).await;
}

async fn drift(backend: &Backend, pg: &mut Session, catalog: &CatalogSnapshot) {
    let empty = bound(catalog, EXISTS, None);
    for name in [
        "key_removed",
        "not_valid",
        "wrong_target",
        "wrong_type",
        "select_revoked",
        "inherited_write",
    ] {
        read(pg, &empty, &[]).await;
        step(name).await;
        assert!(backend.probe().await.is_err());
        reject(pg, &empty).await;
        step("restore").await;
        backend.probe().await.unwrap();
        read(pg, &empty, &[]).await;
    }
    let rows = [vec![Int(101)], vec![Int(104)], vec![Int(106)]];
    let p = bound(catalog, EXISTS, Some(106));
    let before = read(pg, &p, &rows).await;
    step("replace").await;
    backend.probe().await.unwrap();
    let after = read(pg, &p, &rows).await;
    assert_ne!(before, after);
    assert_eq!(after, read(pg, &p, &rows).await);
    cte_reads(pg, catalog).await;

    step("add").await;
    let input=LAB5.replace("{ id = 701",r#"{ id = 704, name = "Extra", column = "extra", pg = "int4", tds = "int", nullable = true },
        { id = 701"#);
    let updated = Arc::new(catalog.reload(&input).unwrap());
    assert_eq!(updated.epoch(), catalog.epoch() + 1);
    let next = bound(&updated, EXISTS, Some(106));
    assert_eq!(next.sql, p.sql);
    let newer = backend.clone().with_catalog(updated);
    newer.probe().await.unwrap();
    let mut fresh = Session::connect(&newer).await.unwrap();
    read(&mut fresh, &next, &rows).await;
    reject(pg, &next).await;
    reject(&mut fresh, &p).await;
    read(&mut fresh, &next, &rows).await;
    read(pg, &p, &rows).await;
    drop(fresh);

    step("many").await;
    stream(
        pg,
        catalog,
        "SELECT s.Id FROM dbo.Shipments s WHERE s.Id>1000 AND s.Id<=@n
        AND EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.Id=s.OrderId) ORDER BY s.Id",
    )
    .await;
}
