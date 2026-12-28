//! PLAN-96. EXPLAIN the actual prepared statement, outside any timed phase.
use super::*;
use tokio_postgres::SimpleQueryMessage;

pub(super) async fn uses(pg: &Session, name: &str) -> (i64, i64) {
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

pub(super) async fn diagnose(pg: &mut Session, catalog: &CatalogSnapshot, n: i32) {
    assert!(matches!(n, 1000 | 10_000 | 100_000));
    let anchor = 4 * n / 5;
    let skip = 2 * (anchor - if n == 1000 { 0 } else { 100 });
    for (page, after, skipped) in [("deep", anchor, skip), ("first", 0, 0)] {
        if page == "first" && n != 100_000 {
            continue;
        }
        let expected = (after + 1..=after + 50)
            .flat_map(|id| [1, 2].map(move |line| vec![Int(id), Int(line), Int(line)]))
            .collect::<Vec<_>>();
        let seek = query(
            catalog,
            ef("R42"),
            &[("@p", 100), ("@afterId", after), ("@afterLine", 2)],
        );
        let offset = query(catalog, O42, &[("@p", skipped), ("@p1", 100)]);
        assert_eq!(seek.columns, offset.columns);
        for (code, plan, args) in [
            ("R42", seek, vec![100, after, 2]),
            ("O42", offset, vec![skipped, 100]),
        ] {
            let params = &plan.catalog.as_ref().unwrap().params;
            assert_eq!(
                *params,
                args.iter()
                    .map(|n| BindValue::Int(Some(*n)))
                    .collect::<Vec<_>>()
            );
            let name = read(pg, &plan, &expected).await;
            assert_eq!(name, read(pg, &plan, &expected).await);
            assert!(
                name.strip_prefix('s')
                    .is_some_and(|id| id.parse::<u64>().is_ok())
            );
            assert_eq!(uses(pg, &name).await, (2, 0));

            // Only fixed lab integers and a validated driver statement name.
            let values = args
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let sql = format!(
                "EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, FORMAT JSON) EXECUTE \"{name}\"({values})"
            );
            for (mode, count) in [("generic", (3, 0)), ("custom", (3, 1))] {
                let config =
                    format!("BEGIN READ ONLY; SET LOCAL plan_cache_mode = force_{mode}_plan");
                pg.client.batch_execute(&config).await.unwrap();
                let messages = pg.client.simple_query(&sql).await.unwrap();
                pg.client.batch_execute("COMMIT").await.unwrap();
                assert_eq!(uses(pg, &name).await, count);
                let SimpleQueryMessage::Row(row) = &messages[1] else {
                    panic!("missing EXPLAIN")
                };
                let json = row.get(0).unwrap().replace('\n', " ");
                println!("\nG96PLAN {code} {page} {mode} {values} {json}");
            }
        }
    }
}
