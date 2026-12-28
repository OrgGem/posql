//! Format 6. Only the disposable fixture owner has DDL and write privileges.
//! Query reads, rollback, verification and cache lookup use production code.
use super::*;
use posql_core::{PageBounds, PageDomain};
mod plans;

const LAB6: &str = include_str!("../../../posql-catalog/src/lab-v6.toml");
const LINQ: &str = include_str!("../../../../docs/g9.6/linq.md");
const O42: &str = "SELECT o.Id AS OrderId,l.LineNo,l.Quantity FROM dbo.Orders o
 INNER JOIN dbo.OrderLines l ON o.Id=l.OrderId ORDER BY o.Id,l.LineNo
 OFFSET @p ROWS FETCH NEXT @p1 ROWS ONLY";
const HIDDEN: &str = "SELECT TOP(@p) o.Id FROM dbo.Orders o
 INNER JOIN dbo.OrderLines l ON o.Id=l.OrderId ORDER BY l.Quantity DESC,o.Id,l.LineNo";

async fn step(name: &'static str) {
    change_fixture("G96PG", name).await;
}

fn ef(code: &str) -> &'static str {
    LINQ.split_once(&format!("-- {code} @"))
        .unwrap()
        .1
        .split_once('\n')
        .unwrap()
        .1
        .split_once("\n```")
        .unwrap()
        .0
}

fn query(catalog: &CatalogSnapshot, sql: &str, args: &[(&str, i32)]) -> QueryPlan {
    let params: Vec<_> = args
        .iter()
        .map(|(name, value)| ((*name).to_owned(), BindValue::Int(Some(*value))))
        .collect();
    let plan = compile(catalog, sql, &params)
        .unwrap_or_else(|e| panic!("fixture compilation failed {sql} {e}"));
    assert!(plan.catalog.as_ref().unwrap().page.is_some());
    plan
}

#[tokio::test]
#[ignore = "requires tests/clients/orm/pg96.py"]
async fn postgres_format_six() {
    let catalog = Arc::new(CatalogSnapshot::parse(LAB6).unwrap());
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(env::var("PGPASSWORD").unwrap())
        .application_name("posql-catalog-v6");
    let ca = fs::read(env::var("POSQL_PG_CA").unwrap()).unwrap();
    let backend = Backend::new(config, Some(&ca))
        .unwrap()
        .with_catalog(catalog.clone());
    backend.probe().await.unwrap();
    let mut pg = Session::connect(&backend).await.unwrap();
    match env::var("G96_ORDERS").unwrap().parse().unwrap() {
        0 => {
            cache(&mut pg, &catalog).await;
            mutations(&mut pg, &catalog).await;
            drift(&backend, &mut pg, &catalog).await;
        }
        n => plans::diagnose(&mut pg, &catalog, n).await,
    }
    step("done").await;
}

async fn cache(pg: &mut Session, catalog: &CatalogSnapshot) {
    // Keep a single statement on bind changes, including argument order.
    let first = query(catalog, ef("R37"), &[("@p", 0), ("@p1", 2)]);
    let rows = [vec![Int(106), Int(105)], vec![Int(104), Int(102)]];
    let name = read(pg, &first, &rows).await;
    let last = query(catalog, ef("R37"), &[("@p1", 2), ("@p", 5)]);
    assert_eq!(name, read(pg, &last, &[vec![Int(105), Null]]).await);
    let empty = query(catalog, ef("R37"), &[("@p", i32::MAX), ("@p1", 2)]);
    assert_eq!(name, read(pg, &empty, &[]).await);
    assert_eq!(plans::uses(pg, &name).await, (3, 0));
    let shared = query(catalog, ef("R37.02"), &[("@p", 2)]);
    let linked = [vec![Int(102), Int(101)], vec![Int(103), Int(101)]];
    let one = read(pg, &shared, &linked).await;
    assert_ne!(name, one);
    let two = read(pg, &first, &rows).await;
    assert_ne!(one, two);
    assert_ne!(name, two);

    let asc = query(
        catalog,
        &ef("R37").replace(" DESC", " ASC"),
        &[("@p", 0), ("@p1", 2)],
    );
    let changed = read(pg, &asc, &[vec![Int(101), Null], vec![Int(105), Null]]).await;
    assert_ne!(two, changed);
    let top = query(catalog, HIDDEN, &[("@p", 1)]);
    let offset = query(
        catalog,
        &(HIDDEN.replace(" TOP(@p)", "") + " OFFSET @s ROWS FETCH NEXT @p ROWS ONLY"),
        &[("@p", 1), ("@s", 0)],
    );
    let high = [vec![Int(103)]];
    let name = read(pg, &top, &high).await;
    assert_ne!(name, read(pg, &offset, &high).await);

    let params = [("@p", 0), ("@p1", 2)];
    let direct = query(
        catalog,
        "SELECT DISTINCT o.PreviousOrderId FROM dbo.Orders o
        ORDER BY o.PreviousOrderId OFFSET @p ROWS FETCH NEXT @p1 ROWS ONLY",
        &params,
    );
    let wrapped = query(catalog, ef("R40"), &params);
    let rows = [vec![Null], vec![Int(101)]];
    assert_eq!(direct.columns, wrapped.columns);
    assert_eq!(direct.sql, wrapped.sql);
    let plain = read(pg, &direct, &rows).await;
    let name = read(pg, &wrapped, &rows).await;
    assert_ne!(plain, name);
    assert_eq!(name, read(pg, &wrapped, &rows).await);
}

