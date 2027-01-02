//! Independent, read-only PostgreSQL answers on the G9.9 fixture.
//! Never execute SQL from either input or invoke the gateway compiler.
use serde_json::Value;
use std::env::var;
use tokio_postgres::{
    Client, Config, NoTls,
    types::{ToSql, Type},
};

type Bag = Vec<Option<i32>>;

// array_position compares with IS NOT DISTINCT FROM, including null == null
// for LINQ Contains. Raw SQL IN/NOT IN must instead preserve UNKNOWN.
fn sql(key: &str) -> &'static str {
    match key {
        "R73" => "SELECT customer_id, region_id FROM ONLY public.customers
            WHERE array_position($1::int4[], region_id) IS NOT NULL ORDER BY customer_id",
        "R74" => "SELECT customer_id, region_id FROM ONLY public.customers
            WHERE array_position($1::int4[], region_id) IS NULL ORDER BY customer_id",
        "R75" => "SELECT customer_id, region_id FROM ONLY public.customers
            WHERE array_position($1::int4[], customer_id) IS NULL ORDER BY customer_id",
        "R76" => "SELECT order_id, customer_id FROM ONLY public.orders
            WHERE array_position($1::int4[], order_id) IS NOT NULL ORDER BY order_id",
        "R77" => "SELECT order_id, customer_id FROM ONLY public.orders
            WHERE array_position($1::int4[], customer_id) IS NULL ORDER BY order_id",
        "R78" => "SELECT order_id, previous_order_id FROM ONLY public.orders
            WHERE array_position($1::int4[], previous_order_id) IS NOT NULL ORDER BY order_id",
        "R79" => "SELECT order_id, previous_order_id FROM ONLY public.orders
            WHERE array_position($1::int4[], previous_order_id) IS NULL ORDER BY order_id",
        "R80" => "SELECT l.order_id, l.line_no, o.customer_id FROM ONLY public.order_lines l
            JOIN ONLY public.orders o ON o.order_id = l.order_id
            WHERE array_position($1::int4[], o.customer_id) IS NOT NULL ORDER BY l.order_id, l.line_no",
        "T910.01" => "SELECT customer_id FROM ONLY public.customers
            WHERE customer_id IN (SELECT unnest($1::int4[])) ORDER BY customer_id",
        "T910.02" => "SELECT customer_id FROM ONLY public.customers
            WHERE customer_id NOT IN (SELECT unnest($1::int4[])) ORDER BY customer_id",
        "T910.03" => "SELECT customer_id FROM ONLY public.customers
            WHERE region_id NOT IN (SELECT unnest($1::int4[])) ORDER BY customer_id",
        "T910.04" => "SELECT customer_id FROM ONLY public.customers
            WHERE region_id IN (SELECT unnest($1::int4[])) ORDER BY customer_id",
        "T910.05" => "SELECT order_id FROM ONLY public.orders
            WHERE previous_order_id NOT IN (SELECT unnest($1::int4[])) ORDER BY order_id",
        "T910.06" => "SELECT order_id FROM ONLY public.orders
            WHERE previous_order_id IN (SELECT unnest($1::int4[])) ORDER BY order_id",
        "T910.07" => "SELECT order_id FROM ONLY public.orders o
            WHERE EXISTS (SELECT 1 FROM unnest($1::int4[]) AS v(x)
                          WHERE v.x IS NOT DISTINCT FROM o.previous_order_id) ORDER BY order_id",
        "T910.08" => "SELECT order_id FROM ONLY public.orders o
            WHERE NOT EXISTS (SELECT 1 FROM unnest($1::int4[]) AS v(x)
                              WHERE v.x IS NOT DISTINCT FROM o.previous_order_id) ORDER BY order_id",
        "T910.09" => "SELECT c.customer_id, o.order_id FROM ONLY public.customers c
            LEFT JOIN ONLY public.orders o ON o.customer_id = c.customer_id
            WHERE c.customer_id IN (SELECT unnest($1::int4[]))
            ORDER BY c.customer_id, o.order_id NULLS FIRST",
        "T910.10" => "SELECT order_id FROM ONLY public.orders
            WHERE customer_id IN (SELECT unnest($1::int4[]))
              AND order_id NOT IN (SELECT unnest($2::int4[])) ORDER BY order_id",
        _ => panic!("unexpected key {key}"),
    }
}

