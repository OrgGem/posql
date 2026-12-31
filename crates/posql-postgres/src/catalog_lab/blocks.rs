//! The fixture owner changes permissions, schema and data in a separate
//! connection. Reads and statement identity checks use the production adapter.
use super::*;
use posql_core::{BlockField, BlockSource, BlockValue, OutputOrigin, PageBounds};
use relational::bound;

const LAB8: &str = include_str!("../../../posql-catalog/src/lab-v8.toml");
const LAB7: &str = include_str!("../../../posql-catalog/src/lab-v7.toml");
const PAGE: &str = "SELECT p.Id,p.RegionId,o.Id,o.CustomerId,o.PreviousOrderId
    FROM (SELECT c.Id,c.RegionId FROM dbo.Customers c ORDER BY c.Id
          OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY) p
    LEFT JOIN dbo.Orders o ON p.Id=o.CustomerId ORDER BY p.Id,o.Id DESC";
const LINES: &str = "SELECT p.K,l.LineNo
    FROM (SELECT TOP(@n) q.Id AS K FROM dbo.Orders q ORDER BY q.Id) p
    LEFT JOIN dbo.OrderLines l ON l.OrderId=p.K WHERE l.Quantity>=1 ORDER BY p.K,l.LineNo";
const FILTER: &str = "SELECT c.Id,t.Id FROM dbo.Customers c LEFT JOIN
    (SELECT o.Id,o.CustomerId FROM dbo.Orders o WHERE o.Id>=@floor) t
    ON t.CustomerId=c.Id WHERE c.Id<=@n ORDER BY c.Id,t.Id DESC";
const SCALAR: &str = "SELECT a.Id,
    (SELECT COUNT(*) FROM dbo.Shipments b WHERE b.OrderId=a.Id) AS N,
    (SELECT TOP(1) b.DeliveredDay FROM dbo.Shipments b WHERE a.Id=b.OrderId ORDER BY b.Id DESC) AS LatestDay
    FROM dbo.Orders a ORDER BY a.Id";

async fn step(name: &'static str) {
    change_fixture("G98PG", name).await;
}

fn page(catalog: &CatalogSnapshot, skip: i32, take: i32) -> QueryPlan {
    let plan = compile(
        catalog,
        PAGE,
        &[
            ("@take".into(), BindValue::Int(Some(take))),
            ("@skip".into(), BindValue::Int(Some(skip))),
        ],
    )
    .unwrap();
    assert_eq!(
        plan.catalog.as_ref().unwrap().params,
        [BindValue::Int(Some(skip)), BindValue::Int(Some(take))]
    );
    plan
}

#[tokio::test]
#[ignore = "requires tests/clients/orm/pg98.py"]
async fn postgres_format_eight() {
    let snapshot = Arc::new(CatalogSnapshot::parse(LAB8).unwrap());
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(env::var("PGPASSWORD").unwrap())
        .application_name("posql-catalog-v8");
    let ca = fs::read(env::var("POSQL_PG_CA").unwrap()).unwrap();
    let backend = Backend::new(config, Some(&ca))
        .unwrap()
        .with_catalog(snapshot.clone());
    backend.probe().await.unwrap();
    let mut pg = Session::connect(&backend).await.unwrap();
    metadata(&mut pg, &snapshot).await;
    pages(&mut pg, &snapshot).await;
    drift(&backend, &mut pg, &snapshot).await;
    scalars(&mut pg, &snapshot).await;
    lifecycle(&mut pg, &snapshot).await;
    drop(pg);
    // A fresh session pinned to v7 on exactly the same database.
    let old = Arc::new(CatalogSnapshot::parse(LAB7).unwrap());
    assert!(snapshot.reload(LAB7).is_err() && old.reload(LAB8).is_err());
    let prior = backend.with_catalog(old.clone());
    prior.probe().await.unwrap();
    let mut rollback = Session::connect(&prior).await.unwrap();
    assert!(compile(&old, SCALAR, &[]).is_err());
    let p = compile(
        &old,
        "SELECT Id FROM dbo.Customers WHERE Id<=1 ORDER BY Id",
        &[],
    )
    .unwrap();
    read(&mut rollback, &p, &[vec![Int(1)]]).await;
    step("done").await;
}

