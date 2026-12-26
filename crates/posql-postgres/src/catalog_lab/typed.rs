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
    let backend = Backend::new(config, Some(&ca))
        .unwrap()
        .with_catalog(catalog.clone());
    backend.probe().await.unwrap();
    let mut pg = Session::connect(&backend).await.unwrap();
    numeric(&mut pg, &catalog).await;
    time_and_bytes(&mut pg, &catalog).await;
    cache(&mut pg, &catalog).await;
    origins(&mut pg, &catalog).await;
    guards(&backend, &mut pg, &catalog).await;
    limits(&mut pg, &catalog).await;
    change("done").await;
}
