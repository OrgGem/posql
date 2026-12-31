//! Observe PostgreSQL RowDescription independently of the gateway, on the local fixture only.
use std::env::var;
use tokio_postgres::{
    Config, NoTls, Statement,
    types::{ToSql, Type},
};

fn check_origins(stmt: &Statement, expected: &[(Option<u32>, Option<i16>)], label: &str) {
    let origins: Vec<_> = stmt
        .columns()
        .iter()
        .map(|column| {
            assert_eq!(column.type_(), &Type::INT4, "{label}");
            assert_eq!(column.type_modifier(), -1, "{label}");
            (column.table_oid(), column.column_id())
        })
        .collect();
    assert_eq!(origins, expected, "{label}");
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let (client, connection) = Config::new()
        .host("127.0.0.1")
        .port(var("PGPORT").unwrap().parse().unwrap())
        .dbname("postgres")
        .user("posql_reader")
        .password(var("PGPASSWORD").unwrap())
        .options("-c default_transaction_read_only=on -c plan_cache_mode=force_generic_plan")
        .connect(NoTls)
        .await
        .unwrap();
    let task = tokio::spawn(connection);
    let tables = client
        .query_one(
            "SELECT 'public.customers'::regclass::oid, 'public.orders'::regclass::oid",
            &[],
        )
        .await
        .unwrap();
    let c = Some(tables.get::<_, u32>(0));
    let o = Some(tables.get::<_, u32>(1));
    let joined = &[
        (c, Some(1)),
        (c, Some(4)),
        (o, Some(1)),
        (o, Some(2)),
        (o, Some(3)),
    ][..];
    let scalar = &[(c, Some(1)), (None, None)][..];
    let mut executions = 0;
    for (label, sql, expected, samples) in [
        ("R58", "SELECT t.v0,t.v1,o.order_id,o.customer_id,o.previous_order_id
           FROM (SELECT customer_id AS v0,region_id AS v1 FROM ONLY public.customers
                 ORDER BY customer_id LIMIT $2::int4 OFFSET $1::int4) t
           LEFT JOIN ONLY public.orders o ON t.v0=o.customer_id
           ORDER BY t.v0,o.order_id DESC NULLS LAST LIMIT 1001",
           joined,vec![(vec![1,2],3),(vec![9,2],0)]),
        ("R59", "SELECT c.customer_id,c.region_id,t.v0,t.v1,t.v2
           FROM ONLY public.customers c LEFT JOIN (
           SELECT order_id AS v0,customer_id AS v1,previous_order_id AS v2
           FROM ONLY public.orders WHERE order_id >= $1::int4) t ON c.customer_id=t.v1
           WHERE c.customer_id <= $2::int4 ORDER BY c.customer_id,t.v0 DESC NULLS LAST LIMIT 1001",
           joined,vec![(vec![102,2],3),(vec![107,6],6),(vec![101,0],0)]),
        ("R61", "SELECT c.customer_id,(SELECT count(*)::int4 FROM ONLY public.orders o
           WHERE c.customer_id=o.customer_id) FROM ONLY public.customers c
           WHERE c.customer_id <= $1::int4 ORDER BY c.customer_id LIMIT 1001",
           scalar,vec![(vec![6],6),(vec![0],0)]),
        ("R62", "SELECT c.customer_id,(SELECT o.order_id FROM ONLY public.orders o
           WHERE c.customer_id=o.customer_id ORDER BY o.order_id LIMIT $1::int4)
           FROM ONLY public.customers c WHERE c.customer_id <= $2::int4 ORDER BY c.customer_id LIMIT 1001",
           scalar,vec![(vec![1,6],6),(vec![1,0],0)])
    ] {
        let stmt=client.prepare(sql).await.unwrap();
        check_origins(&stmt, expected, label);
        for (args,n) in samples {
            let args:Vec<_>=args.iter().map(|v| v as &(dyn ToSql + Sync)).collect();
            let rows=client.query(&stmt,&args).await.unwrap();
            assert_eq!(rows.len(),n,"{label}");
            executions+=1;
        }
    }
    // T98.02 variants. Order 101 has shipments (201, 5) and (202, NULL).
    // PostgreSQL's default NULL placement would reverse both expected results.
    for (order, day) in [("ASC NULLS FIRST", None), ("DESC NULLS LAST", Some(5))] {
        let sql = format!(
            "SELECT a.order_id,
               (SELECT count(*)::int4 FROM ONLY public.shipments b WHERE b.order_id=a.order_id),
               (SELECT b.delivered_day FROM ONLY public.shipments b WHERE b.order_id=a.order_id
                ORDER BY b.delivered_day {order}, b.shipment_id ASC LIMIT $1::int4)
             FROM ONLY public.orders a WHERE a.order_id=101"
        );
        let stmt = client.prepare(&sql).await.unwrap();
        check_origins(&stmt, &[(o, Some(1)), (None, None), (None, None)], order);
        let row = client.query_one(&stmt, &[&1i32]).await.unwrap();
        assert_eq!(row.get::<_, i32>(0), 101, "{order}");
        assert_eq!(row.get::<_, i32>(1), 2, "{order}");
        assert_eq!(row.get::<_, Option<i32>>(2), day, "{order}");
        executions += 1;
    }
    drop(client);
    task.await.unwrap().unwrap();
    assert_eq!(executions, 11);
    println!("PASS six PG statement descriptions and eleven executions on loopback");
}
