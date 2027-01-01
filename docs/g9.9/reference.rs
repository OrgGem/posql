//! Independent SQL over the fixed PostgreSQL lab, without a T-SQL translator.
use serde_json::Value;
use std::env::var;
use tokio_postgres::{Config, NoTls, types::Type};

fn sql(key: &str) -> &'static str {
    match key {
        "R63" => {
            "SELECT json_build_array(product_id,price::text)::text FROM ONLY public.products WHERE product_id<=$1 ORDER BY product_id"
        }
        "R64" => {
            "SELECT json_build_array(product_id,extract(year from published_on)::int,extract(month from published_on)::int,extract(day from published_on)::int)::text FROM ONLY public.products WHERE product_id<=$1 ORDER BY product_id"
        }
        "R65" => {
            "SELECT json_build_array(product_id,to_char(updated_at,'YYYY-MM-DD'))::text FROM ONLY public.products WHERE extract(year from updated_at)::int=$1 ORDER BY product_id"
        }
        "R66" => {
            "SELECT json_build_array(product_id,updated_at::date-published_on)::text FROM ONLY public.products WHERE product_id<=$1 ORDER BY product_id"
        }
        "R67" => {
            "SELECT json_build_array(product_id,(price*2)::numeric(13,2)::text)::text FROM ONLY public.products WHERE product_id<=$1 ORDER BY product_id"
        }
        "R68" => {
            "SELECT json_build_array(product_id,(price*price)::numeric(25,4)::text)::text FROM ONLY public.products WHERE product_id<=$1 AND product_id!=5 ORDER BY product_id"
        }
        "R69" => {
            "SELECT json_build_array(l.order_id,l.line_no,(l.quantity*p.price)::numeric(25,4)::text)::text FROM ONLY public.order_lines l JOIN ONLY public.products p USING(product_id) WHERE l.order_id<=$1 ORDER BY l.order_id,l.line_no"
        }
        "R70" => {
            "SELECT json_build_array(payment_id,coalesce(amount::text,'0.00'))::text FROM ONLY public.payments WHERE payment_id<=$1 ORDER BY payment_id"
        }
        "R71" => {
            "SELECT json_build_array(o.order_id,p.payment_id,coalesce(p.amount::text,'0.00'))::text FROM ONLY public.orders o LEFT JOIN ONLY public.payments p USING(order_id) WHERE o.order_id<=$1 ORDER BY o.order_id,p.payment_id NULLS FIRST"
        }
        "R72" => {
            "SELECT json_build_array(l.order_id,l.line_no,(l.line_total-p.price)::numeric(13,2)::text)::text FROM ONLY public.order_lines l JOIN ONLY public.products p USING(product_id) WHERE l.order_id<=$1 AND 2*p.price<=l.line_total ORDER BY l.order_id,l.line_no"
        }
        "T99.01" => {
            "SELECT json_build_array(product_id,published_on-updated_at::date)::text FROM ONLY public.products WHERE product_id<=4 ORDER BY product_id"
        }
        "T99.02" => {
            "SELECT json_build_array(product_id,extract(month from updated_at)::int)::text FROM ONLY public.products WHERE extract(day from published_on)=29 ORDER BY product_id"
        }
        "T99.03" => {
            "SELECT json_build_array(payment_id,(amount*2)::numeric(13,2)::text)::text FROM ONLY public.payments WHERE payment_id<=104 ORDER BY payment_id"
        }
        "T99.04" => {
            "SELECT json_build_array(l.order_id,l.line_no,(l.quantity*p.price)::numeric(23,2)::text)::text FROM ONLY public.order_lines l JOIN ONLY public.products p USING(product_id) WHERE l.order_id<=103 ORDER BY l.order_id,l.line_no"
        }
        "T99.05" => {
            "SELECT json_build_array(payment_id,coalesce(amount,payment_id)::numeric(12,2)::text)::text FROM ONLY public.payments WHERE payment_id<=104 ORDER BY payment_id"
        }
        "T99.06" => {
            "SELECT json_build_array(l.order_id,l.line_no,l.line_total::text)::text FROM ONLY public.order_lines l JOIN ONLY public.products p USING(product_id) WHERE l.order_id<=106 AND 2*p.price>l.line_total ORDER BY l.order_id,l.line_no"
        }
        "T99.07" => {
            "SELECT json_build_array(product_id,extract(year from updated_at)::int)::text FROM ONLY public.products WHERE published_on+1=updated_at::date ORDER BY product_id"
        }
        "T99.08" => {
            "SELECT json_build_array(o.order_id,p.payment_id,(2*coalesce(p.amount,0))::numeric(13,2)::text)::text FROM ONLY public.orders o LEFT JOIN ONLY public.payments p USING(order_id) WHERE o.order_id<=104 ORDER BY o.order_id,p.payment_id NULLS FIRST"
        }
        _ => panic!("unexpected case"),
    }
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
    let extra: Vec<Value> = serde_json::from_str(include_str!("tsql.json")).unwrap();
    let mut count = 0;
    for case in input["cases"]
        .as_array()
        .unwrap()
        .iter()
        .chain(extra.iter())
    {
        let key = case["id"].as_str().unwrap();
        let rows = if key.starts_with('R') {
            let n: i32 = case["args"][0].as_i64().unwrap().try_into().unwrap();
            client.query(sql(&key[..3]), &[&n]).await
        } else {
            client.query(sql(key), &[]).await
        }
        .unwrap();
        let got: Vec<Value> = rows
            .iter()
            .map(|row| serde_json::from_str(row.get::<_, &str>(0)).unwrap())
            .collect();
        assert_eq!(Value::Array(got), case["rows"], "{key}");
        count += rows.len();
    }
    assert_eq!(count, 143);
    let probe = client
        .prepare(
            "SELECT product_id,price,price+price,(price+price)::numeric(13,2),
         price*price,(price*price)::numeric(25,4),updated_at::date,
         extract(year from updated_at)::int,
         coalesce(price,$1::numeric(1,1))::numeric(12,2),
         coalesce(price,price)::numeric(12,2),
         (product_id*price)::numeric(23,2),
         (product_id::numeric(12,2)*price)::numeric(25,4)
         FROM ONLY public.products WHERE false",
        )
        .await
        .unwrap();
    assert_eq!(probe.params(), &[Type::NUMERIC]);
    let num = |p, s| 4 + (p << 16) + s;
    let expected = [
        (Type::INT4, -1),
        (Type::NUMERIC, num(12, 2)),
        (Type::NUMERIC, -1),
        (Type::NUMERIC, num(13, 2)),
        (Type::NUMERIC, -1),
        (Type::NUMERIC, num(25, 4)),
        (Type::DATE, -1),
        (Type::INT4, -1),
        (Type::NUMERIC, num(12, 2)),
        (Type::NUMERIC, num(12, 2)),
        (Type::NUMERIC, num(23, 2)),
        (Type::NUMERIC, num(25, 4)),
    ];
    assert_eq!(probe.columns().len(), expected.len());
    for (i, (column, (ty, tm))) in probe.columns().iter().zip(expected).enumerate() {
        assert_eq!((column.type_(), column.type_modifier()), (&ty, tm));
        assert_eq!(column.table_oid().is_some(), i < 2);
        assert_eq!(column.column_id().is_some(), i < 2);
    }
    let wide = client.query_one(
        "SELECT (price*price)::numeric(25,4)::text FROM ONLY public.products WHERE product_id=5",
        &[],
    ).await.unwrap();
    assert_eq!(wide.get::<_, &str>(0), "99999999999800000000.0001");
    // Simulate assigning product 5 to line (101, 2) without changing the fixture.
    let boundary = client
        .query_one(
            "SELECT (p.price+p.price)::numeric(13,2)::text, l.line_total::text,
         (p.price+p.price)::numeric(13,2) <= l.line_total
         FROM ONLY public.order_lines l CROSS JOIN ONLY public.products p
         WHERE l.order_id=101 AND l.line_no=2 AND p.product_id=5",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(boundary.get::<_, &str>(0), "19999999999.98");
    assert_eq!(boundary.get::<_, &str>(1), "19.98");
    assert!(!boundary.get::<_, bool>(2));
    println!(
        "PostgreSQL references: 40 + 8 cases, {count} rows, 12 column origins/typmods, exact wide decimal"
    );
    drop(client);
    task.await.unwrap().unwrap();
}