async fn check(client: &Client, case: &Value, key: &str, bags: &[Bag]) -> usize {
    let id = case["id"].as_str().unwrap();
    let stmt = client.prepare(sql(key)).await.unwrap();
    assert_eq!(stmt.params(), vec![Type::INT4_ARRAY; bags.len()], "{id}");
    for col in stmt.columns() {
        assert_eq!(
            (col.type_(), col.type_modifier()),
            (&Type::INT4, -1),
            "{id}"
        );
        assert!(
            col.table_oid().is_some() && col.column_id().is_some(),
            "{id}"
        );
    }
    let params: Vec<_> = bags.iter().map(|v| v as &(dyn ToSql + Sync)).collect();
    let rows = client.query(&stmt, &params).await.unwrap();
    let got: Vec<Vec<Option<i32>>> = rows
        .iter()
        .map(|row| (0..row.len()).map(|i| row.get(i)).collect())
        .collect();
    assert_eq!(serde_json::to_value(&got).unwrap(), case["rows"], "{id}");
    got.len()
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let (client, connection) = Config::new()
        .host("127.0.0.1")
        .port(var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(var("PGPASSWORD").unwrap())
        .options("-c default_transaction_read_only=on")
        .connect(NoTls)
        .await
        .unwrap();
    let task = tokio::spawn(connection);
    let input: Value = serde_json::from_str(include_str!("cases.json")).unwrap();
    let cases = input["cases"].as_array().unwrap();
    let extra: Vec<Value> = serde_json::from_str(include_str!("tsql.json")).unwrap();
    assert_eq!((cases.len(), extra.len()), (32, 10));
    let (mut linq, mut tsql) = (0, 0);
    for (i, case) in cases.iter().enumerate() {
        let key = format!("R{}", 73 + i / 4);
        let id = format!("{key}.{:02}", 1 + i % 4);
        assert_eq!(case["id"], id);
        let [bag]: [Bag; 1] = serde_json::from_value(case["args"].clone()).unwrap();
        match id.as_str() {
            "R73.01" | "R76.01" | "R77.01" | "R78.01" | "R79.01" | "R80.01" => {
                assert!(bag.is_empty())
            }
            "R73.03" => assert_eq!(bag, [Some(10), None, Some(10)]),
            "R75.04" => assert_eq!(bag, [Some(i32::MIN), Some(i32::MAX)]),
            "R76.04" => assert!(bag.iter().copied().eq((1..=256).map(Some))),
            _ => {}
        }
        linq += check(&client, case, &key, &[bag]).await;
    }
    for (i, case) in extra.iter().enumerate() {
        let id = format!("T910.{:02}", i + 1);
        assert_eq!(case["id"], id);
        let bind = |name: &str| serde_json::from_value::<Bag>(case["binds"][name].clone()).unwrap();
        let bags = match id.as_str() {
            "T910.01" => vec![(1..=32).map(Some).collect()],
            "T910.02" => vec![(4..=20).map(Some).collect()],
            "T910.03" => vec![vec![Some(10), None]],
            "T910.04" => vec![vec![Some(20), None]],
            "T910.10" => vec![bind("bag"), bind("skip")],
            _ => vec![bind("bag")],
        };
        tsql += check(&client, case, &id, &bags).await;
    }
    assert_eq!((linq, tsql), (126, 27));
    println!(
        "PostgreSQL references: 32 LINQ + 10 T-SQL, {linq} + {tsql} rows, int4[] including NULL, empty and 256 elements"
    );
    drop(client);
    task.await.unwrap().unwrap();
}
