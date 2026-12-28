//! Frozen SQL Server provider commands and independent negative cases.
use super::*;
use posql_core::{PageBounds, PageDomain, PageOrder, PageSpec};
use std::sync::LazyLock;

const V6: &str = include_str!("../../../posql-catalog/src/lab-v6.toml");
static LAB: LazyLock<CatalogSnapshot> = LazyLock::new(|| CatalogSnapshot::parse(V6).unwrap());
static OLD: LazyLock<CatalogSnapshot> = LazyLock::new(|| {
    CatalogSnapshot::parse(include_str!("../../../posql-catalog/src/lab-v5.toml")).unwrap()
});

fn page(plan: &QueryPlan) -> &PageSpec {
    plan.catalog.as_ref().unwrap().page.as_ref().unwrap()
}

fn check(sql: &str, args: &[(&str, i32)], slots: &[i32], tail: &str) -> QueryPlan {
    let inputs: Vec<_> = args
        .iter()
        .map(|&(k, v)| (k.to_string(), Some(v)))
        .collect();
    assert!(compile_catalog(&OLD, sql, &inputs).is_err());
    let result = compile_catalog(&LAB, sql, &inputs).unwrap();
    assert!(result.params.is_empty());
    let cat = result.catalog.as_ref().unwrap();
    assert_eq!(
        cat.params,
        slots
            .iter()
            .map(|&n| BindValue::Int(Some(n)))
            .collect::<Vec<_>>()
    );
    assert!(page(&result).valid_shape(&cat.params));
    assert_eq!(result.sql.matches(" LIMIT ").count(), 1);
    assert!(result.sql.ends_with(tail), "{}", result.sql);
    assert!(!result.sql.contains('@'));
    result
}

fn reject(sql: &str) {
    assert!(compile_catalog(&LAB, sql, &[]).is_err(), "{sql}");
}

const R35: &str = "SELECT TOP(@p) [o].[Id] AS [OrderId], [o0].[LineNo], [o0].[Quantity]
FROM [dbo].[Orders] AS [o]
INNER JOIN [dbo].[OrderLines] AS [o0] ON [o].[Id] = [o0].[OrderId]
WHERE [o].[Id] <= @n
ORDER BY [o0].[Quantity] DESC, [o].[Id], [o0].[LineNo]";

const R42: &str = "SELECT TOP(@p) [o].[Id] AS [OrderId], [o0].[LineNo], [o0].[Quantity]
FROM [dbo].[Orders] AS [o]
INNER JOIN [dbo].[OrderLines] AS [o0] ON [o].[Id] = [o0].[OrderId]
WHERE [o].[Id] > @afterId OR ([o].[Id] = @afterId AND [o0].[LineNo] > @afterLine)
ORDER BY [o].[Id], [o0].[LineNo]";

const INNER: &str =
    "o.Id AS OrderKey FROM dbo.Orders AS o INNER JOIN dbo.OrderLines AS l ON l.OrderId=o.Id";

#[test]
fn top_and_seek_preserve_the_anchor_predicate_and_first_use_order() {
    let plan = check(
        R35,
        &[("@n", 105), ("@p", 3)],
        &[3, 105],
        r#" ORDER BY t1."quantity" DESC, t0."order_id" ASC, t1."line_no" ASC LIMIT $1"#,
    );
    assert_eq!(
        page(&plan),
        &PageSpec {
            bounds: PageBounds::Top { take: 1 },
            domain: PageDomain::Join,
            order: vec![
                PageOrder {
                    field: (1, 504),
                    descending: true
                },
                PageOrder {
                    field: (0, 401),
                    descending: false
                },
                PageOrder {
                    field: (1, 502),
                    descending: false
                },
            ],
        }
    );
    let seek = check(
        R42,
        &[("@afterLine", 1), ("@p", 2), ("@afterId", 101)],
        &[2, 101, 1],
        r#" WHERE (t0."order_id" > $2::integer OR (t0."order_id" = $2::integer AND t1."line_no" > $3::integer)) ORDER BY t0."order_id" ASC, t1."line_no" ASC LIMIT $1"#,
    );
    assert_eq!(seek.columns, plan.columns);
    let offset = check(
        &format!(
            "SELECT {INNER} ORDER BY OrderKey,l.LineNo OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY"
        ),
        &[("@take", 2), ("@skip", 2)],
        &[2, 2],
        " LIMIT $2 OFFSET $1",
    );
    assert_eq!(page(&offset).order, page(&seek).order);
    assert!(!offset.sql.contains(" WHERE "));
    assert!(offset.catalog.unwrap().dependencies.contains(&(1, 502)));
}

#[test]
fn only_mandatory_inner_equalities_can_cover_a_missing_key_component() {
    for order in [
        "o.Id, l.LineNo",
        "l.OrderId, l.LineNo",
        "l.LineNo, OrderKey",
    ] {
        check(
            &format!("SELECT TOP 1 {INNER} ORDER BY {order}"),
            &[],
            &[1],
            " LIMIT $1",
        );
    }
    for order in [
        "o.Id",
        "l.LineNo",
        "l.OrderId,o.Id",
        "l.LineNo,l.Quantity",
        "o.Id,OrderKey,l.LineNo",
        "o.Id,l.LineNo NULLS FIRST",
        "o.Id,l.LineNo+0",
        "o.Id,1",
        "o.Id,(SELECT 1)",
        "o.Id,l.LineNo COLLATE xyz",
    ] {
        reject(&format!("SELECT TOP 1 {INNER} ORDER BY {order}"));
    }
    for on in [
        "o.Id=l.OrderId OR o.Id=l.LineNo",
        "NOT (o.Id=l.OrderId)",
        "o.Id=l.LineNo WHERE o.Id=l.OrderId",
        "o.Id=l.LineNo AND (o.Id=l.OrderId OR o.Id>0)",
        "o.Id=l.OrderId AND l.LineTotal IS NOT NULL",
    ] {
        let source = INNER.replace("l.OrderId=o.Id", on);
        reject(&format!("SELECT TOP 1 {source} ORDER BY o.Id,l.LineNo"));
    }
    for projection in ["l.LineTotal", "o.Id+1 AS plus", "COUNT(*)"] {
        let source = INNER.replace("o.Id AS OrderKey", projection);
        reject(&format!("SELECT TOP 1 {source} ORDER BY o.Id,l.LineNo"));
    }
    reject(&format!("SELECT TOP 1 {INNER}"));
}

