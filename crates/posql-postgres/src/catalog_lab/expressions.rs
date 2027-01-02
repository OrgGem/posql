//! PG-99. A TLS-only reader and separately controlled owner exercise real
//! statement metadata, session-local statement identity and rollback ordering.
use super::*;
use posql_core::Value::{Date, DateTime2, Decimal};
use relational::bound;
use tokio::{
    sync::{mpsc, oneshot},
    time::{Duration, timeout},
};

const V8: &str = include_str!("../../../posql-catalog/src/lab-v8.toml");
const V9: &str = include_str!("../../../posql-catalog/src/lab-v9.toml");
const TOTAL: &str = "SELECT l.OrderId,l.LineNo,CAST(l.Quantity AS decimal(12,2))*p.Price AS Total
    FROM dbo.OrderLines l JOIN dbo.Products p ON p.Id=l.ProductId
    WHERE l.OrderId<=@n ORDER BY l.OrderId,l.LineNo";
const HIDDEN: &str = "SELECT l.OrderId,l.LineNo FROM dbo.OrderLines l
    JOIN dbo.Products p ON p.Id=l.ProductId
    WHERE l.Quantity*p.Price IS NOT NULL AND l.OrderId<=@n ORDER BY l.OrderId,l.LineNo";
const PAY: &str = "SELECT o.Id,p.Id AS PaymentId,COALESCE(p.Amount,0.0) AS Net
    FROM dbo.Orders o LEFT JOIN dbo.Payments p ON o.Id=p.OrderId
    WHERE o.Id<=@n ORDER BY o.Id,p.Id";

pub(super) async fn step(name: &'static str) {
    change_fixture("G99PG", name).await;
}

#[tokio::test]
#[ignore = "requires tests/clients/orm/pg99.py"]
async fn postgres_format_nine() {
    let snapshot = Arc::new(CatalogSnapshot::parse(V9).unwrap());
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(env::var("PGPASSWORD").unwrap())
        .application_name("posql-catalog-v9");
    let ca = fs::read(env::var("POSQL_PG_CA").unwrap()).unwrap();
    let backend = Backend::new(config, Some(&ca))
        .unwrap()
        .with_catalog(snapshot.clone());
    backend.probe().await.unwrap();
    let mut pg = Session::connect(&backend).await.unwrap();
    dates(&mut pg, &snapshot).await;
    exact(&mut pg, &snapshot).await;
    drift(&backend, &mut pg, &snapshot).await;
    lifecycle(&mut pg, &snapshot).await;
    drop(pg);

    let prior = Arc::new(CatalogSnapshot::parse(V8).unwrap());
    assert!(snapshot.reload(V8).is_err() && prior.reload(V9).is_err());
    let old = backend.with_catalog(prior.clone());
    old.probe().await.unwrap();
    let mut rollback = Session::connect(&old).await.unwrap();
    assert!(compile(&prior, TOTAL, &[("@n".into(), BindValue::Int(Some(101)))]).is_err());
    let plan = compile(
        &prior,
        "SELECT Id,Price FROM dbo.Products WHERE Id=2 ORDER BY Id",
        &[],
    )
    .unwrap();
    read(&mut rollback, &plan, &[vec![Int(2), Decimal(10)]]).await;
    step("done").await;
}