async fn mutations(pg: &mut Session, catalog: &CatalogSnapshot) {
    let empty = query(catalog, HIDDEN, &[("@p", 0)]);
    read(pg, &empty, &[]).await;
    let mut bad = empty.clone();
    bad.catalog
        .as_mut()
        .unwrap()
        .dependencies
        .retain(|d| *d != (1, 504));
    reject(pg, &bad).await;
    let mut bad = empty.clone();
    bad.catalog
        .as_mut()
        .unwrap()
        .relation
        .as_mut()
        .unwrap()
        .joins[0]
        .kind = posql_core::JoinKind::Left;
    reject(pg, &bad).await;
    let mut bad = empty.clone();
    bad.sql = empty
        .sql
        .replacen("t0.\"order_id\"", "t0.\"customer_id\"", 1);
    assert_ne!(bad.sql, empty.sql);
    reject(pg, &bad).await;
    let mut bad = empty.clone();
    bad.catalog.as_mut().unwrap().outputs[0] = posql_core::OutputOrigin::Mapped {
        occurrence: 1,
        column_id: 501,
    };
    reject(pg, &bad).await;
    let mut bad = query(catalog, ef("R37"), &[("@p", 99), ("@p1", 2)]);
    bad.columns[1].nullable = false;
    reject(pg, &bad).await;

    let joined = query(catalog, ef("R38.02"), &[("@p", 2)]);
    read(
        pg,
        &joined,
        &[
            vec![Int(101), Int(2), Int(101)],
            vec![Int(101), Int(2), Int(102)],
        ],
    )
    .await;
    let mut no_payment_key = joined;
    no_payment_key
        .catalog
        .as_mut()
        .unwrap()
        .page
        .as_mut()
        .unwrap()
        .order
        .pop();
    reject(pg, &no_payment_key).await;

    let grouped = query(catalog, ef("R39"), &[("@n", 1), ("@p", 0), ("@p2", 2)]);
    read(pg, &grouped, &[vec![Int(1), Int(2)], vec![Int(2), Int(2)]]).await;
    let mut bad = grouped.clone();
    bad.catalog.as_mut().unwrap().page.as_mut().unwrap().domain = PageDomain::Group {
        keys: vec![(0, 401)],
    };
    reject(pg, &bad).await;
    // Simulate GROUP BY count overflow on a small dataset.
    let mut bad = grouped.clone();
    bad.sql = grouped
        .sql
        .replacen("count(*)::integer", "(count(*)+2147483648)::integer", 1);
    assert_ne!(bad.sql, grouped.sql);
    let params = [const { tokio_postgres::types::Type::INT4 }; 3];
    let typed = pg.client.prepare_typed(&bad.sql, &params).await.unwrap();
    let overflow = pg
        .client
        .query(&typed, &[&1i32, &0i32, &2i32])
        .await
        .unwrap_err();
    assert_eq!(overflow.code(), Some(&SqlState::NUMERIC_VALUE_OUT_OF_RANGE));
    drop(typed);
    reject(pg, &bad).await;

    let exists = query(catalog, ef("R41"), &[("@n", 9), ("@p", 0), ("@p2", 2)]);
    read(pg, &exists, &[vec![Int(101)], vec![Int(104)]]).await;
    let mut bad = exists.clone();
    bad.catalog.as_mut().unwrap().page.as_mut().unwrap().bounds =
        PageBounds::OffsetFetch { skip: 1, take: 4 }; // child literal
    reject(pg, &bad).await;
    let mut bad = exists;
    bad.catalog.as_mut().unwrap().params[0] = BindValue::Int(Some(0));
    reject(pg, &bad).await;
    let shared = query(
        catalog,
        &ef("R41").replace("@p2", "@n"),
        &[("@n", 5), ("@p", 1)],
    );
    read(pg, &shared, &[vec![Int(106)]]).await;
    let absent = query(
        catalog,
        &ef("R41").replace("WHERE EXISTS", "WHERE NOT EXISTS"),
        &[("@n", 9), ("@p", 0), ("@p2", 4)],
    );
    read(
        pg,
        &absent,
        &[vec![Int(102)], vec![Int(103)], vec![Int(105)]],
    )
    .await;
}

