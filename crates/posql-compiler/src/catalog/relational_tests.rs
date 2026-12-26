use super::*;
use posql_core::{JoinKind, RelationPlan};

const V4: &str = include_str!("../../../posql-catalog/src/lab-v4.toml");
const V3: &str = include_str!("../../../posql-catalog/src/lab-v3.toml");
fn read(mapping: &str, sql: &str, args: &[(String, BindValue)]) -> Result<QueryPlan> {
    compile_catalog_typed(&CatalogSnapshot::parse(mapping)?, sql, args)
}
fn query(sql: &str) -> Result<QueryPlan> {
    read(V4, sql, &[])
}
fn bound(sql: &str) -> Result<QueryPlan> {
    read(V4, sql, &[("@n".into(), BindValue::Int(None))])
}
fn shape(plan: &QueryPlan) -> &RelationPlan {
    plan.catalog.as_ref().unwrap().relation.as_ref().unwrap()
}
fn nulls(plan: &QueryPlan) -> Vec<bool> {
    plan.columns.iter().map(|c| c.nullable).collect()
}

// Provider syntax frozen from EF Core. No dependency on documentation at build time.
const R15:&str = "SELECT [o].[Id] AS [OrderId], [o0].[LineNo], [c].[Id] AS [CustomerId], [p].[Id] AS [ProductId], [p].[Sku], [o0].[LineTotal]
FROM [dbo].[Orders] AS [o]
INNER JOIN [dbo].[Customers] AS [c] ON [o].[CustomerId] = [c].[Id]
INNER JOIN [dbo].[OrderLines] AS [o0] ON [o].[Id] = [o0].[OrderId]
INNER JOIN [dbo].[Products] AS [p] ON [o0].[ProductId] = [p].[Id]
WHERE [o].[Id] <= @n
ORDER BY [o].[Id], [o0].[LineNo]";
const R16: &str = "SELECT [c].[Id] AS [CustomerId], [o].[Id] AS [OrderId]
FROM [dbo].[Customers] AS [c]
LEFT JOIN [dbo].[Orders] AS [o] ON [c].[Id] = [o].[CustomerId]
WHERE [c].[Id] <= @n
ORDER BY [c].[Id], [o].[Id]";
const R17:&str = "SELECT [o].[Id] AS [OrderId], [o0].[LineNo], [p].[Id] AS [ProductId], [r].[Id] AS [RegionId], [p0].[Id] AS [PaymentId], [p0].[Amount]
FROM [dbo].[Orders] AS [o]
INNER JOIN [dbo].[Customers] AS [c] ON [o].[CustomerId] = [c].[Id]
INNER JOIN [dbo].[OrderLines] AS [o0] ON [o].[Id] = [o0].[OrderId]
INNER JOIN [dbo].[Products] AS [p] ON [o0].[ProductId] = [p].[Id]
LEFT JOIN [dbo].[Regions] AS [r] ON [c].[RegionId] = [r].[Id]
LEFT JOIN [dbo].[Payments] AS [p0] ON [o].[Id] = [p0].[OrderId]
WHERE [o].[Id] <= @n
ORDER BY [o].[Id], [o0].[LineNo], [p0].[Id]";
const R18: &str = "SELECT [o].[Id] AS [OrderId], [o0].[Id] AS [PriorId]
FROM [dbo].[Orders] AS [o]
LEFT JOIN [dbo].[Orders] AS [o0] ON [o].[PreviousOrderId] = [o0].[Id]
WHERE [o].[Id] <= @n
ORDER BY [o].[Id]";

