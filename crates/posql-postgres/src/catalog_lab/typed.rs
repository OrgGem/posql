//! Independent adapter checks. Only fixed, test-owned query plans reach this
//! reader. The application matrix exercises the compiler and both TDS drivers.
use super::*;
use posql_core::{CATALOG_MAPPING_VERSION, CatalogPlan, Column, ComputeOp, OutputOrigin, Source};

const TABLE: &str = r#"public."Products.3""#;
const LAB3: &str = include_str!("../../../posql-catalog/src/lab-v3.toml");

async fn change(step: &'static str) {
    println!("G93PG {step}");
    tokio::task::spawn_blocking(move || {
        let mut ack = String::new();
        std::io::stdin().read_line(&mut ack).unwrap();
        assert_eq!(ack.trim(), step);
    })
    .await
    .unwrap();
}

fn test_plan(
    catalog: &CatalogSnapshot,
    sql: String,
    kind: Kind,
    origin: OutputOrigin,
    dependencies: Vec<(u8, u32)>,
    params: Vec<BindValue>,
) -> QueryPlan {
    QueryPlan {
        mapping_version: CATALOG_MAPPING_VERSION,
        source: Source::Catalog {
            table_id: 30,
            digest: catalog.digest(),
        },
        sql,
        catalog: Some(Box::new(CatalogPlan {
            blocks: None,
            read: None,
            page: None,
            scoped: None,
            relation: None,
            epoch: catalog.epoch(),
            join: None,
            dependencies,
            params,
            outputs: vec![origin],
        })),
        params: vec![],
        columns: vec![Column {
            name: "v".to_owned(),
            kind,
            nullable: false,
        }],
    }
}

fn identity(catalog: &CatalogSnapshot, kind: Kind, value: Value, sql_type: &str) -> QueryPlan {
    let mut plan = test_plan(
        catalog,
        format!(
            "SELECT COALESCE($1::{sql_type}, NULL::{sql_type}) FROM ONLY {TABLE} WHERE product_id=1"
        ),
        kind,
        OutputOrigin::Computed {
            op: ComputeOp::Coalesce,
            kind,
            nullable: true,
            columns: vec![],
            slots: vec![1],
        },
        vec![(0, 301)],
        vec![BindValue::new(kind, value).unwrap()],
    );
    plan.columns[0].nullable = true;
    plan
}

async fn numeric(pg: &mut Session, catalog: &CatalogSnapshot) {
    // Exercise the full scaled coefficient, including the scale=p case in
    // which even one nonzero integer digit would exceed the declaration.
    for precision in [1u8, 9, 10, 19, 20, 28, 29, 38] {
        for scale in [0, precision] {
            let kind = Kind::Decimal { precision, scale };
            let ty = format!("numeric({precision},{scale})");
            let limit = 10i128.pow(precision.into()) - 1;
            for n in [limit, -limit, 0, 1] {
                let v = Value::Decimal(n);
                read(pg, &identity(catalog, kind, v.clone(), &ty), &[vec![v]]).await;
            }
        }
    }
    let dec = |precision, scale| Kind::Decimal { precision, scale };
    for (n, want) in [(1235, 124), (-1235, -124), (9995, 1000)] {
        let mut p = identity(catalog, dec(3, 2), Value::Null, "numeric(3,2)");
        p.catalog.as_mut().unwrap().params[0] =
            BindValue::new(dec(4, 3), Value::Decimal(n)).unwrap();
        if n == 9995 {
            reject(pg, &p).await;
        } else {
            read(pg, &p, &[vec![Value::Decimal(want)]]).await;
        }
    }

    for bits in [
        0,
        (-0.0f32).to_bits(),
        1,
        f32::MAX.to_bits(),
        f32::MIN.to_bits(),
    ] {
        let value = Value::Real(bits);
        read(
            pg,
            &identity(catalog, Kind::Real, value.clone(), "real"),
            &[vec![value]],
        )
        .await;
    }
    for bits in [
        0,
        (-0.0f64).to_bits(),
        1,
        f64::MAX.to_bits(),
        f64::MIN.to_bits(),
    ] {
        let value = Value::Float(bits);
        read(
            pg,
            &identity(catalog, Kind::Float, value.clone(), "float8"),
            &[vec![value]],
        )
        .await;
    }
}

