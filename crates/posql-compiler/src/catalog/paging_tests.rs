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