async fn drift(backend: &Backend, pg: &mut Session, catalog: &CatalogSnapshot) {
    let hidden = query(catalog, HIDDEN, &[("@p", 0)]);
    let empty = query(
        catalog,
        ef("R41"),
        &[("@n", 9), ("@p", i32::MAX), ("@p2", 2)],
    );
    for (name, p) in [
        ("key_reordered", &hidden),
        ("fk_not_valid", &hidden),
        ("hidden_write", &hidden),
        ("wrong_typmod", &hidden),
        ("hidden_nullable", &hidden),
        ("child_select", &empty),
        ("child_fk", &empty),
    ] {
        let before = read(pg, p, &[]).await;
        assert_eq!(before, read(pg, p, &[]).await);
        step(name).await;
        assert!(backend.probe().await.is_err());
        reject(pg, p).await;
        reject(pg, p).await;
        step("restore").await;
        backend.probe().await.unwrap();
        assert_ne!(before, read(pg, p, &[]).await);
    }

    let plan = query(catalog, O42, &[("@p", 0), ("@p1", 2)]);
    let rows = [
        vec![Int(101), Int(1), Int(1)],
        vec![Int(101), Int(2), Int(2)],
    ];
    // Isolate three changes on the same O42 page: storage type, relation
    // identity, then attribute number. Warm the statement before each DDL.
    let warm = read(pg, &plan, &rows).await;
    assert_eq!(warm, read(pg, &plan, &rows).await);
    assert_eq!(plans::uses(pg, &warm).await, (2, 0));
    step("quantity_bigint").await;
    // An error returned later by PostgreSQL when replanning the cached SELECT
    // would also leave the caller with no rows. Require the catalog failure.
    let mismatch = backend.probe().await.unwrap_err();
    assert_eq!(mismatch, "PostgreSQL schema or permissions mismatch");
    assert_eq!(reject(pg, &plan).await, mismatch);
    assert_eq!(reject(pg, &plan).await, mismatch);
    step("quantity_int").await;
    backend.probe().await.unwrap();
    let name = read(pg, &plan, &rows).await;
    assert_ne!(warm, name);
    assert_eq!(name, read(pg, &plan, &rows).await);
    assert_eq!(plans::uses(pg, &name).await, (2, 0));

    step("replace").await;
    backend.probe().await.unwrap();
    let next = read(pg, &plan, &rows).await;
    assert_ne!(name, next);
    assert_eq!(next, read(pg, &plan, &rows).await);

    step("insert").await;
    let inserted = [vec![Int(101), Int(0), Int(1)], rows[0].clone()];
    assert_eq!(next, read(pg, &plan, &inserted).await);
    step("delete").await;
    assert_eq!(next, read(pg, &plan, &rows).await);

    // A different attribute number under the same OID cannot reuse
    // the cached PG RowDescription. Reject once, then prepare afresh.
    step("attnum").await;
    backend.probe().await.unwrap();
    reject(pg, &plan).await;
    assert_ne!(next, read(pg, &plan, &rows).await);

    step("add").await;
    let input = LAB6.replace("{ id = 501",r#"{ id = 506, name = "Extra", column = "extra", pg = "int4", tds = "int", nullable = true },
        { id = 501"#);
    let updated = Arc::new(catalog.reload(&input).unwrap());
    assert_eq!(updated.epoch(), catalog.epoch() + 1);
    let newer = query(&updated, O42, &[("@p", 0), ("@p1", 2)]);
    let other = backend.clone().with_catalog(updated);
    other.probe().await.unwrap();
    let mut fresh = Session::connect(&other).await.unwrap();
    read(&mut fresh, &newer, &rows).await;
    reject(pg, &newer).await;
    reject(&mut fresh, &plan).await;
    read(pg, &plan, &rows).await;
    drop(fresh);

    step("many").await;
    let sql = "SELECT s.Id FROM dbo.Shipments s WHERE s.Id>1000 AND s.Id<=@n
        AND EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.Id=s.OrderId) ORDER BY s.Id";
    let paged = format!("{sql} OFFSET @s ROWS FETCH NEXT @p ROWS ONLY");
    let page = |skip| query(catalog, &paged, &[("@n", 2001), ("@s", skip), ("@p", 1000)]);
    let expected = (1001..=2000).map(|id| vec![Int(id)]).collect::<Vec<_>>();
    let name = read(pg, &page(0), &expected).await;
    assert_eq!(name, read(pg, &page(1000), &[vec![Int(2001)]]).await);
    assert_eq!(name, read(pg, &page(1001), &[]).await);
    super::relational::stream(pg, catalog, sql).await;
}