async fn time_and_bytes(pg: &mut Session, catalog: &CatalogSnapshot) {
    for zone in ["UTC", "Asia/Ho_Chi_Minh"] {
        pg.client
            .batch_execute(&format!("SET TIME ZONE '{zone}'"))
            .await
            .unwrap();
        for days in [0, 730_118, 730_119, 3_652_058] {
            let v = Value::Date(days);
            read(
                pg,
                &identity(catalog, Kind::Date, v.clone(), "date"),
                &[vec![v]],
            )
            .await;
            for scale in 0u8..=6 {
                let kind = Kind::DateTime2(scale);
                let ticks = 86_400 * 10u64.pow(scale.into()) - 1;
                let v = Value::DateTime2 { days, ticks };
                let ty = format!("timestamp({scale})");
                read(pg, &identity(catalog, kind, v.clone(), &ty), &[vec![v]]).await;
            }
        }
    }
    for len in [0, 1, 15, 16, 8000] {
        let v = Value::Binary(vec![0; len]);
        read(
            pg,
            &identity(catalog, Kind::VarBinary(8000), v.clone(), "bytea"),
            &[vec![v]],
        )
        .await;
    }
    for bytes in [[0; 16], std::array::from_fn(|i| i as u8)] {
        let v = Value::Guid(bytes);
        read(
            pg,
            &identity(catalog, Kind::Guid, v.clone(), "uuid"),
            &[vec![v]],
        )
        .await;
    }
    let emoji = Text("😀".repeat(2000));
    read(
        pg,
        &identity(catalog, Kind::NVarCharN(4000), emoji.clone(), "text"),
        &[vec![emoji]],
    )
    .await;
}

async fn cache(pg: &mut Session, catalog: &CatalogSnapshot) {
    // Keep SELECT text, result schema and PostgreSQL parameter OID fixed.
    // Only the logical declaration changes across each group.
    let decimal = |precision, scale| Kind::Decimal { precision, scale };
    for kinds in [
        vec![Kind::TinyInt, Kind::SmallInt],
        vec![decimal(12, 2), decimal(13, 2), decimal(13, 3)],
        vec![Kind::DateTime2(2), Kind::DateTime2(3)],
        vec![Kind::VarBinary(16), Kind::VarBinary(17)],
        vec![Kind::NVarCharN(50), Kind::NVarCharN(80)],
    ] {
        let mut prev = None;
        for kind in kinds {
            let mut p = test_plan(
                catalog,
                format!(
                    "SELECT product_id FROM ONLY {TABLE} WHERE product_id=1 AND $1 IS NOT NULL"
                ),
                Kind::Int,
                OutputOrigin::Mapped {
                    occurrence: 0,
                    column_id: 301,
                },
                vec![(0, 301)],
                vec![BindValue::new(kind, Null).unwrap()],
            );
            let stmt = read(pg, &p, &[]).await;
            if let Some(previous) = prev {
                assert_ne!(stmt, previous);
            }
            let v = match kind {
                Kind::TinyInt => Value::TinyInt(1),
                Kind::SmallInt => Value::SmallInt(1),
                Kind::DateTime2(_) => Value::DateTime2 { days: 20, ticks: 1 },
                Kind::Decimal { .. } => Value::Decimal(1),
                Kind::VarBinary(_) => Value::Binary(vec![]),
                Kind::NVarCharN(_) => Text("X".to_owned()),
                _ => unreachable!(),
            };
            p.catalog.as_mut().unwrap().params[0] = BindValue::new(kind, v).unwrap();
            assert_eq!(stmt, read(pg, &p, &[vec![Int(1)]]).await);
            prev = Some(stmt);
        }
    }
}

async fn origins(pg: &mut Session, catalog: &CatalogSnapshot) {
    let p = test_plan(
        catalog,
        format!("SELECT product_id::bigint FROM ONLY {TABLE} WHERE product_id=0"),
        Kind::BigInt,
        OutputOrigin::Computed {
            op: ComputeOp::Cast,
            kind: Kind::BigInt,
            nullable: false,
            columns: vec![(0, 301)],
            slots: vec![],
        },
        vec![(0, 301)],
        vec![],
    );
    read(pg, &p, &[]).await;
    let mut bad = p.clone();
    bad.sql = bad.sql.replace("product_id::bigint", "sku");
    reject(pg, &bad).await; // A mapped int8 cannot masquerade as a computed column.
    let mut bad = p.clone();
    bad.catalog.as_mut().unwrap().dependencies.clear();
    reject(pg, &bad).await;
    let mut bad = p.clone();
    bad.catalog.as_mut().unwrap().dependencies.push((0, 9999));
    reject(pg, &bad).await;
    let mut bad = p.clone();
    if let OutputOrigin::Computed { slots, .. } = &mut bad.catalog.as_mut().unwrap().outputs[0] {
        slots.push(1);
    }
    reject(pg, &bad).await;
    let mut bad = p.clone();
    bad.columns[0].nullable = true;
    reject(pg, &bad).await;
    read(pg, &p, &[]).await;
}