async fn metadata(pg: &mut Session, snapshot: &CatalogSnapshot) {
    let self_join = compile(
        snapshot,
        "SELECT o.Id,p.Id FROM dbo.Orders o LEFT JOIN dbo.Orders p
         ON p.Id=o.PreviousOrderId WHERE o.Id<=103 ORDER BY o.Id",
        &[],
    )
    .unwrap();
    assert_eq!(
        self_join
            .catalog
            .as_ref()
            .unwrap()
            .blocks
            .as_ref()
            .unwrap()
            .tables,
        [40, 40]
    );
    read(
        pg,
        &self_join,
        &[
            vec![Int(101), Null],
            vec![Int(102), Int(101)],
            vec![Int(103), Int(101)],
        ],
    )
    .await;
    let chain = compile(
        snapshot,
        "SELECT o.Id,c.Id,r.Id,r.Active FROM dbo.Orders o INNER JOIN dbo.Customers c
        ON o.CustomerId=c.Id LEFT JOIN dbo.Regions r ON c.RegionId=r.Id
        WHERE o.Id<=104 ORDER BY o.Id",
        &[],
    )
    .unwrap();
    assert_eq!(
        chain
            .columns
            .iter()
            .map(|c| (c.name.as_str(), c.nullable))
            .collect::<Vec<_>>(),
        [("Id", false), ("Id", false), ("Id", true), ("Active", true)]
    );
    read(
        pg,
        &chain,
        &[
            vec![Int(101), Int(1), Null, Null],
            vec![Int(102), Int(2), Int(10), Bit(true)],
            vec![Int(103), Int(2), Int(10), Bit(true)],
            vec![Int(104), Int(3), Int(20), Bit(false)],
        ],
    )
    .await;
    step("metadata").await;
}

async fn pages(pg: &mut Session, snapshot: &CatalogSnapshot) {
    let empty = page(snapshot, 9, 2);
    let first = page(snapshot, 0, 1);
    let original = [
        vec![Int(1), Null, Int(105), Int(1), Null],
        vec![Int(1), Null, Int(101), Int(1), Null],
    ];
    let name = read(pg, &empty, &[]).await;
    assert_eq!(name, read(pg, &first, &original).await);
    step("move_child").await;
    assert_eq!(name, read(pg, &first, &original[1..]).await);
    step("undo_child").await;
    assert_eq!(name, read(pg, &first, &original).await);
    let counts = pg
        .client
        .query_one(
            "SELECT generic_plans,custom_plans FROM pg_prepared_statements WHERE name=$1",
            &[&name],
        )
        .await
        .unwrap();
    assert_eq!((counts.get::<_, i64>(0), counts.get::<_, i64>(1)), (4, 0));
    for swap in [true, false] {
        let (floor, n) = (BindValue::Int(Some(107)), BindValue::Int(Some(2)));
        let mut args = [("@n".into(), n.clone()), ("@floor".into(), floor.clone())];
        if swap {
            args.reverse();
        }
        let filter = compile(snapshot, FILTER, &args).unwrap();
        assert_eq!(filter.catalog.as_ref().unwrap().params, [floor, n]);
        read(pg, &filter, &[vec![Int(1), Null], vec![Int(2), Null]]).await;
    }
    assert_ne!(name, read(pg, &empty, &[]).await);
    for mutation in 0..12 {
        let mut bad = empty.clone();
        let spec = bad.catalog.as_mut().unwrap();
        let blocks = &mut spec.blocks.as_mut().unwrap().blocks;
        match mutation {
            0 => spec.blocks = None,
            1 => {
                spec.outputs[0] = OutputOrigin::Mapped {
                    occurrence: 0,
                    column_id: 101,
                }
            }
            2 => spec.outputs.swap(0, 2),
            3 => blocks[0].sources[1] = BlockSource::Base(0),
            4 => blocks[1].bounds = Some(PageBounds::OffsetFetch { skip: 2, take: 1 }),
            5 => {
                let join = &mut blocks[0].joins[0];
                std::mem::swap(&mut join.from, &mut join.to);
            }
            6 => blocks[0].order.truncate(1),
            7 => {
                bad.columns[2].nullable = false;
                blocks[0].outputs[2].column.nullable = false;
            }
            8 => blocks[0].order[0].descending = true,
            9 => blocks[0].outputs[0].value = BlockValue::Field(BlockField::Derived(1, 255)),
            10 => spec.dependencies.retain(|&d| d != (1, 402)),
            // Attempt to give each Id the other's physical origin. The
            // RowDescription must catch a swap even when the page is empty.
            _ => {
                let (prefix, tail) = bad.sql.split_once(" FROM ").unwrap();
                let mut cols = prefix
                    .strip_prefix("SELECT ")
                    .unwrap()
                    .split(", ")
                    .collect::<Vec<_>>();
                cols.swap(0, 2);
                bad.sql = format!("SELECT {} FROM {tail}", cols.join(", "));
            }
        }
        read(pg, &empty, &[]).await;
        for _ in 0..2 {
            assert_eq!(
                reject(pg, &bad).await,
                crate::MISMATCH,
                "mutation {mutation}"
            );
        }
    }
    read(pg, &first, &original).await;
    step("proofs").await;
}

