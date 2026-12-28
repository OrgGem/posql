//! Frozen SQL Server provider commands and independent negative cases.
mod dispatch;
mod limits;
mod mapping;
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

const R39: &str = "SELECT [o].[CustomerId], COUNT(*) AS [Orders]
FROM [dbo].[Orders] AS [o]
GROUP BY [o].[CustomerId]
HAVING COUNT(*) >= @n
ORDER BY [o].[CustomerId]
OFFSET @p ROWS FETCH NEXT @p2 ROWS ONLY";

const R40: &str = "SELECT [o0].[PreviousOrderId]
FROM (
    SELECT DISTINCT [o].[PreviousOrderId]
    FROM [dbo].[Orders] AS [o]
) AS [o0]
ORDER BY [o0].[PreviousOrderId]
OFFSET @p ROWS FETCH NEXT @p1 ROWS ONLY";

#[test]
fn page_follows_having_and_covers_every_group_key_including_hidden_columns() {
    let plan = check(
        R39,
        &[("@p2", 2), ("@p", 1), ("@n", 3)],
        &[3, 1, 2],
        r#" GROUP BY t0."customer_id" HAVING count(*)::integer >= $1::integer ORDER BY t0."customer_id" ASC LIMIT $3 OFFSET $2"#,
    );
    assert!(plan.columns[1].nullable);
    assert_eq!(plan.catalog.unwrap().outputs[1], OutputOrigin::CountStar);
    check(
        &R39.replace("@p2", "@p"),
        &[("@p", 2), ("@n", 1)],
        &[1, 2],
        " LIMIT $2 OFFSET $2",
    );

    let multi = "SELECT TOP (3) CustomerId AS customer,COUNT(*) AS n FROM dbo.Orders GROUP BY CustomerId,PreviousOrderId";
    let good = format!("{multi} HAVING 1 <= COUNT(*) ORDER BY PreviousOrderId DESC, customer");
    let plan = check(
        &good,
        &[],
        &[3, 1],
        r#" ORDER BY t0."previous_order_id" DESC NULLS LAST, t0."customer_id" ASC LIMIT $1"#,
    );
    assert_eq!(
        page(&plan).domain,
        PageDomain::Group {
            keys: vec![(0, 402), (0, 403)]
        }
    );
    assert!(plan.catalog.unwrap().dependencies.contains(&(0, 403)));
    for bad in [
        format!("{multi} ORDER BY customer"),
        format!("{multi} ORDER BY PreviousOrderId"),
        format!("{multi} ORDER BY PreviousOrderId,customer,COUNT(*)"),
        format!("{multi} ORDER BY n,PreviousOrderId,customer"),
        format!("{multi} ORDER BY PreviousOrderId,customer,Id"),
        good.replace("<= COUNT(*)","<= CustomerId"),
        good.replace("<= COUNT(*)","<= SUM(CustomerId)"),
        good.replace("1 <= COUNT(*)","COUNT(*)=1 AND COUNT(*)=2"),
        good.replace("COUNT(*) AS n","COUNT(CustomerId) AS n"),
        good.replace("COUNT(*) AS n","MAX(Id) AS n"),
        good.replace("COUNT(*) AS n","CustomerId+1 AS n"),
        "SELECT TOP 2 COUNT(*) AS n FROM dbo.Orders ORDER BY n".into(),
        "SELECT TOP 2 o.Id FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId GROUP BY o.Id ORDER BY o.Id".into(),
    ] {
        reject(&bad);
    }
}