async fn dates(pg: &mut Session, snapshot: &CatalogSnapshot) {
    let parts = compile(
        snapshot,
        "SELECT p.Id, DATEPART(year,p.Published) AS Y,
        DATEPART(month,p.Published) AS M,DATEPART(day,p.Published) AS D
        FROM dbo.Products p ORDER BY p.Id",
        &[],
    )
    .unwrap();
    let differences = compile(
        snapshot,
        "SELECT p.Id,DATEDIFF(day,p.Published,CAST(p.Updated AS date)) AS Days
        FROM dbo.Products p WHERE p.Id<=4 ORDER BY p.Id",
        &[],
    )
    .unwrap();
    let year = "SELECT Id,CONVERT(date,Updated) AS D FROM dbo.Products WHERE DATEPART(year,Updated)=@n ORDER BY Id";
    let instant =
        |days, ticks| BindValue::new(Kind::DateTime2(3), DateTime2 { days, ticks }).unwrap();
    let mut prior = None;
    for zone in ["SET TIME ZONE 'UTC'", "SET TIME ZONE 'Asia/Ho_Chi_Minh'"] {
        pg.client.batch_execute(zone).await.unwrap();
        read(
            pg,
            &parts,
            &[
                vec![Int(1), Null, Null, Null],
                vec![Int(2), Int(1), Int(1), Int(1)],
                vec![Int(3), Int(2024), Int(2), Int(28)],
                vec![Int(4), Int(2024), Int(2), Int(29)],
                vec![Int(5), Int(2024), Int(3), Int(1)],
                vec![Int(6), Int(9999), Int(12), Int(31)],
            ],
        )
        .await;
        read(
            pg,
            &differences,
            &[
                vec![Int(1), Null],
                vec![Int(2), Int(730119)],
                vec![Int(3), Int(1)],
                vec![Int(4), Int(307)],
            ],
        )
        .await;
        let first = read(pg, &bound(snapshot, year, Some(2023)), &[]).await;
        assert_eq!(
            first,
            read(
                pg,
                &bound(snapshot, year, Some(1)),
                &[vec![Int(1), Date(0)]]
            )
            .await
        );
        for (x, y, expected) in [(86_399_999, 0, 1), (0, 86_399_999, -1), (0, 0, 0)] {
            let make = |ticks| instant(if ticks == 0 { 1 } else { 0 }, ticks);
            let plan = compile(
                snapshot,
                "SELECT DATEDIFF(day,@a,@b) AS Days FROM dbo.Products WHERE Id=1 ORDER BY Id",
                &[("@b".into(), make(y)), ("@a".into(), make(x))],
            )
            .unwrap();
            let name = read(pg, &plan, &[vec![Int(expected)]]).await;
            assert_eq!(prior.get_or_insert(name.clone()), &name);
        }
        prior = None;
    }
    step("dates").await;
}

async fn exact(pg: &mut Session, snapshot: &CatalogSnapshot) {
    let square = compile(
        snapshot,
        "SELECT Price*Price AS Squared FROM dbo.Products ORDER BY Id",
        &[],
    )
    .unwrap();
    let expected = [0i128, 10, 999, 1000, 999_999_999_999, -1050].map(|p| vec![Decimal(p * p)]);
    read(pg, &square, &expected).await;
    let mut previous = None;
    for n in [0, i32::MIN, i32::MAX] {
        let plan = bound(
            snapshot,
            "SELECT Price*@n AS ImplicitPrice,Price*CAST(@n AS decimal(12,2)) AS ExplicitPrice FROM dbo.Products WHERE Id=5 ORDER BY Id",
            Some(n),
        );
        let coeff = 999_999_999_999 * i128::from(n);
        let name = read(pg, &plan, &[vec![Decimal(coeff), Decimal(100 * coeff)]]).await;
        assert_eq!(previous.get_or_insert(name.clone()), &name);
    }
    let lines = [
        (101, 1, 0),
        (101, 2, 1998),
        (102, 1, 1000),
        (103, 1, 30),
        (103, 2, -1050),
    ];
    for (sql, factor) in [
        (TOTAL.to_owned(), 100),
        (
            TOTAL.replace("CAST(l.Quantity AS decimal(12,2))", "l.Quantity"),
            1,
        ),
    ] {
        let plan = bound(snapshot, &sql, Some(103));
        let rows = lines.map(|(o, l, v)| vec![Int(o), Int(l), Decimal(v * factor)]);
        read(pg, &plan, &rows).await;
    }
    let pay = bound(snapshot, PAY, Some(103));
    let rows = [
        vec![Int(101), Int(101), Decimal(1000)],
        vec![Int(101), Int(102), Decimal(998)],
        vec![Int(102), Int(103), Decimal(0)],
        vec![Int(103), Null, Decimal(0)],
    ];
    let name = read(pg, &bound(snapshot, PAY, Some(0)), &[]).await;
    assert_eq!(read(pg, &pay, &rows).await, name);
    step("move").await;
    let mut changed = rows.clone();
    changed[2][2] = Decimal(-1203);
    assert_eq!(read(pg, &pay, &changed).await, name);
    step("undo").await;
    assert_eq!(read(pg, &pay, &rows).await, name);
    let counts = pg
        .client
        .query_one(
            "SELECT generic_plans,custom_plans FROM pg_prepared_statements WHERE name=$1",
            &[&name],
        )
        .await
        .unwrap();
    assert_eq!((counts.get::<_, i64>(0), counts.get::<_, i64>(1)), (4, 0));
    let difference = compile(
        snapshot,
        "SELECT l.OrderId,l.LineNo,l.LineTotal-p.Price AS Difference
        FROM dbo.OrderLines l JOIN dbo.Products p ON p.Id=l.ProductId
        WHERE p.Price+p.Price<=l.LineTotal ORDER BY l.OrderId,l.LineNo",
        &[],
    )
    .unwrap();
    let rows = [
        (101, 1, 0),
        (101, 2, 999),
        (103, 1, 20),
        (103, 2, 0),
        (106, 1, 1000),
    ]
    .map(|(o, l, v)| vec![Int(o), Int(l), Decimal(v)]);
    read(pg, &difference, &rows).await;
    step("exact").await;
}