async fn drift(backend: &Backend, pg: &mut Session, snapshot: &CatalogSnapshot) {
    let empty = page(snapshot, 9, 2);
    let line = bound(snapshot, LINES, Some(1));
    let lines = [vec![Int(101), Int(1)], vec![Int(101), Int(2)]];
    let hidden_scalar = compile(
        snapshot,
        &SCALAR.replace("ORDER BY a.Id", "WHERE a.Id=101 ORDER BY a.Id"),
        &[],
    )
    .unwrap();
    let scalar_rows = [vec![Int(101), Int(2), Null]];
    for (label, plan, rows) in [
        ("empty_select", &empty, &[][..]),
        ("type", &empty, &[][..]),
        ("scalar_select", &hidden_scalar, &scalar_rows[..]),
        ("hidden_write", &line, &lines[..]),
        ("pk_reordered", &line, &lines[..]),
        ("fk_unvalidated", &line, &lines[..]),
        ("hidden_nullable", &line, &lines[..]),
    ] {
        let name = read(pg, plan, rows).await;
        assert_eq!(name, read(pg, plan, rows).await);
        step(label).await;
        let err = backend.probe().await.unwrap_err();
        assert_eq!(err, "PostgreSQL schema or permissions mismatch");
        for _ in 0..2 {
            assert_eq!(reject(pg, plan).await, err);
        }
        step("restore").await;
        backend.probe().await.unwrap();
        assert_ne!(name, read(pg, plan, rows).await);
    }
    // Empty or hidden fields participate even without RowDescription entries.
    let name = read(pg, &line, &lines).await;
    step("oid").await;
    let other = read(pg, &line, &lines).await;
    assert_ne!(name, other);
    assert_eq!(other, read(pg, &line, &lines).await);
    step("attnum").await;
    let moved = read(pg, &line, &lines).await;
    assert_ne!(moved, other);
    assert_eq!(moved, read(pg, &line, &lines).await);
    step("extra").await;
    let input = LAB8.replace("{ id = 501", r#"{ id = 506, name = "Extra", column = "extra", pg = "int4", tds = "int", nullable = true },
        { id = 501"#);
    let next = Arc::new(snapshot.reload(&input).unwrap());
    assert_eq!(next.epoch(), snapshot.epoch() + 1);
    let updated = bound(&next, LINES, Some(1));
    let latest = backend.clone().with_catalog(next);
    latest.probe().await.unwrap();
    let mut fresh = Session::connect(&latest).await.unwrap();
    read(&mut fresh, &updated, &lines).await;
    reject(&mut fresh, &line).await;
    reject(pg, &updated).await;
    read(pg, &line, &lines).await;
}

// review/plan/g9.8, item 2. This uses one connection and the production
// one-statement cache. Only the global COUNT has a one-row contract.
async fn count_routes(pg: &mut Session, snapshot: &CatalogSnapshot) {
    let blocks = compile(snapshot, SCALAR, &[]).unwrap();
    let scoped = compile(
        snapshot,
        "SELECT a.Id,
        (SELECT COUNT(*) FROM dbo.Shipments b WHERE b.OrderId=a.Id) AS N
        FROM dbo.Orders a ORDER BY a.Id",
        &[],
    )
    .unwrap();
    let global = compile(snapshot, "SELECT COUNT(*) FROM dbo.Shipments", &[]).unwrap();
    assert!(blocks.catalog.as_ref().unwrap().blocks.is_some());
    assert!(scoped.catalog.as_ref().unwrap().scoped.is_some());
    assert!(matches!(
        global.catalog.as_ref().unwrap().outputs.as_slice(),
        [OutputOrigin::CountStar]
    ));
    let counts = [2, 1, 0, 1, 0, 1]
        .into_iter()
        .enumerate()
        .map(|(i, n)| vec![Int(i as i32 + 101), Int(n)])
        .collect::<Vec<_>>();
    let mut with_first = counts.clone();
    for (row, day) in with_first
        .iter_mut()
        .zip([Null, Null, Null, Int(9), Null, Int(4)])
    {
        row.push(day);
    }
    let total = [vec![Int(5)]];
    let mut names = std::collections::HashSet::new();
    for (plan, rows) in [
        (&blocks, with_first.as_slice()),
        (&scoped, counts.as_slice()),
        (&global, total.as_slice()),
        (&scoped, counts.as_slice()),
        (&blocks, with_first.as_slice()),
    ] {
        let name = read(pg, plan, rows).await;
        assert_eq!(name, read(pg, plan, rows).await);
        assert!(names.insert(name));
    }
    step("count_routes").await;
}

async fn scalars(pg: &mut Session, snapshot: &CatalogSnapshot) {
    count_routes(pg, snapshot).await;
    let mut prior = String::new();
    for (order, expected) in [
        ("b.Id DESC", Null),
        ("b.Id ASC", Int(5)),
        ("b.DeliveredDay ASC, b.Id", Null),
        ("b.DeliveredDay DESC, b.Id", Int(5)),
    ] {
        let plan = compile(snapshot, &SCALAR.replace("b.Id DESC", order), &[]).unwrap();
        assert_eq!(
            plan.catalog.as_ref().unwrap().params,
            [BindValue::Int(Some(1))]
        );
        let rows = [
            vec![Int(101), Int(2), expected],
            vec![Int(102), Int(1), Null],
            vec![Int(103), Int(0), Null],
            vec![Int(104), Int(1), Int(9)],
            vec![Int(105), Int(0), Null],
            vec![Int(106), Int(1), Int(4)],
        ];
        let name = read(pg, &plan, &rows).await;
        assert_ne!(prior, name);
        assert_eq!(name, read(pg, &plan, &rows).await);
        prior = name;
    }
    let plan = compile(snapshot, SCALAR, &[]).unwrap();
    let mut wrong = plan.clone();
    wrong.catalog.as_mut().unwrap().params[0] = BindValue::Int(Some(2));
    reject(pg, &wrong).await;
    // Test the correlated count's actual int8 -> int4 conversion, without
    // having to load billions of rows. NULL and negative are invalid too.
    let mut max = plan.clone();
    max.sql = max
        .sql
        .replacen("count(*)::integer", "(count(*)*0+2147483647)::integer", 1);
    let (result, rows) = execute(pg, &max).await;
    assert_eq!(result, Ok(6));
    assert!(rows.iter().all(|r| r[1] == Int(i32::MAX)));
    for expression in [
        "nullif(count(*),count(*))::integer",
        "(count(*)*0-1)::integer",
        "(count(*)*0+2147483648)::integer",
    ] {
        let mut bad = plan.clone();
        bad.sql = bad.sql.replacen("count(*)::integer", expression, 1);
        assert_ne!(bad.sql, plan.sql);
        if expression.contains("2147483648") {
            // PG would infer bigint for an untyped LIMIT parameter. Use
            // the same int4 signature as the production adapter.
            let stmt = pg
                .client
                .prepare_typed(&bad.sql, &[tokio_postgres::types::Type::INT4])
                .await
                .unwrap();
            let err = pg.client.query(&stmt, &[&1i32]).await.unwrap_err();
            drop(stmt);
            assert_eq!(err.code(), Some(&SqlState::NUMERIC_VALUE_OUT_OF_RANGE));
            assert!(matches!(
                reject(pg, &bad).await,
                "PostgreSQL query failed" | "PostgreSQL read failed"
            ));
        } else {
            assert_eq!(reject(pg, &bad).await, crate::MISMATCH);
        }
    }
    let multiple = bound(
        snapshot,
        "SELECT o.Id,(SELECT l.Quantity FROM dbo.OrderLines l WHERE l.OrderId=o.Id) AS Q
        FROM dbo.Orders o WHERE o.Id=@n",
        Some(101),
    );
    let err = pg
        .client
        .query(&multiple.sql, &[&101i32])
        .await
        .unwrap_err();
    assert_eq!(err.code(), Some(&SqlState::CARDINALITY_VIOLATION));
    reject(pg, &multiple).await;
    step("scalars").await;
}

async fn lifecycle(pg: &mut Session, snapshot: &CatalogSnapshot) {
    let empty = page(snapshot, 9, 2);
    for signal in ["cancel", "timeout"] {
        step("lock").await;
        let cancel = pg.client.cancel_token();
        let tls = pg.tls.clone().unwrap();
        let ((result, rows), ()) = tokio::join!(execute(pg, &empty), async {
            step(signal).await;
            if signal == "cancel" {
                cancel.cancel_query(tls).await.unwrap();
            }
        });
        assert!(result.is_err() && rows.is_empty());
        step("unlock").await;
        read(pg, &empty, &[]).await;
    }
    step("many").await;
    let sql = "SELECT c.Id,o.Id FROM dbo.Customers c LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId
        WHERE c.Id=10 AND o.Id<=@n ORDER BY c.Id,o.Id";
    let full = bound(snapshot, sql, Some(2000));
    let extra = bound(snapshot, sql, Some(2001));
    let expected = (1001..=2000)
        .map(|id| vec![Int(10), Int(id)])
        .collect::<Vec<_>>();
    read(pg, &full, &expected).await;
    let (result, rows) = execute(pg, &extra).await;
    assert_eq!(result, Err(crate::TOO_LARGE));
    assert!(rows == expected);
    step("row_limit").await;
    let count = compile(
        snapshot,
        "SELECT c.Id,(SELECT COUNT(*) FROM dbo.Orders o WHERE o.CustomerId=c.Id) AS N,
        (SELECT TOP(1) o.Id FROM dbo.Orders o WHERE o.CustomerId=c.Id ORDER BY o.Id) AS F
        FROM dbo.Customers c WHERE c.Id=10 ORDER BY c.Id",
        &[],
    )
    .unwrap();
    read(pg, &count, &[vec![Int(10), Int(1001), Int(1001)]]).await;

    // 2048 bytes = ROW + 4 non-null INTs + 3 nullable INTs + 21 nvarchar
    // values of 47 units. The 512th row lands exactly on the 1 MiB limit.
    let text = (0..21)
        .map(|i| format!("c.Name AS n{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let wide = sql.replace(
        "c.Id,o.Id FROM",
        &format!("c.Id,o.Id,c.Id AS a,c.Id AS b,c.Id AS d,o.Id AS e,o.Id AS f,{text} FROM"),
    );
    let exact = bound(snapshot, &wide, Some(1512));
    let over = bound(snapshot, &wide, Some(1513));
    let (result, rows) = execute(pg, &exact).await;
    assert_eq!(result, Ok(512));
    assert_eq!(rows.len(), 512);
    let (result, prefix) = execute(pg, &over).await;
    assert_eq!(result, Err(crate::TOO_LARGE));
    assert!(prefix == rows);
    step("byte_limit").await;
    // Stop the consumer after the first child while its queue is full.
    let (tx, mut rx) = tokio::sync::mpsc::channel(1);
    let (result, ()) = tokio::join!(pg.execute(&full, tx), async {
        assert!(rx.recv().await.as_ref() == Some(&expected[0]));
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
    step("disconnect").await;
    // The fixture inserted the tenth parent for the limit tests.
    read(pg, &page(snapshot, 10, 2), &[]).await;
}