const R36: &str = "SELECT [c].[Id] AS [CustomerId], [o].[Id] AS [OrderId]
FROM [dbo].[Customers] AS [c]
LEFT JOIN [dbo].[Orders] AS [o] ON [c].[Id] = [o].[CustomerId]
WHERE [c].[Id] <= @n
ORDER BY [o].[Id], [c].[Id]
OFFSET @p ROWS FETCH NEXT @p2 ROWS ONLY";

const R37: &str = "SELECT [o].[Id] AS [OrderId], [o0].[Id] AS [PriorId]
FROM [dbo].[Orders] AS [o]
LEFT JOIN [dbo].[Orders] AS [o0] ON [o].[PreviousOrderId] = [o0].[Id]
ORDER BY [o0].[Id] DESC, [o].[Id]
OFFSET @p ROWS FETCH NEXT @p1 ROWS ONLY";

const R38: &str = "SELECT [o].[Id] AS [OrderId], [o0].[LineNo], [p].[Id] AS [PaymentId]
FROM [dbo].[Orders] AS [o]
INNER JOIN [dbo].[OrderLines] AS [o0] ON [o].[Id] = [o0].[OrderId]
LEFT JOIN [dbo].[Payments] AS [p] ON [o].[Id] = [p].[OrderId]
ORDER BY [o].[Id], [o0].[LineNo], [p].[Id]
OFFSET @p ROWS FETCH NEXT @p1 ROWS ONLY";

#[test]
fn left_and_self_joins_keep_null_extension_and_occurrence_in_the_order() {
    let customers = check(
        R36,
        &[("@p2", 2), ("@n", 9), ("@p", 9)],
        &[9, 9, 2],
        r#" ORDER BY t1."order_id" ASC NULLS FIRST, t0."customer_id" ASC LIMIT $3 OFFSET $2"#,
    );
    let prior = check(
        R37,
        &[("@p", 0), ("@p1", 2)],
        &[0, 2],
        r#" ORDER BY t1."order_id" DESC NULLS LAST, t0."order_id" ASC LIMIT $2 OFFSET $1"#,
    );
    let payments = check(
        R38,
        &[("@p1", 2), ("@p", 2)],
        &[2, 2],
        r#" ORDER BY t0."order_id" ASC, t1."line_no" ASC, t2."payment_id" ASC NULLS FIRST LIMIT $2 OFFSET $1"#,
    );
    for plan in [&customers, &prior, &payments] {
        let (last, left) = plan.columns.split_last().unwrap();
        assert!(last.nullable);
        assert!(left.iter().all(|c| !c.nullable));
        assert_eq!(page(plan).domain, PageDomain::Join);
    }
    assert_eq!(page(&prior).order[0].field, (1, 401));
    assert_eq!(page(&prior).order[1].field, (0, 401));
    assert_eq!(prior.catalog.unwrap().relation.unwrap().tables, [40, 40]);
    check(
        &R36.replace("@p2", "@p"),
        &[("@n", 5), ("@p", 3)],
        &[5, 3],
        " LIMIT $2 OFFSET $2",
    );
    for sql in [R37, R38] {
        check(
            &sql.replace("@p1", "@p"),
            &[("@p", 2)],
            &[2],
            " LIMIT $1 OFFSET $1",
        );
    }
}

#[test]
fn left_keys_are_required_even_when_their_foreign_keys_are_sorted() {
    let sources = [
        (
            "dbo.Customers c LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId",
            "c.Id,o.Id",
            ["o.Id", "o.Id,o.CustomerId", "c.Id"],
        ),
        (
            "dbo.Orders o LEFT JOIN dbo.Orders prior ON prior.Id=o.PreviousOrderId",
            "o.Id,prior.Id",
            ["prior.Id", "o.Id,o.PreviousOrderId", "o.Id"],
        ),
        (
            "dbo.Orders o JOIN dbo.OrderLines l ON l.OrderId=o.Id LEFT JOIN dbo.Payments p ON p.OrderId=o.Id",
            "o.Id,l.LineNo,p.Id",
            ["o.Id,l.LineNo", "p.OrderId,l.LineNo,p.Id", "o.Id,p.Id"],
        ),
    ];
    for (from, good, failed) in sources {
        let sql = format!("SELECT TOP 0 o.Id FROM {from} ORDER BY ");
        let result = check(&format!("{sql}{good}"), &[], &[0], " LIMIT $1");
        assert_eq!(result.columns.len(), 1);
        assert_eq!(page(&result).order.len(), good.split(',').count());
        for bad in failed {
            reject(&format!("{sql}{bad}"));
        }
    }
    for unsupported in ["RIGHT", "FULL OUTER", "CROSS"] {
        let from = sources[0].0.replace("LEFT", unsupported);
        reject(&format!("SELECT TOP 1 o.Id FROM {from} ORDER BY o.Id,c.Id"));
    }
    reject(
        "SELECT TOP 1 o.Id FROM dbo.Orders o, dbo.Payments p WHERE p.OrderId=o.Id ORDER BY o.Id,p.Id",
    );
}
