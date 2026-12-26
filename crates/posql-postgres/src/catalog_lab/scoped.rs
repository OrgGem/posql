//! PG-95 and CACHE-95. The reader can observe real PG wire descriptions
//! independently of the compiler, including statements which produce no rows.
use super::*;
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
    let pg = Session::connect(&backend).await.unwrap();
    describe(&pg).await;
    step("done").await;
}