#[test]
fn ef_invoice_customer_payments_and_predecessor_joins() {
    for (sql, tables, nullable) in [
        (R15, vec![40, 10, 50, 30], vec![false; 6]),
        (R16, vec![10, 40], vec![false, true]),
        (
            R17,
            vec![40, 10, 50, 30, 20, 60],
            vec![false, false, false, true, true, true],
        ),
        (R18, vec![40, 40], vec![false, true]),
    ] {
        let plan = bound(sql).unwrap_or_else(|e| panic!("{sql}: {e}"));
        assert!(read(V3, sql, &[("@n".into(), BindValue::Int(None))]).is_err());
        assert_eq!(shape(&plan).tables, tables);
        assert_eq!(nulls(&plan), nullable);
        assert_eq!(plan.sql.matches(" ONLY ").count(), tables.len());
        assert!(plan.sql.ends_with(" LIMIT 1001"));
        let cat = plan.catalog.as_ref().unwrap();
        assert_eq!(cat.params, [BindValue::Int(None)]);
        for j in &shape(&plan).joins {
            assert!(cat.dependencies.contains(&j.from));
            assert!(cat.dependencies.contains(&j.to));
        }
        assert!(!plan.sql.contains('@'));
    }
    let invoice = bound(R15).unwrap();
    assert_eq!(invoice.columns[4].kind, Kind::BigInt);
    assert_eq!(
        invoice.columns[5].kind,
        Kind::Decimal {
            precision: 12,
            scale: 2
        }
    );
    let reverse = bound(R16).unwrap();
    let edge = shape(&reverse).joins[0];
    assert_eq!((edge.from, edge.to), ((1, 402), (0, 101)));
    assert!(reverse.sql.contains(r#"t1."order_id" ASC NULLS FIRST"#));
    let prior = bound(R18).unwrap();
    assert_eq!(shape(&prior).joins[0].to, (1, 401));
    assert_eq!(shape(&prior).joins[0].from, (0, 403));
    assert_eq!(
        prior.catalog.as_ref().unwrap().outputs[1],
        OutputOrigin::Mapped {
            occurrence: 1,
            column_id: 401
        }
    );
}

#[test]
fn join_graph_is_checked_from_the_catalog_not_from_tables_or_alias_spellings() {
    let config = V4
        .replace("Orders", "Invoices")
        .replace("\"orders\"", "\"More.Orders\"")
        .replace("order_id\"", "order key\"")
        .replace("PreviousOrderId", "PriorId");
    let plan = read(
        &config,
        "SELECT a.Id, b.Id AS Previous FROM dbo.Invoices a JOIN dbo.Invoices b ON b.Id = a.PriorId",
        &[],
    )
    .unwrap();
    assert_eq!(shape(&plan).tables, [40, 40]);
    assert!(plan.sql.contains(
        r#"ONLY "public"."More.Orders" AS t1 ON t1."order key" = t0."previous_order key""#
    ));
    assert!(!plan.sql.contains("Previous"));
}

#[test]
fn right_join_extends_the_entire_left_tree_and_full_preserves_both() {
    let sql = "SELECT c.Id AS C,o.Id AS O,p.Id AS P FROM dbo.Orders o
             INNER JOIN dbo.Customers c ON c.Id=o.CustomerId
             RIGHT JOIN dbo.Payments p ON p.OrderId=o.Id ORDER BY c.Id DESC,o.Id,p.Id";
    let plan = query(sql).unwrap();
    assert_eq!(nulls(&plan), [true, true, false]);
    assert_eq!(shape(&plan).joins[1].kind, JoinKind::Right);
    assert!(plan.sql.ends_with(r#"ORDER BY t1."customer_id" DESC NULLS LAST, t0."order_id" ASC NULLS FIRST, t2."payment_id" ASC LIMIT 1001"#));
    let full = query(&sql.replace("RIGHT", "FULL OUTER")).unwrap();
    assert_eq!(nulls(&full), [true, true, true]);
    assert!(full.sql.contains("FULL JOIN ONLY"));
    assert!(
        query(
            &sql.replace("RIGHT", "FULL")
                .replace(" ORDER BY", " AND p.Id>5 ORDER BY")
        )
        .is_err()
    );
}

#[test]
fn on_and_where_are_distinct_and_bound_in_lexical_order() {
    let sql = "SELECT o.Id, COALESCE(p.Id,42) AS Paid FROM dbo.Orders o
               LEFT JOIN dbo.Payments p ON (p.OrderId=o.Id) AND (p.Id<=@n OR p.Amount IS NULL)
               WHERE o.Id>0 AND p.Id<@n ORDER BY Paid";
    let plan = bound(sql).unwrap();
    let spec = plan.catalog.as_ref().unwrap();
    assert_eq!(
        spec.params,
        [
            BindValue::Int(Some(42)),
            BindValue::Int(None),
            BindValue::Int(Some(0))
        ]
    );
    assert!(spec.dependencies.contains(&(1, 603)));
    assert!(plan.sql.contains(r#"ON (t1."order_id" = t0."order_id" AND (t1."payment_id" <= $2::integer OR t1."amount" IS NULL)) WHERE (t0."order_id" > $3::integer AND t1."payment_id" < $2::integer)"#));
    assert_eq!(nulls(&plan), [false, false]);
    let where_clause = query(
        "SELECT o.Id FROM dbo.Orders o LEFT JOIN dbo.Payments p ON p.OrderId=o.Id WHERE p.Id<=102",
    )
    .unwrap();
    assert!(where_clause.sql.contains(" WHERE "));
}

#[test]
fn every_edge_is_mandatory_local_and_authorized_even_when_the_join_is_reversed() {
    for on in [
        "o.Id=p.OrderId OR p.Id=0",
        "NOT (o.Id=p.OrderId)",
        "o.Id=p.Id",
        "o.Id=o.Id",
        "p.Id=p.OrderId",
        "o.Id=p.OrderId AND x.Id=1",
        "o.Id=p.OrderId AND p.Secret=1",
        "o.Id=p.OrderId AND Orders.Id=1",
        "o.Id=p.OrderId AND dbo.Payments.Id=1",
        "o.Id=p.OrderId AND Id=1",
        "o.Id=p.OrderId AND p.OrderId=o.Id",
    ] {
        let sql = format!("SELECT o.Id FROM dbo.Orders o LEFT JOIN dbo.Payments p ON {on}");
        assert!(query(&sql).is_err(), "{sql}");
    }
    for sql in [
        "SELECT o.Id FROM dbo.Orders o JOIN dbo.Payments p ON p.OrderId=o.Id AND l.LineNo=1 JOIN dbo.OrderLines l ON l.OrderId=o.Id",
        "SELECT o.Id FROM dbo.Orders o JOIN dbo.Payments p ON p.OrderId=o.Id JOIN dbo.OrderLines l ON o.Id=p.OrderId",
        "SELECT o.Id FROM dbo.Orders o JOIN dbo.Orders O ON o.Id=O.PreviousOrderId",
        "SELECT o.Id FROM dbo.Orders o JOIN dbo.Orders ON o.Id=Orders.PreviousOrderId",
        "SELECT o.Id FROM dbo.Orders o JOIN dbo.Products p ON o.Id=p.Id",
        "SELECT Id FROM dbo.Orders o JOIN dbo.Payments p ON o.Id=p.OrderId",
        "SELECT o.Id FROM dbo.Orders o CROSS JOIN dbo.Payments p",
        "SELECT TOP 2 o.Id FROM dbo.Orders o JOIN dbo.Payments p ON o.Id=p.OrderId ORDER BY o.Id",
        "SELECT o.Id FROM dbo.Orders o JOIN dbo.Payments p ON o.Id=p.OrderId ORDER BY o.Id OFFSET 1 ROWS FETCH NEXT 2 ROWS ONLY",
    ] {
        assert!(query(sql).is_err(), "{sql}");
    }
}
#[test]
fn six_sources_and_eight_order_keys_are_the_boundary() {
    let mut sql = "SELECT a.Id FROM dbo.Orders a".to_string();
    for (a, b) in [
        ('a', 'b'),
        ('b', 'c'),
        ('c', 'd'),
        ('d', 'e'),
        ('e', 'f'),
        ('f', 'g'),
    ] {
        write!(sql, " JOIN dbo.Orders {b} ON {a}.PreviousOrderId={b}.Id").unwrap();
        assert_eq!(query(&sql).is_ok(), b != 'g', "{sql}");
    }
    let eight="SELECT o.Id FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId
               JOIN dbo.Products p ON p.Id=l.ProductId ORDER BY o.Id,o.CustomerId,o.PreviousOrderId,l.OrderId,l.LineNo,l.ProductId,l.Quantity,l.LineTotal";
    assert!(query(eight).is_ok());
    assert!(query(&format!("{eight},p.Id")).is_err());
}
const R19:&str = "SELECT [o].[OrderId], COALESCE(SUM([o].[Quantity]), 0) AS [Units], COALESCE(SUM([o].[LineTotal]), 0.0) AS [Total], MIN([o].[Quantity]) AS [Low], MAX([o].[Quantity]) AS [High]
FROM [dbo].[OrderLines] AS [o]
WHERE [o].[OrderId] <= @n
GROUP BY [o].[OrderId]
ORDER BY [o].[OrderId]";
const R20: &str = "SELECT [o].[CustomerId], COUNT(*) AS [Orders]
FROM [dbo].[Orders] AS [o]
GROUP BY [o].[CustomerId]
HAVING COUNT(*) >= @n
ORDER BY [o].[CustomerId]";

#[test]
fn ef_sums_keep_decimal_zero_exact_and_having_counts_after_grouping() {
    use posql_core::{ComputeOp, Value};
    let p = bound(R19).unwrap();
    assert!(shape(&p).grouped);
    assert_eq!(nulls(&p), [false, false, false, true, true]);
    let money = Kind::Decimal {
        precision: 38,
        scale: 2,
    };
    let c = p.catalog.as_ref().unwrap();
    assert_eq!(
        c.params,
        [
            BindValue::Int(Some(0)),
            BindValue::new(money, Value::Decimal(0)).unwrap(),
            BindValue::Int(None)
        ]
    );
    assert_eq!(
        c.outputs[2],
        OutputOrigin::Computed {
            op: ComputeOp::SumOrZero,
            kind: money,
            nullable: false,
            columns: vec![(0, 505)],
            slots: vec![2]
        }
    );
    assert!(p.sql.contains(
        r#"COALESCE(sum(t0."line_total")::numeric(38,2), $2::numeric(38,2))::numeric(38,2)"#
    ));
    assert!(p.sql.ends_with(r#"WHERE t0."order_id" <= $3::integer GROUP BY t0."order_id" ORDER BY t0."order_id" ASC LIMIT 1001"#));
    let counted = bound(R20).unwrap();
    assert_eq!(nulls(&counted), [false, true]);
    assert_eq!(
        counted.catalog.as_ref().unwrap().outputs[1],
        OutputOrigin::CountStar
    );
    assert!(
        counted.sql.contains(
            r#"GROUP BY t0."customer_id" HAVING count(*)::integer >= $1::integer ORDER BY"#
        )
    );
    assert_eq!(counted.sql.matches("count(*)::integer").count(), 2);
    for sql in [R19, R20] {
        assert!(read(V3, sql, &[("@n".into(), BindValue::Int(None))]).is_err());
    }
}

#[test]
fn aggregate_lineage_includes_inputs_referenced_only_from_having_or_where() {
    let sql = "SELECT c.Id, COUNT(o.Id) AS K, SUM(l.Quantity) AS Q, COUNT(*) AS RowsInGroup
               FROM dbo.Customers c LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId
               LEFT JOIN dbo.OrderLines l ON o.Id=l.OrderId WHERE c.RegionId IS NOT NULL
               GROUP BY c.Id HAVING MAX(l.LineNo)>@n AND COUNT(l.ProductId)>0 ORDER BY Q DESC,c.Id";
    let p = bound(sql).unwrap();
    assert!(shape(&p).grouped);
    let cat = p.catalog.as_ref().unwrap();
    assert_eq!(cat.params, [BindValue::Int(None), BindValue::Int(Some(0))]);
    for key in [(0, 103), (2, 502), (2, 503)] {
        assert!(cat.dependencies.contains(&key));
    }
    assert!(p.sql.contains(r#"count(t1."order_id")::integer"#));
    assert!(
        p.sql
            .contains(r#"ORDER BY "v2" DESC NULLS LAST, t0."customer_id" ASC"#)
    );
    assert_eq!(p.sql.matches("LIMIT").count(), 1);
    let single=query("SELECT SUM(Stock) AS A, MIN(Published) AS B, MAX(Updated) AS C, COALESCE(SUM(Sku),0) AS D FROM dbo.Products").unwrap();
    assert!(!shape(&single).grouped);
    assert_eq!(nulls(&single), [true, true, true, false]);
    assert_eq!(single.columns[0].kind, Kind::Int);
    assert!(single.sql.contains(r#"max(t0."updated_at")::timestamp(3)"#));
    assert_eq!(single.catalog.unwrap().params[0].kind(), Kind::BigInt);
    let key = query(
        "SELECT COALESCE(RegionId,0) AS K, COUNT(*) AS C FROM dbo.Customers GROUP BY RegionId",
    )
    .unwrap();
    assert!(key.sql.contains(" GROUP BY "));
}

#[test]
fn grouping_scope_checks_columns_inside_scalars_and_rejects_all_unsafe_aggregates() {
    for sql in [
        "SELECT Id,CustomerId FROM dbo.Orders GROUP BY Id",
        "SELECT COUNT(*) AS C,CustomerId FROM dbo.Orders",
        "SELECT Id,COALESCE(CustomerId,1) AS Q FROM dbo.Orders GROUP BY Id",
        "SELECT Id,CASE WHEN PreviousOrderId IS NULL THEN 1 ELSE 2 END AS Q FROM dbo.Orders GROUP BY Id",
        "SELECT Id FROM dbo.Orders GROUP BY Id ORDER BY CustomerId",
        "SELECT Id FROM dbo.Orders GROUP BY Id HAVING CustomerId>0",
        "SELECT Id FROM dbo.Orders GROUP BY Id HAVING COUNT(Secret)>0",
        "SELECT Id FROM dbo.Orders GROUP BY Id HAVING 1=1",
        "SELECT Id FROM dbo.Orders GROUP BY Id HAVING COUNT(*)>Id",
        "SELECT Id FROM dbo.Orders GROUP BY Id, Id",
        "SELECT Label FROM dbo.Products GROUP BY Label",
        "SELECT SUM(Tier) OVER () AS X FROM dbo.Products",
        "SELECT SUM(Active) AS X FROM dbo.Products",
        "SELECT MAX(Label) AS X FROM dbo.Products",
        "SELECT MIN(Ratio) AS X FROM dbo.Products",
        "SELECT SUM(MIN(Id)) AS X FROM dbo.Products",
        "SELECT COUNT(DISTINCT Id) AS X FROM dbo.Products",
        "SELECT COUNT(*) AS X FROM dbo.Products GROUP BY ROLLUP(Id)",
        "SELECT COALESCE(SUM(Price),1) AS X FROM dbo.Products",
        "SELECT COALESCE(SUM(Price),0.00) AS X FROM dbo.Products",
        "SELECT COALESCE(SUM(Id),0.0) AS X FROM dbo.Products",
        "SELECT TOP 3 Id FROM dbo.Products GROUP BY Id ORDER BY Id",
        "SELECT TOP 2 COUNT(*) AS X FROM dbo.Products ORDER BY Id",
        "SELECT Id, COUNT(*) FROM dbo.Products GROUP BY Id",
    ] {
        assert!(query(sql).is_err(), "{sql}");
    }
    let eight = "SELECT p.Id FROM dbo.Products p JOIN dbo.OrderLines l ON l.ProductId=p.Id GROUP BY p.Id,Sku,Tier,Stock,Active,Price,Published,Updated";
    assert!(query(eight).is_ok());
    assert!(query(&format!("{eight},l.OrderId")).is_err());
}
const R21: &str = "SELECT [p].[OrderId], AVG([p].[Amount]) AS [Mean]
FROM [dbo].[Payments] AS [p]
WHERE [p].[Id] <= @n
GROUP BY [p].[OrderId]
ORDER BY [p].[OrderId]";
const R22: &str = "SELECT DISTINCT [c].[RegionId]
FROM [dbo].[Customers] AS [c]
WHERE [c].[Id] <= @n";

#[test]
fn r21_exact_average_checks_sum_and_rounds_once_at_destination_scale() {
    let p = bound(R21).unwrap();
    assert!(shape(&p).grouped);
    assert_eq!(
        p.columns[1].kind,
        Kind::Decimal {
            precision: 38,
            scale: 6
        }
    );
    assert_eq!(nulls(&p), [true, true]);
    let sum = r#"sum(t0."amount")::numeric(38,2)"#;
    let n = r#"count(t0."amount")::numeric"#;
    assert!(p.sql.contains(&format!("sign({sum}) * div(2 * abs({sum}) * 1000000 + {n}, NULLIF(2 * {n}, 0)) * 0.000001)::numeric(38,6)")));
    assert_eq!(p.catalog.unwrap().params.len(), 1);
    let v4 = V4.replace("(12,2)", "(20,8)");
    let scaled = read(&v4, "SELECT AVG(Price) AS Mean FROM dbo.Products", &[]).unwrap();
    assert!(scaled.sql.contains("* 0.00000001)::numeric(38,8)"));
    let q = query(
        "SELECT AVG(Stock) AS A, AVG(Id) AS B, AVG(Tier) AS C, AVG(Sku) AS D FROM dbo.Products",
    )
    .unwrap();
    assert_eq!(nulls(&q), [true; 4]);
    assert_eq!(
        q.columns.iter().map(|c| c.kind).collect::<Vec<_>>(),
        [Kind::Int, Kind::Int, Kind::Int, Kind::BigInt]
    );
    assert!(
        q.sql
            .contains(r#"sum(t0."stock")::integer / NULLIF(count(t0."stock"), 0))::integer"#)
    );
    assert!(
        q.sql
            .contains(r#"sum(t0."sku")::bigint / NULLIF(count(t0."sku"), 0))::bigint"#)
    );
    for x in ["Active", "Published", "Ratio", "*", "ExternalId", "Label"] {
        assert!(query(&format!("SELECT AVG({x}) AS A FROM dbo.Products")).is_err());
    }
    assert!(read(V3, R21, &[("@n".into(), BindValue::Int(None))]).is_err());
}

#[test]
fn r22_distinct_orders_only_by_projected_keys_and_preserves_nullable_shape() {
    let p = bound(R22).unwrap();
    assert!(shape(&p).distinct);
    assert_eq!(nulls(&p), [true]);
    assert!(p.sql.starts_with("SELECT DISTINCT "));
    assert!(!p.sql.contains("ORDER BY"));
    assert!(p.sql.ends_with(" LIMIT 1001"));
    let q = query("SELECT DISTINCT RegionId AS R FROM dbo.Customers ORDER BY R").unwrap();
    assert!(
        q.sql
            .ends_with(r#"ORDER BY t0."region_id" ASC NULLS FIRST LIMIT 1001"#)
    );
    for sql in [
        "SELECT DISTINCT Name FROM dbo.Customers",
        "SELECT DISTINCT Id FROM dbo.Customers ORDER BY RegionId",
        "SELECT DISTINCT RegionId FROM dbo.Customers GROUP BY RegionId",
        "SELECT DISTINCT SUM(Id) AS C FROM dbo.Customers",
        "SELECT DISTINCT COALESCE(RegionId, 0) AS R FROM dbo.Customers",
        "SELECT DISTINCT TOP 1 Id FROM dbo.Customers ORDER BY Id",
        "SELECT DISTINCT Id FROM dbo.Customers ORDER BY Id OFFSET 1 ROWS",
        "SELECT DISTINCT Id FROM dbo.Customers ORDER BY Id DESC, Id",
    ] {
        assert!(query(sql).is_err(), "{sql}");
    }
    assert!(read(V3, R22, &[("@n".into(), BindValue::Int(None))]).is_err());
}
const R23: &str = "SELECT [o].[PreviousOrderId]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n
UNION
SELECT [p].[OrderId] AS [PreviousOrderId]
FROM [dbo].[Payments] AS [p]
WHERE [p].[Id] <= @n";
const R24: &str = "SELECT [o].[PreviousOrderId]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n
UNION ALL
SELECT [p].[OrderId] AS [PreviousOrderId]
FROM [dbo].[Payments] AS [p]
WHERE [p].[Id] <= @n";
const R25: &str = "SELECT [o].[PreviousOrderId]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n
EXCEPT
SELECT [p].[OrderId] AS [PreviousOrderId]
FROM [dbo].[Payments] AS [p]
WHERE [p].[Id] <= @n";
const R26: &str = "SELECT [o].[PreviousOrderId]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n
INTERSECT
SELECT [p].[OrderId] AS [PreviousOrderId]
FROM [dbo].[Payments] AS [p]
WHERE [p].[Id] <= @n";

#[test]
fn r23_r26_bind_one_shared_parameter_and_limit_only_the_combined_output() {
    use posql_core::{ComputeOp, SetOp};
    for (sql, expected, op) in [
        (R23, " UNION ", SetOp::Union),
        (R24, " UNION ALL ", SetOp::UnionAll),
        (R25, " EXCEPT ", SetOp::Except),
        (R26, " INTERSECT ", SetOp::Intersect),
    ] {
        let p = bound(sql).unwrap();
        assert_eq!(shape(&p).tables, [40, 60]);
        assert_eq!(shape(&p).set, Some(op));
        assert_eq!(p.columns[0].name, "PreviousOrderId");
        assert_eq!(p.columns[0].kind, Kind::Int);
        assert_eq!(nulls(&p), [true]);
        assert!(p.sql.contains(expected));
        assert!(p.sql.ends_with(" LIMIT 1001"));
        assert_eq!(p.sql.matches("LIMIT").count(), 1);
        assert!(!p.sql.contains("ORDER BY"));
        assert_eq!(p.sql.matches("FROM ONLY").count(), 2);
        assert_eq!(p.sql.matches("$1").count(), 2);
        let spec = p.catalog.unwrap();
        assert_eq!(spec.params, [BindValue::Int(None)]);
        assert_eq!(
            spec.outputs,
            [OutputOrigin::Computed {
                op: ComputeOp::Set,
                kind: Kind::Int,
                nullable: true,
                columns: vec![(0, 403), (1, 602)],
                slots: vec![],
            }]
        );
        for key in [(0, 401), (0, 403), (1, 601), (1, 602)] {
            assert!(spec.dependencies.contains(&key));
        }
        assert!(read(V3, sql, &[("@n".into(), BindValue::Int(None))]).is_err());
    }
}

#[test]
fn sets_have_local_scopes_and_widen_before_combining_with_left_labels() {
    for (op, nullable) in [
        ("UNION", true),
        ("UNION ALL", true),
        ("EXCEPT", false),
        ("INTERSECT", false),
    ] {
        let p = bound(&format!("SELECT v.Tier AS K, v.Sku FROM dbo.Products v WHERE v.Id>11 AND v.Id <= @n
                          {op} SELECT v.Stock AS Other, v.Id FROM dbo.Products v WHERE v.Id> @n AND v.Id<>22 ORDER BY K DESC, Sku")).unwrap();
        assert_eq!(shape(&p).tables, [30, 30]);
        assert_eq!(nulls(&p), [nullable, false]);
        assert_eq!(p.columns[0].name, "K");
        assert_eq!(p.columns[0].kind, Kind::SmallInt);
        assert_eq!(p.columns[1].kind, Kind::BigInt);
        assert!(p.sql.contains(r#"t0."tier"::smallint"#));
        assert!(p.sql.contains(r#"t1."product_id"::bigint"#));
        let suffix = if nullable { " NULLS LAST" } else { "" };
        assert!(p.sql.ends_with(&format!(
            r#"ORDER BY "v0" DESC{suffix}, "v1" ASC LIMIT 1001"#
        )));
        assert_eq!(
            p.catalog.unwrap().params,
            [
                BindValue::Int(Some(11)),
                BindValue::Int(None),
                BindValue::Int(Some(22))
            ]
        );
    }
    let p=query("SELECT Price, Updated, Published, Active FROM dbo.Products UNION ALL SELECT Price, Updated, Published, Active FROM dbo.Products").unwrap();
    assert_eq!(
        p.columns[0].kind,
        Kind::Decimal {
            precision: 12,
            scale: 2
        }
    );
    assert_eq!(p.columns[1].kind, Kind::DateTime2(3));
    assert_eq!(nulls(&p), [false, false, true, true]);
}

#[test]
fn sets_reject_nested_or_incompatible_shapes_and_cross_scope_references() {
    for sql in [
        "SELECT Id FROM dbo.Orders UNION SELECT OrderId FROM dbo.Payments INTERSECT SELECT Id FROM dbo.Orders",
        "SELECT Id FROM dbo.Orders EXCEPT ALL SELECT OrderId FROM dbo.Payments",
        "SELECT Id FROM dbo.Orders INTERSECT ALL SELECT OrderId FROM dbo.Payments",
        "SELECT Id FROM dbo.Orders UNION SELECT OrderId, Id FROM dbo.Payments",
        "SELECT Id FROM dbo.Orders UNION SELECT Amount FROM dbo.Payments",
        "SELECT Active FROM dbo.Products UNION SELECT Id FROM dbo.Orders",
        "SELECT Label FROM dbo.Products UNION ALL SELECT Label FROM dbo.Products",
        "SELECT ExternalId FROM dbo.Products INTERSECT SELECT ExternalId FROM dbo.Products",
        "SELECT TOP 1 Id FROM dbo.Orders UNION SELECT OrderId FROM dbo.Payments",
        "SELECT Id FROM dbo.Orders UNION SELECT DISTINCT OrderId FROM dbo.Payments",
        "SELECT Id FROM dbo.Orders UNION SELECT COUNT(*) AS C FROM dbo.Payments",
        "SELECT Id FROM dbo.Orders EXCEPT SELECT OrderId FROM dbo.Payments GROUP BY OrderId",
        "SELECT Id FROM dbo.Orders UNION SELECT p.OrderId FROM dbo.Payments p JOIN dbo.Orders o ON p.OrderId=o.Id",
        "SELECT Id FROM dbo.Orders o UNION SELECT o.OrderId FROM dbo.Payments p",
        "SELECT Id FROM dbo.Orders o UNION SELECT OrderId FROM dbo.Payments p WHERE o.Id=0",
        "SELECT Id FROM dbo.Orders o UNION SELECT OrderId FROM dbo.Payments p ORDER BY o.Id",
        "SELECT Id FROM dbo.Orders UNION SELECT OrderId FROM dbo.Payments ORDER BY OrderId",
        "SELECT Id FROM dbo.Orders UNION SELECT OrderId FROM dbo.Payments ORDER BY Id, Id",
        "SELECT Id FROM dbo.Orders UNION SELECT OrderId FROM dbo.Payments ORDER BY Id OFFSET 1 ROWS",
        "SELECT Id, Id FROM dbo.Orders UNION SELECT Id, OrderId FROM dbo.Payments",
        "SELECT Id FROM dbo.Orders UNION (SELECT OrderId FROM dbo.Payments ORDER BY OrderId)",
    ] {
        assert!(query(sql).is_err(), "{sql}");
    }
    let v4 = V4.replace(
        "numeric(12,2)\", tds = \"decimal(12,2)\", nullable = true",
        "numeric(12,3)\", tds = \"decimal(12,3)\", nullable = true",
    );
    assert!(CatalogSnapshot::parse(&v4).is_ok());
    assert!(
        read(
            &v4,
            "SELECT Price FROM dbo.Products UNION SELECT Amount FROM dbo.Payments",
            &[]
        )
        .is_err()
    );
}

#[test]
fn sets_share_literal_budget_across_branches() {
    let ids = (1..=16)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let branch = format!("SELECT Id FROM dbo.Orders WHERE Id IN ({ids})");
    let sql = format!("{branch} UNION ALL {branch}");
    assert_eq!(query(&sql).unwrap().catalog.unwrap().params.len(), 32);
    assert!(query(&format!("{sql} AND Id>0")).is_err());
}

#[test]
fn limit94_set_nodes_share_both_budgets_before_and_after_normalization() {
    // AND binds more tightly than OR. Keep the depth below 16 without
    // parentheses. Each side contributes 1 field + 16 * 3 + 15 = 64 nodes.
    let predicate = ["Id=@n AND Id=@n"; 8].join(" OR ");
    let branch = format!("SELECT Id FROM dbo.Products WHERE {predicate}");
    let sql = format!("{branch} UNION ALL {branch}");
    assert!(bound(&sql).is_ok());
    assert!(bound(&format!("{sql} ORDER BY Id")).is_err());
    // Widening just one tinyint to int creates the 129th node in emission.
    assert!(bound(&sql.replacen("Id=@n", "Tier=@n", 1)).is_err());
    // The same check for an implicit cast on a set projection.
    assert!(bound(&sql.replacen("SELECT Id", "SELECT Tier", 1)).is_err());
}

#[test]
fn limit94_distinct_and_set_width_tokens_and_request_bytes() {
    let list = |n| {
        (0..n)
            .map(|i| format!("Id A{i}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    for n in [32, 33] {
        let branch = format!("SELECT {} FROM dbo.Orders", list(n));
        assert_eq!(query(&format!("{branch} UNION {branch}")).is_ok(), n == 32);
    }
    let projection = (0..32)
        .map(|i| format!("o.Id AS X{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let filter = ["o.Id=1"; 9].join(" OR ");
    let sql =
        format!("SELECT DISTINCT {projection} FROM dbo.Orders o WHERE {filter} ORDER BY X0 DESC");
    let count = crate::tokenize(&sql)
        .unwrap()
        .into_iter()
        .filter(|t| !matches!(t.token, Token::Whitespace(_)))
        .count();
    assert_eq!(count, 256);
    assert!(query(&sql).is_ok());
    assert!(query(&sql.replace("Orders o", "Orders AS o")).is_err());
    let padded = format!("{sql:8192}");
    assert!(query(&padded).is_ok());
    assert!(query(&format!("{padded} ")).is_err());
}

#[test]
fn limit94_grouped_depth_signed_literal_and_outer_case_nullability() {
    let grouped = |field, n| {
        format!(
            "SELECT {} AS N FROM dbo.Products GROUP BY {field}",
            vec![field; n].join("+")
        )
    };
    assert!(query(&grouped("Id", 16)).is_ok());
    assert!(query(&grouped("Id", 17)).is_err());
    assert!(query(&grouped("Tier", 15)).is_ok());
    assert!(query(&grouped("Tier", 16)).is_err());
    let q = "SELECT COUNT(*) AS C FROM dbo.Products HAVING SUM(Id) >= -2147483648";
    assert_eq!(
        query(q).unwrap().catalog.unwrap().params,
        [BindValue::Int(Some(i32::MIN))]
    );
    assert!(query(&q.replace("3648", "3649")).is_err());
    let p = query(
        "SELECT CASE WHEN p.OrderId IS NULL THEN p.Id ELSE o.Id END AS X
                 FROM dbo.Orders o LEFT JOIN dbo.Payments p ON o.Id=p.OrderId",
    )
    .unwrap();
    assert_eq!(nulls(&p), [true]);
}

#[test]
fn joined_filters_allow_adjacent_named_parameters_with_the_same_slot_and_sql() {
    for op in ["<", "<=", ">", ">=", "<>", "=", "!="] {
        let sql = format!(
            "SELECT p.Id FROM dbo.Orders o INNER JOIN dbo.Payments p ON p.OrderId=o.Id WHERE p.Id{op}@n ORDER BY p.Id"
        );
        let a = bound(&sql).unwrap();
        let b = bound(&sql.replace("@n", " @n")).unwrap();
        assert_eq!(a.sql, b.sql);
        assert_eq!(a.catalog.unwrap().params, b.catalog.unwrap().params);
    }
}

#[test]
fn set_bind_must_be_compatible_at_every_use_and_in_lists_of_at_most_sixteen() {
    let branch = "SELECT Id FROM dbo.Orders WHERE Id<=@n";
    let sql = format!("{branch} UNION SELECT Id FROM dbo.Payments WHERE Amount<=@n");
    assert!(bound(&sql).is_err());
    let sql = format!("{branch} UNION SELECT Id FROM dbo.Payments WHERE Id<=@N");
    assert_eq!(bound(&sql).unwrap().catalog.unwrap().params.len(), 1);
    assert!(query(&sql).is_err());
    assert!(
        read(
            V4,
            &sql,
            &[
                ("@n".into(), BindValue::Int(None)),
                ("@N".into(), BindValue::Int(None))
            ]
        )
        .is_err()
    );
    for n in [16, 17] {
        let sql = format!(
            "{branch} INTERSECT SELECT Id FROM dbo.Payments WHERE Id IN ({})",
            vec!["@n"; n].join(",")
        );
        assert_eq!(bound(&sql).is_ok(), n == 16);
    }
}

#[test]
fn v4_aggregate_set_and_join_follow_physical_mapping_without_changing_logical_schema() {
    let moved = V4
        .replace("\"orders\"", "\"Order.Header\"")
        .replace("\"order_lines\"", "\"Line Items\"")
        .replace("\"payments\"", "\"Pay.ments\"");
    for sql in [R17, R19, R21, R23] {
        let original = bound(sql).unwrap();
        let remapped = read(&moved, sql, &[("@n".into(), BindValue::Int(None))]).unwrap();
        assert_ne!(original.sql, remapped.sql);
        assert_eq!(original.columns, remapped.columns);
        assert_eq!(shape(&original), shape(&remapped));
        assert_eq!(
            original.catalog.unwrap().dependencies,
            remapped.catalog.unwrap().dependencies
        );
    }
}

#[test]
fn format_five_preserves_the_flat_plans_with_a_new_digest() {
    let v5 = include_str!("../../../posql-catalog/src/lab-v5.toml");
    for sql in [
        R15,
        R16,
        R17,
        R18,
        "SELECT TOP (@n) Name FROM dbo.Customers ORDER BY Id",
        "SELECT OrderId, SUM(LineTotal) AS amount FROM dbo.OrderLines WHERE OrderId <= @n GROUP BY OrderId",
        "SELECT Id FROM dbo.Orders WHERE Id > @n UNION ALL SELECT Id FROM dbo.Payments WHERE Id <= @n",
    ] {
        let args = [("@n".into(), BindValue::Int(Some(1)))];
        let legacy = read(V4, sql, &args).unwrap();
        let current = read(v5, sql, &args).unwrap();
        assert_ne!(legacy.source, current.source);
        assert_eq!(legacy.sql, current.sql);
        assert_eq!(legacy.columns, current.columns);
        assert_eq!(legacy.catalog, current.catalog);
    }
}