async fn drift(backend: &Backend, pg: &mut Session, snapshot: &CatalogSnapshot) {
    // Strip the final cast (or change scale) in an otherwise valid empty
    // statement. A codec-only check would miss all of these mutations.
    for (sql, cast) in [
        (
            "SELECT COALESCE(Amount,0.0) AS Net FROM dbo.Payments WHERE Id<=@n ORDER BY Id",
            "::numeric(12,2)",
        ),
        (
            "SELECT Price+Price AS DoublePrice FROM dbo.Products WHERE Id<=@n ORDER BY Id",
            "::numeric(13,2)",
        ),
        (
            "SELECT Price*Price AS Squared FROM dbo.Products WHERE Id<=@n ORDER BY Id",
            "::numeric(25,4)",
        ),
    ] {
        let empty = bound(snapshot, sql, Some(0));
        for replace in ["", "::numeric(24,3)", "::real"] {
            read(pg, &empty, &[]).await;
            let mut bad = empty.clone();
            bad.sql = empty.sql.replace(cast, replace);
            assert_ne!(empty.sql, bad.sql);
            assert_eq!(reject(pg, &bad).await, crate::MISMATCH);
        }
    }
    step("typmods").await;
    check_drift(backend, pg, snapshot, V9, |source, empty| {
        bound(source, HIDDEN, Some(if empty { 0 } else { 101 }))
    })
    .await;
}

/// Both format 9 and format 10 use the same two physical sources. The
/// predicates, bind types and hidden columns deliberately differ.
pub(super) async fn check_drift(
    backend: &Backend,
    pg: &mut Session,
    snapshot: &CatalogSnapshot,
    mapping: &str,
    query: impl Fn(&CatalogSnapshot, bool) -> QueryPlan,
) {
    let empty = query(snapshot, true);
    for check in ["select", "write", "numeric", "timestamp", "fk", "pk"] {
        let name = read(pg, &empty, &[]).await;
        assert_eq!(name, read(pg, &empty, &[]).await);
        step(check).await;
        let err = backend.probe().await.unwrap_err();
        assert_eq!(err, "PostgreSQL schema or permissions mismatch");
        for _ in 0..2 {
            assert_eq!(reject(pg, &empty).await, err);
        }
        step("restore").await;
        backend.probe().await.unwrap();
        assert_ne!(name, read(pg, &empty, &[]).await);
    }
    let line = query(snapshot, false);
    let two = [vec![Int(101), Int(1)], vec![Int(101), Int(2)]];
    let mut name = read(pg, &line, &two).await;
    for check in ["oid", "attnum"] {
        step(check).await;
        let current = read(pg, &line, &two).await;
        assert_ne!(current, name);
        assert_eq!(current, read(pg, &line, &two).await);
        name = current;
    }
    let mut stale = line.clone();
    stale.catalog.as_mut().unwrap().epoch += 1;
    assert_eq!(reject(pg, &stale).await, crate::MISMATCH);
    step("remap").await;
    let mapped = mapping.replace("[\"public\", \"order_lines\"]", "[\"public\", \"Lines99\"]");
    assert_ne!(mapped, mapping);
    assert!(snapshot.reload(&mapped).is_err());
    let next = Arc::new(CatalogSnapshot::parse(&mapped).unwrap());
    let moved = query(&next, false);
    assert_ne!(moved.sql, line.sql);
    let updated = backend.clone().with_catalog(next);
    updated.probe().await.unwrap();
    let mut fresh = Session::connect(&updated).await.unwrap();
    read(&mut fresh, &moved, &two).await;
    reject(&mut fresh, &line).await;
    reject(pg, &moved).await;
    drop(fresh);
    step("unmap").await;
    read(pg, &line, &two).await;
}

