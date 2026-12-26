//! Test-only helpers. The G8 controller adds this module unchanged to a
//! disposable copy of G7 so both compilers run the very same scale test.
use super::*;

pub(super) fn tls_backend() -> Backend {
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(env::var("PGPASSWORD").unwrap())
        .application_name("posql-sales");
    let ca = fs::read(env::var("POSQL_PG_CA").unwrap()).unwrap();
    Backend::new(config, Some(&ca)).unwrap()
}

pub(super) async fn explain_prepared(pg: &Session, label: &str, query: &QueryPlan, name: &str) {
    let args = if query.params.is_empty() {
        String::new()
    } else {
        let values = query
            .params
            .iter()
            .map(|p| p.unwrap().to_string())
            .collect::<Vec<_>>();
        format!("({})", values.join(","))
    };
    // The server quotes the statement name. Only fixture integers are inlined.
    let result = pg
        .client
        .simple_query(&format!(
            "EXPLAIN (ANALYZE, BUFFERS, COSTS OFF, TIMING OFF, FORMAT JSON) EXECUTE {name}{args}"
        ))
        .await
        .expect("explain sales");
    let SimpleQueryMessage::Row(row) = &result[1] else {
        panic!("missing EXPLAIN row")
    };
    let root = env::var("POSQL_G7_EXPLAIN").unwrap();
    fs::write(
        Path::new(&root).join(format!("{label}.json")),
        row.get(0).unwrap(),
    )
    .unwrap();
}

// Verify the decoded cells before serializing. The fixed names in M contain
// neither quotes nor escapes. No user strings or raw results leave the test.
fn check_rows(rows: &[Vec<Value>], after: i32) -> String {
    use std::fmt::Write;
    let mut page = String::new();
    for (index, row) in rows.iter().enumerate() {
        let order = after + index as i32 + 1;
        let customer = (order + 1) / 2;
        let name = match customer {
            1 => Value::Null,
            2 => Value::Text("Huế".into()),
            3 => Value::Text("Đà Nẵng".into()),
            _ => Value::Text(format!("customer-{customer}")),
        };
        let rank = match customer {
            1 => 0,
            3 => 1,
            _ => customer,
        };
        let paid = match order % 3 {
            1 => Value::Bit(true),
            2 => Value::Bit(false),
            _ => Value::Null,
        };
        assert!(
            row.as_slice()
                == [
                    Value::Int(order),
                    Value::Int(customer),
                    name,
                    Value::Int(rank),
                    paid
                ],
            "wrong cell or order in million-order page"
        );
        page.push('[');
        for (column, value) in row.iter().enumerate() {
            if column > 0 {
                page.push(',');
            }
            match value {
                Value::Null => page.push_str("null"),
                Value::Int(i) => write!(page, "{i}").unwrap(),
                Value::Text(s) => write!(page, "\"{s}\"").unwrap(),
                Value::Bit(b) => write!(page, "{b}").unwrap(),
                _ => panic!("unexpected sales result type"),
            }
        }
        page.push_str("]\n");
    }
    page
}

async fn inspect(
    pg: &Session,
    query: &QueryPlan,
    page: &str,
) -> (String, i64, i64, String, String) {
    let row = pg
        .client
        .query_one(
            "SELECT quote_ident(name), custom_plans, generic_plans,
                encode(sha256(convert_to(statement,'UTF8')), 'hex'),
                encode(sha256($3::bytea), 'hex')
         FROM pg_prepared_statements
         WHERE statement = $1 AND parameter_types = array_fill('int4'::regtype, ARRAY[$2::int4])",
            &[&query.sql, &(query.params.len() as i32), &page.as_bytes()],
        )
        .await
        .expect("expected one prepared SELECT with exact argument types");
    (row.get(0), row.get(1), row.get(2), row.get(3), row.get(4))
}

#[tokio::test]
#[ignore = "tests/g7_pg.py --million owns the disposable scale fixture"]
async fn postgres_sales_million() {
    inspect_pages(false).await;
    if env::var_os("POSQL_G81_WARM").is_some() {
        // The diagnostic gets a fresh session AFTER the four scored plans.
        inspect_pages(true).await;
    }
}

async fn inspect_pages(warm: bool) {
    let backend = tls_backend().with_sql_profile(SqlProfile::SalesV2);
    let mut pg = Session::connect(&backend).await.unwrap();
    let mut catalog = None;
    let mut select = None;
    for (position, after) in [("first", None), ("middle", Some(500_000))] {
        if warm {
            // Allow PostgreSQL to consider a generic plan under its default
            // policy. The server's statement counters below prove reuse.
            for take in [256, 1000].into_iter().cycle().take(10) {
                let plan = match after {
                    None => first(take),
                    Some(_) => next(take, after),
                };
                let rows = checked(&mut pg, &plan, take as usize).await;
                check_rows(&rows, after.unwrap_or(0));
            }
        }
        for take in [256, 1000] {
            let label = format!("{position}{take}");
            let query = match after {
                None => first(take),
                Some(_) => next(take, after),
            };
            assert!(
                query
                    .params
                    .iter()
                    .copied()
                    .eq([Some(take)].into_iter().chain(after.map(Some)))
            );
            assert!(
                query
                    .columns
                    .iter()
                    .map(|c| (c.name.as_str(), c.kind, c.nullable))
                    .eq([
                        ("OrderId", Kind::Int, false),
                        ("CustomerId", Kind::Int, false),
                        ("Name", Kind::NVarChar, true),
                        ("RankKey", Kind::Int, false),
                        ("Paid", Kind::Bit, true),
                    ])
            );
            let rows = checked(&mut pg, &query, take as usize).await;
            let page = check_rows(&rows, after.unwrap_or(0));
            let (name, custom, generic, sql_sha, page_sha) = inspect(&pg, &query, &page).await;
            let check = prepared_name(&pg, &CHECK_SALES).await;
            if let Some(previous) = &catalog {
                assert!(previous == &check, "same source re-prepared catalog");
            }
            if let Some(previous) = &select {
                // J1 256 -> 1000 reuses, J1 -> J2 replaces, J2 256 -> 1000 reuses.
                assert_eq!(previous == &name, take == 1000);
            }
            let (tag, prefix) = if warm {
                ("G81WARM", "warm-")
            } else {
                ("G8PLAN", "")
            };
            explain_prepared(&pg, &format!("{prefix}{label}"), &query, &name).await;
            let (observed, next_custom, next_generic, _, _) = inspect(&pg, &query, &page).await;
            assert_eq!(name, observed);
            assert_eq!(next_custom + next_generic, custom + generic + 1);
            println!(
                "{tag} {label} {sql_sha} {page_sha} {custom} {generic} {next_custom} {next_generic}"
            );
            select = Some(name);
            catalog = Some(check);
        }
    }
}