// The following cases also cross the public compiler boundary. In particular,
// arm metadata must be correct even on empty results where no row can reveal
// which CASE branch would have been taken.
async fn expressions(pg: &mut Session, catalog: &CatalogSnapshot) {
    let safe = compile(
        catalog,
        "SELECT CASE WHEN Id>0 THEN 1 ELSE 2147483647+1 END AS Safe FROM dbo.Products WHERE Id=1",
        &[],
    )
    .unwrap();
    let (result, rows) = execute(pg, &safe).await;
    assert_eq!(result, Ok(1), "skipped CASE arm must not overflow");
    assert_eq!(rows, [vec![Int(1)]]);

    for text in [
        "SELECT COALESCE(Id,2147483647+1) AS Safe FROM dbo.Products WHERE Id=1",
        "SELECT ISNULL(Id,2147483647+1) AS Safe FROM dbo.Products WHERE Id=1",
        "SELECT Id FROM dbo.Products WHERE CASE WHEN Id>0 THEN Id ELSE 2147483647+1 END=1",
    ] {
        let p = compile(catalog, text, &[]).unwrap();
        read(pg, &p, &[vec![Int(1)]]).await;
    }
    let chosen = compile(
        catalog,
        "SELECT CASE WHEN Id<0 THEN 1 ELSE 2147483647+1 END AS Safe FROM dbo.Products WHERE Id=1",
        &[],
    )
    .unwrap();
    reject(pg, &chosen).await;
    // Both success and rollback must restore this session's original mode.
    let mode: String = pg
        .client
        .query_one("SHOW plan_cache_mode", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(mode, "auto");

    let full = compile(
        catalog,
        "SELECT CAST(Tier AS smallint) AS T, \
        CASE WHEN Active = CAST(1 AS bit) THEN 1 ELSE CAST(NULL AS int) END AS A, \
        COALESCE(Stock, 0) AS N, ISNULL(Stock, @unit) AS Q, COALESCE(Label, @name) AS L \
        FROM dbo.Products WHERE Id BETWEEN 1 AND 2 ORDER BY Id",
        &[
            (
                "@unit".into(),
                BindValue::new(Kind::SmallInt, Null).unwrap(),
            ),
            (
                "@name".into(),
                BindValue::new(Kind::NVarCharN(80), Null).unwrap(),
            ),
        ],
    )
    .unwrap();
    assert_eq!(
        full.columns.iter().map(|c| c.nullable).collect::<Vec<_>>(),
        [false, true, false, true, true]
    );
    read(
        pg,
        &full,
        &[
            vec![Value::SmallInt(0), Null, Int(0), Null, Text("Huế".into())],
            vec![
                Value::SmallInt(1),
                Int(1),
                Int(-32768),
                Value::SmallInt(-32768),
                Text("Huế ".into()),
            ],
        ],
    )
    .await;
    let mut empty = full.clone();
    let spec = empty.catalog.as_mut().unwrap();
    *spec.params.last_mut().unwrap() = BindValue::Int(Some(0));
    read(pg, &empty, &[]).await;
    for i in 0..empty.columns.len() {
        let mut bad = empty.clone();
        bad.columns[i].nullable = !bad.columns[i].nullable;
        reject(pg, &bad).await;
    }
    for (query, expected) in [
        ("Id NOT IN (1, NULL)", vec![]),
        ("NOT (Active = CAST(1 AS bit))", vec![1, 5]),
        (
            "Id BETWEEN 2 AND 4 AND (Tier=1 OR Active IS NULL)",
            vec![2, 3],
        ),
        (
            "(Id BETWEEN 2 AND 4 AND Tier=1) OR Active IS NULL",
            vec![2, 3, 6],
        ),
    ] {
        let p = compile(
            catalog,
            &format!("SELECT Id FROM dbo.Products WHERE {query} ORDER BY Id"),
            &[],
        )
        .unwrap();
        let want: Vec<_> = expected.into_iter().map(|id| vec![Int(id)]).collect();
        read(pg, &p, &want).await;
    }

    for n in [1235, -1235, 9995] {
        let p = compile(
            catalog,
            "SELECT CAST(@p AS decimal(3,2)) AS Cost FROM dbo.Products WHERE Id=1",
            &[(
                "@p".to_owned(),
                BindValue::new(
                    Kind::Decimal {
                        precision: 5,
                        scale: 3,
                    },
                    Value::Decimal(n),
                )
                .unwrap(),
            )],
        )
        .unwrap();
        if n == 9995 {
            reject(pg, &p).await;
        } else {
            read(pg, &p, &[vec![Value::Decimal(n.signum() * 124)]]).await;
        }
    }
    let overflow = compile(
        catalog,
        "SELECT Id+2147483647 AS SumId FROM dbo.Products WHERE Id=1",
        &[],
    )
    .unwrap();
    reject(pg, &overflow).await;
    let width = compile(
        catalog,
        "SELECT Id+1 AS SumId, Stock-1 AS Previous FROM dbo.Products WHERE Id=2",
        &[],
    )
    .unwrap();
    read(pg, &width, &[vec![Int(3), Int(-32769)]]).await;

    let fallback = compile(
        catalog,
        "SELECT COALESCE(Stock, @u) AS Q FROM dbo.Products WHERE Id=1",
        &[(
            "@u".into(),
            BindValue::new(Kind::SmallInt, Value::SmallInt(12)).unwrap(),
        )],
    )
    .unwrap();
    let replacement = compile(
        catalog,
        "SELECT ISNULL(Stock, @u) AS Q FROM dbo.Products WHERE Id=1",
        &[(
            "@u".into(),
            BindValue::new(Kind::SmallInt, Value::SmallInt(12)).unwrap(),
        )],
    )
    .unwrap();
    assert_eq!(fallback.sql, replacement.sql);
    let expected = [vec![Value::SmallInt(12)]];
    let old = read(pg, &fallback, &expected).await;
    assert_ne!(old, read(pg, &replacement, &expected).await);
}

async fn epochs(backend: &Backend, pg: &mut Session, catalog: &CatalogSnapshot, input: &str) {
    let changed = input.replace(
        "columns = [\n  { id = 301",
        r#"columns = [
  { id = 314, name = "Extra", column = "extra", pg = "int4", tds = "int", nullable = true },
  { id = 301"#,
    );
    let next = Arc::new(catalog.reload(&changed).unwrap());
    assert_eq!(next.epoch(), catalog.epoch() + 1);
    let updated = backend.clone().with_catalog(next.clone());
    updated.probe().await.unwrap();
    let mut fresh = Session::connect(&updated).await.unwrap();
    let query = "SELECT Price FROM dbo.Products WHERE Id=1";
    let before = compile(catalog, query, &[]).unwrap();
    let after = compile(&next, query, &[]).unwrap();
    assert_eq!(before.sql, after.sql);
    let rows = [vec![Value::Decimal(0)]];
    read(pg, &before, &rows).await;
    read(&mut fresh, &after, &rows).await;
    reject(pg, &after).await;
    reject(&mut fresh, &before).await;
    let mut stale = after.clone();
    stale.catalog.as_mut().unwrap().epoch = catalog.epoch();
    reject(&mut fresh, &stale).await;
    read(&mut fresh, &after, &rows).await;
    read(pg, &before, &rows).await;
    let extra = compile(&next, "SELECT Extra FROM dbo.Products WHERE Id=1", &[]).unwrap();
    read(&mut fresh, &extra, &[vec![Null]]).await;
}

async fn guards(backend: &Backend, pg: &mut Session, catalog: &CatalogSnapshot) {
    let p = test_plan(
        catalog,
        format!("SELECT product_id FROM ONLY {TABLE} WHERE product_id=1 AND tier=0"),
        Kind::Int,
        OutputOrigin::Mapped {
            occurrence: 0,
            column_id: 301,
        },
        vec![(0, 301), (0, 303)],
        vec![],
    );
    let statement = read(pg, &p, &[vec![Int(1)]]).await;
    change("replace").await;
    assert_ne!(statement, read(pg, &p, &[]).await);
    let mut count = test_plan(
        catalog,
        format!("SELECT count(*)::integer FROM ONLY {TABLE}"),
        Kind::Int,
        OutputOrigin::CountStar,
        vec![],
        vec![],
    );
    count.columns[0].nullable = true;
    for name in [
        "not_valid",
        "other_column",
        "weakened",
        "length",
        "utf16",
        "scale",
        "timestamp_precision",
        "nullable",
        "select_revoked",
        "inherited_write",
    ] {
        change(name).await;
        assert!(backend.probe().await.is_err(), "{name}");
        reject(pg, &p).await;
        reject(pg, &count).await;
        change("restore").await;
        backend.probe().await.unwrap();
        read(pg, &p, &[]).await;
        read(pg, &count, &[vec![Int(6)]]).await;
    }
}

async fn limits(pg: &mut Session, catalog: &CatalogSnapshot) {
    change("wide").await;
    let mut small = test_plan(
        catalog,
        format!("SELECT product_id FROM ONLY {TABLE} WHERE product_id>=7 ORDER BY 1 LIMIT 1000"),
        Kind::Int,
        OutputOrigin::Mapped {
            occurrence: 0,
            column_id: 301,
        },
        vec![(0, 301)],
        vec![],
    );
    let (result, rows) = execute(pg, &small).await;
    assert_eq!(result, Ok(1000));
    assert_eq!(rows.len(), 1000);
    small.sql = small.sql.replace("LIMIT 1000", "LIMIT 1001");
    let (result, rows) = execute(pg, &small).await;
    assert_eq!(result, Err(crate::TOO_LARGE));
    assert_eq!(rows.len(), 1000);

    let projection = ["label"; 32].join(", ");
    let mut wide = test_plan(
        catalog,
        format!(
            "SELECT {projection} FROM ONLY {TABLE} WHERE product_id>=7 ORDER BY product_id LIMIT 256"
        ),
        Kind::NVarCharN(80),
        OutputOrigin::Mapped {
            occurrence: 0,
            column_id: 311,
        },
        vec![(0, 301), (0, 311)],
        vec![],
    );
    wide.columns[0].nullable = true;
    wide.columns = vec![wide.columns[0].clone(); 32];
    let spec = wide.catalog.as_mut().unwrap();
    spec.outputs = vec![spec.outputs[0].clone(); 32];
    for (n, expected) in [(256, Ok(256)), (257, Err(crate::TOO_LARGE))] {
        wide.sql = wide.sql.replace("LIMIT 256", &format!("LIMIT {n}"));
        let (result, rows) = execute(pg, &wide).await;
        assert_eq!(result, expected);
        assert_eq!(rows.len(), 256);
        assert!(rows.iter().all(|r| r.len() == 32));
    }
}

#[tokio::test]
#[ignore = "requires tests/clients/orm/pg93.py"]
async fn postgres_format_three() {
    let input = LAB3.replace(r#""products""#, r#""Products.3""#);
    let catalog = Arc::new(CatalogSnapshot::parse(&input).unwrap());
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(env::var("PGPASSWORD").unwrap())
        .application_name("posql-catalog-v3");
    let ca = fs::read(env::var("POSQL_PG_CA").unwrap()).unwrap();
    let mut latin = config.clone();
    latin.dbname("latin93");
    let wrong = Backend::new(latin, Some(&ca))
        .unwrap()
        .with_catalog(catalog.clone());
    assert_eq!(wrong.probe().await, Err("PostgreSQL catalog requires UTF8"));
    assert!(matches!(
        Session::connect(&wrong).await,
        Err("PostgreSQL catalog requires UTF8")
    ));
    let backend = Backend::new(config, Some(&ca))
        .unwrap()
        .with_catalog(catalog.clone());
    backend.probe().await.unwrap();
    let mut pg = Session::connect(&backend).await.unwrap();
    numeric(&mut pg, &catalog).await;
    time_and_bytes(&mut pg, &catalog).await;
    cache(&mut pg, &catalog).await;
    origins(&mut pg, &catalog).await;
    expressions(&mut pg, &catalog).await;
    epochs(&backend, &mut pg, &catalog, &input).await;
    guards(&backend, &mut pg, &catalog).await;
    limits(&mut pg, &catalog).await;
    change("done").await;
}