type Events = mpsc::Receiver<(&'static str, oneshot::Sender<()>)>;

async fn receive(events: &mut Events, expected: &'static str) -> oneshot::Sender<()> {
    let (event, ack) = timeout(Duration::from_secs(15), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event, expected);
    step(event).await;
    ack
}

async fn observe(events: &mut Events, expected: &[&'static str]) {
    for &event in expected {
        receive(events, event).await.send(()).unwrap();
    }
}

async fn filled(events: &mut Events, rows: &mut mpsc::Receiver<Vec<Value>>, expected: &[Value]) {
    observe(events, &["BEGIN", "LOCKED"]).await;
    assert!(rows.recv().await.as_deref() == Some(expected));
    timeout(Duration::from_secs(4), async {
        while rows.is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    step("FULL").await;
}

async fn lifecycle(pg: &mut Session, snapshot: &CatalogSnapshot) {
    let empty = bound(snapshot, PAY, Some(0));
    let sql = PAY.replace("WHERE o.Id", "WHERE o.Id>=1001 AND o.Id");
    let full = bound(snapshot, &sql, Some(2000));
    let over = bound(snapshot, &sql, Some(2001));
    run_lifecycle(pg, empty, full, over, |id| vec![Int(id), Null, Decimal(0)]).await;
}

pub(super) async fn run_lifecycle(
    pg: &mut Session,
    empty: QueryPlan,
    full: QueryPlan,
    over: QueryPlan,
    expected_row: impl Fn(i32) -> Vec<Value>,
) {
    let first = expected_row(1001);
    let (tx, mut events) = mpsc::channel(1);
    pg.lifecycle = Some(tx);
    for signal in ["cancel", "timeout"] {
        // A successful cancel probe cannot be explained by a timeout.
        // receive() bounds the wait if TLS cancellation doesn't arrive.
        pg.client
            .batch_execute(if signal == "cancel" {
                "SET statement_timeout=0"
            } else {
                "SET statement_timeout='2s'"
            })
            .await
            .unwrap();
        step("lock").await;
        let cancel = pg.client.cancel_token();
        let tls = pg.tls.clone().unwrap();
        let ((result, rows), ()) = tokio::join!(execute(pg, &empty), async {
            observe(&mut events, &["BEGIN"]).await;
            step(signal).await;
            if signal == "cancel" {
                cancel.cancel_query(tls).await.unwrap();
            }
            observe(&mut events, &["ROLLBACK"]).await;
        });
        assert!(result.is_err() && rows.is_empty());
        step("unlock").await;
    }
    pg.client
        .batch_execute("SET statement_timeout='5s'")
        .await
        .unwrap();
    step("many").await;
    for (plan, expected, end) in [
        (&full, Ok(1000), "COMMIT"),
        (&over, Err(crate::TOO_LARGE), "ROLLBACK"),
    ] {
        let ((result, rows), ()) = tokio::join!(execute(pg, plan), async {
            observe(&mut events, &["BEGIN", "LOCKED", end]).await;
        });
        assert_eq!(result, expected);
        assert_eq!(rows.len(), 1000);
        for (id, row) in (1001..=2000).zip(rows) {
            assert!(row == expected_row(id));
        }
    }
    let (tx, mut rows) = mpsc::channel(1);
    let (result, ()) = tokio::join!(pg.execute(&full, tx), async {
        filled(&mut events, &mut rows, &first).await;
        drop(rows);
        observe(&mut events, &["ROLLBACK"]).await;
    });
    assert_eq!(result, Err(crate::CLOSED));

    // Drop the execution future while the stream is backpressured. Hold
    // the spawned rollback, cancel one waiter, then challenge a second one.
    let (tx, mut rows) = mpsc::channel(1);
    tokio::select! {
        result=pg.execute(&full,tx) => panic!("completed with a full channel: {result:?}"),
        ()=filled(&mut events,&mut rows,&first) => {}
    }
    let release = receive(&mut events, "PENDING").await;
    for _ in 0..2 {
        let mut attempt = Box::pin(execute(pg, &empty));
        assert!(futures_util::poll!(&mut attempt).is_pending());
        assert!(events.is_empty());
    }
    step("waiting").await;
    release.send(()).unwrap();
    let ((result, rows), ()) = tokio::join!(execute(pg, &empty), async {
        observe(&mut events, &["CLEANED", "BEGIN", "LOCKED", "COMMIT"]).await;
    });
    assert_eq!(result, Ok(0));
    assert!(rows.is_empty() && events.is_empty());
    pg.lifecycle = None;
    step("idle").await;
}