#[test]
fn distinct_wrapper_lowers_to_the_direct_statement_and_only_exports_identity_columns() {
    let direct = "SELECT DISTINCT PreviousOrderId FROM dbo.Orders ORDER BY PreviousOrderId OFFSET @p ROWS FETCH FIRST @p1 ROW ONLY";
    let args = [("@p1", 1), ("@p", 0)];
    let tail = r#" ORDER BY t0."previous_order_id" ASC NULLS FIRST LIMIT $2 OFFSET $1"#;
    let flat = check(direct, &args, &[0, 1], tail);
    let wrapper = check(R40, &args, &[0, 1], tail);
    assert_eq!(flat.sql, wrapper.sql);
    assert_eq!(flat.columns, wrapper.columns);
    assert!(wrapper.columns[0].nullable);
    assert_eq!(page(&flat).domain, PageDomain::Distinct { wrapper: false });
    assert_eq!(
        page(&wrapper).domain,
        PageDomain::Distinct { wrapper: true }
    );
    let cat = wrapper.catalog.unwrap();
    assert!(cat.scoped.is_none());
    assert_eq!(cat.relation.unwrap().tables, [40]);
    assert_eq!(
        cat.outputs,
        [OutputOrigin::Mapped {
            occurrence: 0,
            column_id: 403
        }]
    );

    let two = "SELECT TOP 2 z.CustomerId,z.PreviousOrderId FROM (SELECT DISTINCT q.CustomerId,q.PreviousOrderId FROM dbo.Orders q) z ORDER BY z.PreviousOrderId,z.CustomerId";
    let result = check(two, &[], &[2], " LIMIT $1");
    assert_eq!(result.columns.len(), 2);
    let direct = "SELECT DISTINCT TOP (2) CustomerId,PreviousOrderId FROM dbo.Orders ORDER BY PreviousOrderId,CustomerId";
    assert_eq!(check(direct, &[], &[2], " LIMIT $1").sql, result.sql);
    for bad in [
        direct.replace("DISTINCT TOP (2)", "TOP (2) DISTINCT"),
        direct.replace("PreviousOrderId,CustomerId", "PreviousOrderId"),
        direct.replace("PreviousOrderId,CustomerId", "PreviousOrderId,Id"),
        direct.replace(
            "CustomerId,PreviousOrderId",
            "CustomerId,CustomerId AS dup,PreviousOrderId",
        ),
        two.replace("TOP 2 ", ""),
        two.replace("z.CustomerId,z.PreviousOrderId", "z.PreviousOrderId"),
        two.replace(
            "z.CustomerId,z.PreviousOrderId",
            "z.PreviousOrderId,z.CustomerId",
        ),
        two.replace(
            "z.CustomerId,z.PreviousOrderId",
            "z.CustomerId,z.CustomerId",
        ),
        two.replace("z.CustomerId,z.PreviousOrderId", "z.Id,z.PreviousOrderId"),
        two.replace(
            "z.CustomerId,z.PreviousOrderId",
            "q.CustomerId,z.PreviousOrderId",
        ),
        two.replace(
            "z.CustomerId,z.PreviousOrderId",
            "z.CustomerId AS changed,z.PreviousOrderId",
        ),
        two.replace(
            "z.CustomerId,z.PreviousOrderId",
            "ABS(z.CustomerId),z.PreviousOrderId",
        ),
        two.replace(
            "z.PreviousOrderId,z.CustomerId",
            "z.PreviousOrderId,z.PreviousOrderId",
        ),
        two.replace("z.PreviousOrderId,z.CustomerId", "z.PreviousOrderId"),
        two.replace("z.PreviousOrderId,z.CustomerId", "z.PreviousOrderId,z.Id"),
        two.replace(") z", ") z(x,y)"),
        two.replace(") z", ") z WHERE z.CustomerId=1"),
        two.replace("q) z", "q WHERE q.Id=1) z"),
        two.replace("q) z", "q WITH (NOLOCK)) z"),
        two.replace("q) z", "q ORDER BY q.Id) z"),
        two.replace("DISTINCT", "DISTINCT TOP 3"),
        two.replace("DISTINCT", ""),
        two.replace("q.CustomerId", "q.Id AS CustomerId"),
        two.replace("q.CustomerId", "z.CustomerId"),
        two.replace("FROM (", "FROM LATERAL ("),
        two.replace(
            "dbo.Orders q",
            "(SELECT DISTINCT CustomerId,PreviousOrderId FROM dbo.Orders) q",
        ),
    ] {
        reject(&bad);
    }
}

const R41: &str = "SELECT [o].[Id] AS [OrderId]
FROM [dbo].[Orders] AS [o]
WHERE EXISTS (
    SELECT 1
    FROM [dbo].[Shipments] AS [s]
    WHERE [s].[OrderId] = [o].[Id] AND [s].[DeliveredDay] <= @n)
ORDER BY [o].[Id]
OFFSET @p ROWS FETCH NEXT @p2 ROWS ONLY";

const EXISTS: &str = "o.CustomerId FROM dbo.Orders o WHERE EXISTS (SELECT 1 FROM dbo.Shipments s WHERE o.Id=s.OrderId) ORDER BY o.Id";

#[test]
fn exists_bounds_belong_only_to_the_outer_scope_and_share_parameters_by_name() {
    use posql_core::{ScopeUse, ScopeValue, SubqueryOp};
    let result = check(
        R41,
        &[("@p2", 2), ("@n", 5), ("@p", 3)],
        &[1, 5, 3, 2],
        r#"t1."delivered_day" <= $2::int4) ORDER BY t0."order_id" ASC LIMIT $4 OFFSET $3"#,
    );
    assert_eq!(page(&result).domain, PageDomain::Exists);
    assert_eq!(
        page(&result).bounds,
        PageBounds::OffsetFetch { skip: 3, take: 4 }
    );
    let cat = result.catalog.unwrap();
    assert!(cat.relation.is_none() && cat.join.is_none());
    assert!(cat.dependencies.contains(&(1, 703)));
    let graph = cat.scoped.unwrap();
    assert_eq!(graph.tables, [40, 70]);
    assert_eq!(graph.scopes[0].slots, [3, 4]);
    assert_eq!(graph.scopes[1].slots, [1, 2]);
    assert_eq!(graph.scopes[1].outputs[0].value, ScopeValue::One(1));

    let shared = R41
        .replace("@p2", "@n")
        .replace("@p ", "@n ")
        .replace("WHERE EXISTS", "WHERE NOT EXISTS");
    let result = check(&shared, &[("@n", 1)], &[1, 1], " LIMIT $2 OFFSET $2");
    let graph = result.catalog.unwrap().scoped.unwrap();
    assert_eq!(graph.scopes[0].slots, [2]);
    assert_eq!(graph.scopes[1].slots, [1, 2]);
    assert!(matches!(
        graph.scopes[1].usage,
        ScopeUse::Child {
            op: SubqueryOp::NotExists,
            ..
        }
    ));

    let top = "SELECT TOP (@n) o.Id AS OrderKey FROM dbo.Orders o WHERE o.Id>@m AND EXISTS (SELECT 1 FROM dbo.Shipments s WHERE s.OrderId=o.Id AND s.DeliveredDay<=@n) ORDER BY OrderKey";
    let result = check(top, &[("@n", 2), ("@m", 5)], &[2, 5, 1], " LIMIT $1");
    let graph = result.catalog.unwrap().scoped.unwrap();
    assert_eq!(graph.scopes[0].slots, [1, 2]);
    assert_eq!(graph.scopes[1].slots, [3, 1]);
}

