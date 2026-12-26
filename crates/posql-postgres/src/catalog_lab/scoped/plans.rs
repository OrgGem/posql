//! Isolated EXPLAIN on the same named statement that the production
//! adapter actually prepared and reused. Never runs in a benchmark worker.
use super::*;
use tokio_postgres::types::FromSql;

const LEGACY: &str = include_str!("../../../../../docs/g9.4/linq.md");
const NEW: &str = include_str!("../../../../../docs/g9.5/linq.md");

// The lab harness consumes this PG JSON without enabling an additional
// driver feature in production. Only whitelisted counters are persisted.
struct Json<'a>(&'a str);

impl<'a> FromSql<'a> for Json<'a> {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn std::error::Error + Sync + Send>> {
        Ok(Self(std::str::from_utf8(raw)?))
    }

    fn accepts(ty: &Type) -> bool {
        *ty == Type::JSON
    }
}

async fn uses(pg: &Session, name: &str) -> (i64, i64) {
    let row = pg
        .client
        .query_one(
            "SELECT generic_plans,custom_plans FROM pg_prepared_statements WHERE name=$1",
            &[&name],
        )
        .await
        .unwrap();
    (row.get(0), row.get(1))
}

pub(super) async fn diagnose(pg: &mut Session, catalog: &CatalogSnapshot) {
    for (code, doc, n, expected) in [
        ("R16", LEGACY, 9, 501),
        ("R17", LEGACY, 250, 900),
        ("R32", NEW, 3, 500),
        ("R34", NEW, 1000, 1000),
    ] {
        let marker = format!("-- {code} @n=Int(0,0,0)\n");
        let sql = doc
            .split_once(&marker)
            .unwrap()
            .1
            .split_once("\n```")
            .unwrap()
            .0;
        let plan = bound(catalog, sql, Some(n));
        assert_eq!(
            plan.catalog.as_ref().unwrap().params,
            [BindValue::Int(Some(n))]
        );
        let (result, rows) = execute(pg, &plan).await;
        assert_eq!(result, Ok(expected));
        let name = read(pg, &plan, &rows).await;
        assert!(
            name.strip_prefix('s')
                .is_some_and(|id| id.parse::<u64>().is_ok())
        );
        assert_eq!(uses(pg, &name).await, (2, 0));

        for (mode, want) in [("generic", (3, 0)), ("custom", (3, 1))] {
            let settings =
                format!("BEGIN READ ONLY; SET LOCAL plan_cache_mode = force_{mode}_plan");
            pg.client.batch_execute(&settings).await.unwrap();
            // EXPLAIN EXECUTE is a utility command. The statement name
            // comes from the driver, and n is a fixed integer in this lab.
            let explain =
                format!("EXPLAIN (ANALYZE,BUFFERS,TIMING OFF,FORMAT JSON) EXECUTE \"{name}\"({n})");
            let row = pg.client.query_one(&explain, &[]).await.unwrap();
            pg.client.batch_execute("COMMIT").await.unwrap();
            assert_eq!(uses(pg, &name).await, want);
            let Json(json) = row.get(0);
            println!("\nG95PLAN {code} {mode} {}", json.replace('\n', " "));
        }
    }
}