#[test]
fn scoped_paging_rejects_inner_bounds_and_every_other_subquery_domain() {
    let top = format!("SELECT TOP 2 {EXISTS}");
    let hidden = check(&top, &[], &[2, 1], " LIMIT $1");
    assert!(hidden.catalog.unwrap().dependencies.contains(&(0, 401)));
    for bad in [
        top.replace("ORDER BY o.Id", "ORDER BY o.CustomerId"),
        top.replace("o.Id=s.OrderId","s.Id=o.Id"),
        top.replace("SELECT 1", "SELECT TOP 1 1"),
        top.replace("s.OrderId)", "s.OrderId ORDER BY s.Id)"),
        top.replace("s.OrderId)", "s.OrderId ORDER BY s.Id OFFSET 1 ROWS FETCH NEXT 1 ROWS ONLY)"),
        top.replace("s.OrderId)", "s.OrderId AND EXISTS (SELECT 1 FROM dbo.Orders x WHERE x.Id=s.OrderId))"),
        top.replace("ORDER BY", "AND EXISTS (SELECT 1 FROM dbo.Payments p WHERE o.Id=p.OrderId) ORDER BY"),
        "SELECT TOP 1 o.Id FROM dbo.Orders o WHERE o.Id IN (SELECT s.OrderId FROM dbo.Shipments s) ORDER BY o.Id".into(),
        "SELECT TOP 1 o.Id,(SELECT COUNT(*) FROM dbo.Shipments s WHERE s.OrderId=o.Id) AS n FROM dbo.Orders o ORDER BY o.Id".into(),
        "SELECT TOP 1 o.Id FROM dbo.Orders o WHERE (SELECT COUNT(*) FROM dbo.Shipments s WHERE s.OrderId=o.Id)>0 ORDER BY o.Id".into(),
        "WITH t AS (SELECT o.Id FROM dbo.Orders o) SELECT TOP 1 x.Id FROM t x ORDER BY x.Id".into(),
        "SELECT Id FROM dbo.Orders UNION SELECT Id FROM dbo.Payments ORDER BY Id OFFSET 1 ROWS FETCH NEXT 1 ROWS ONLY".into(),
    ] {
        reject(&bad);
    }
}

#[test]
fn composite_outer_key_remains_mandatory_even_on_an_exists_matching_the_fk() {
    let prefix = "SELECT TOP 1 l.Quantity FROM dbo.OrderLines l WHERE EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.Id=l.OrderId) ORDER BY";
    let result = check(
        &format!("{prefix} l.OrderId,l.LineNo"),
        &[],
        &[1, 1],
        " LIMIT $1",
    );
    assert_eq!(page(&result).domain, PageDomain::Exists);
    for missing in [
        "l.LineNo",
        "l.OrderId",
        "l.OrderId,o.Id",
        "l.Quantity,l.LineNo",
    ] {
        reject(&format!("{prefix} {missing}"));
    }
}

#[test]
fn inner_key_coverage_can_propagate_back_across_multiple_verified_edges() {
    let source = "dbo.Orders o JOIN dbo.OrderLines l ON l.OrderId=o.Id JOIN dbo.Payments p ON p.OrderId=o.Id";
    // Ordering by the line FK covers the order PK. Payment.Id is still
    // mandatory, even though Payment.OrderId equals Order.Id as well.
    let inner = format!("SELECT TOP 1 p.Id FROM {source} ORDER BY p.Id,l.OrderId,l.LineNo");
    check(&inner, &[], &[1], " LIMIT $1");
    reject(&inner.replace("p.Id,l.OrderId", "p.OrderId,l.OrderId"));
    reject(&inner.replace("JOIN dbo.OrderLines", "LEFT JOIN dbo.OrderLines"));
    let transitive = inner.replace("l.OrderId,l.LineNo", "p.OrderId,l.LineNo");
    check(&transitive, &[], &[1], " LIMIT $1");
}
