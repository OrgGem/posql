use super::*;
use posql_core::{ScopeEdge, ScopeField, ScopeUse, ScopeValue, ScopedPlan, SubqueryOp};

const V5: &str = include_str!("../../../posql-catalog/src/lab-v5.toml");
fn query(sql: &str) -> Result<QueryPlan> {
    compile_catalog(&CatalogSnapshot::parse(V5)?, sql, &[])
}
fn arg(sql: &str, n: Option<i32>) -> Result<QueryPlan> {
    compile_catalog(&CatalogSnapshot::parse(V5)?, sql, &[("@n".into(), n)])
}
fn scoped(plan: &QueryPlan) -> &ScopedPlan {
    plan.catalog.as_ref().unwrap().scoped.as_ref().unwrap()
}
fn check(sql: &str, tables: &[u32], slots: &[i32]) -> QueryPlan {
    let plan = arg(sql, Some(84)).unwrap();
    let graph = scoped(&plan);
    assert!(graph.valid_shape());
    assert_eq!(graph.tables, tables);
    assert_eq!(plan.sql.matches(" ONLY ").count(), tables.len());
    assert_eq!(plan.sql.matches(" LIMIT ").count(), 1);
    assert!(plan.sql.ends_with(" LIMIT 1001"));
    assert!(!plan.sql.contains('@'));
    let cat = plan.catalog.as_ref().unwrap();
    assert!(cat.join.is_none() && cat.relation.is_none());
    assert_eq!(
        cat.params,
        slots
            .iter()
            .map(|&n| BindValue::Int(Some(n)))
            .collect::<Vec<_>>()
    );
    for (i, col) in plan.columns.iter().enumerate() {
        assert_eq!(col.kind, Kind::Int);
        assert_eq!(cat.outputs[i], OutputOrigin::Scoped { ordinal: i as u8 });
    }
    let v4 = CatalogSnapshot::parse(&V5.replace("format = 5", "format = 4")).unwrap();
    assert!(compile_catalog(&v4, sql, &[("@n".into(), Some(84))]).is_err());
    plan
}

// Provider SQL is frozen here, independent of documentation at build time.
const R27: &str = "SELECT [c].[Id] AS [CustomerId]
FROM [dbo].[Customers] AS [c]
WHERE [c].[Id] <= @n AND EXISTS (
    SELECT 1
    FROM [dbo].[Orders] AS [o]
    WHERE [o].[CustomerId] = [c].[Id])
ORDER BY [c].[Id]";
const R28: &str = "SELECT [o].[Id] AS [OrderId]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n AND NOT EXISTS (
    SELECT 1
    FROM [dbo].[OrderLines] AS [o0]
    WHERE [o0].[OrderId] = [o].[Id])
ORDER BY [o].[Id]";
const R29: &str = "SELECT [p].[Id] AS [ProductId]
FROM [dbo].[Products] AS [p]
WHERE [p].[Id] <= @n AND [p].[Id] IN (
    SELECT [o].[ProductId]
    FROM [dbo].[OrderLines] AS [o]
)
ORDER BY [p].[Id]";
const R30: &str = "SELECT [c].[Id] AS [CustomerId]
FROM [dbo].[Customers] AS [c]
WHERE EXISTS (
    SELECT 1
    FROM [dbo].[Orders] AS [o]
    WHERE [o].[CustomerId] = [c].[Id] AND EXISTS (
        SELECT 1
        FROM [dbo].[OrderLines] AS [o0]
        WHERE [o0].[OrderId] = [o].[Id] AND [o0].[Quantity] >= @n))
ORDER BY [c].[Id]";

#[test]
fn ef_exists_anti_exists_membership_and_three_levels() {
    let a = check(R27, &[10, 40], &[84, 1]);
    assert_eq!(a.columns[0].name, "CustomerId");
    assert!(!a.columns[0].nullable);
    assert!(a.sql.contains("EXISTS (SELECT $2::int4"));
    assert_eq!(scoped(&a).scopes[1].outputs[0].value, ScopeValue::One(2));
    let b = check(R28, &[40, 50], &[84, 1]);
    assert!(b.sql.contains("NOT EXISTS (SELECT $2::int4"));
    assert_eq!(b.columns[0].name, "OrderId");
    let c = check(R29, &[30, 50], &[84]);
    assert!(c.sql.contains(" IN (SELECT "));
    assert_eq!(c.columns[0].name, "ProductId");
    let d = check(R30, &[10, 40, 50], &[1, 1, 84]);
    assert_eq!(d.sql.matches("EXISTS (SELECT ").count(), 2);
    assert_eq!(
        d.catalog.as_ref().unwrap().dependencies,
        [(0, 101), (1, 402), (1, 401), (2, 501), (2, 504)]
    );
    let graph = scoped(&d);
    assert_eq!(graph.scopes[0].slots, []);
    assert_eq!(graph.scopes[1].slots, [1]);
    assert_eq!(graph.scopes[2].slots, [2, 3]);
    assert_eq!(
        graph.scopes[2].usage,
        ScopeUse::Child {
            parent: 1,
            op: SubqueryOp::Exists,
            edge: ScopeEdge {
                from: (2, 501),
                to: (1, 401)
            },
        }
    );
}

#[test]
fn nullable_membership_preserves_not_in_and_reuses_named_bind() {
    let sql = "SELECT o.Id FROM dbo.Orders o WHERE o.Id <= @n AND o.Id NOT IN (
        SELECT p.OrderId FROM dbo.Payments p WHERE p.Id > @N) ORDER BY o.PreviousOrderId DESC";
    let plan = check(sql, &[40, 60], &[84]);
    assert!(plan.sql.contains(" NOT IN (SELECT "));
    assert!(!plan.sql.contains("IS NOT NULL"));
    assert!(plan.sql.contains("DESC NULLS LAST"));
    let graph = scoped(&plan);
    assert_eq!(graph.scopes[1].slots, [1]);
    assert_eq!(
        graph.scopes[1].inputs,
        [ScopeField::Base(602), ScopeField::Base(601)]
    );
    assert!(graph.scopes[1].outputs[0].column.nullable);
    let p = arg(sql, None).unwrap();
    assert_eq!(p.sql, plan.sql);
    assert_eq!(p.catalog.unwrap().params, [BindValue::Int(None)]);
    let filtered = sql.replace("p.Id > @N", "p.OrderId IS NOT NULL");
    assert!(arg(&filtered, Some(1)).unwrap().sql.contains("IS NOT NULL"));
}

#[test]
fn only_direct_explicit_and_valid_edges_cross_a_scope() {
    let sql = "SELECT c.Id AS Visible FROM dbo.Customers c WHERE EXISTS (SELECT 1 FROM dbo.Orders o WHERE c.Id = o.CustomerId)";
    let siblings =
        format!("{sql} AND EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId = c.Id)");
    let plan = query(&siblings).unwrap();
    assert_eq!(scoped(&plan).tables, [10, 40, 40]);
    assert!(!plan.sql.contains("Visible"));
    let self_edge = query("SELECT x.Id FROM dbo.Orders x WHERE EXISTS (SELECT 1 FROM dbo.Orders y WHERE x.PreviousOrderId = y.Id)").unwrap();
    assert_eq!(scoped(&self_edge).tables, [40, 40]);
    for condition in [
        "o.CustomerId = o.Id",
        "c.Id = o.Id",
        "c.Id <> o.CustomerId",
        "c.Id = o.CustomerId OR o.Id = 1",
        "NOT (c.Id = o.CustomerId)",
        "c.Id = o.CustomerId AND c.Id = o.CustomerId",
        "c.Id = o.CustomerId AND c.Id > 0",
        "c.Id = o.CustomerId AND RegionId IS NULL",
        "c.Visible = o.CustomerId",
        "c.Id = o.Unknown",
    ] {
        assert!(
            query(&sql.replace("c.Id = o.CustomerId", condition)).is_err(),
            "{condition}"
        );
    }
    for invalid in [
        sql.replace("Orders o", "Orders c").replace("o.CustomerId","c.CustomerId"),
        sql.replace("SELECT 1","SELECT 2"),
        sql.replace("SELECT 1","SELECT @n"),
        sql.replace("SELECT 1","SELECT TOP 1 1"),
        sql.replace("Orders o","Orders"),
        sql.replace("Customers c","Customers"),
        sql.replace("o.CustomerId)", "o.CustomerId ORDER BY o.Id)"),
        siblings.replace("Orders o WHERE o.CustomerId","Orders j WHERE o.CustomerId"),
        "SELECT o.CustomerId FROM dbo.Orders o WHERE o.CustomerId IN (SELECT c.Id FROM dbo.Customers c)".into(),
        "SELECT o.Id FROM dbo.Orders o WHERE o.Id IN (SELECT p.OrderId FROM dbo.Payments p WHERE p.OrderId=o.Id)".into(),
    ] { assert!(query(&invalid).is_err(), "{invalid}"); }
    assert!(
        arg(
            &R30.replace("[o0].[OrderId] = [o].[Id]", "[o0].[OrderId] = [c].[Id]"),
            None
        )
        .is_err()
    );
}
const R31: &str = "SELECT [o].[Id] AS [OrderId], (
    SELECT COUNT(*)
    FROM [dbo].[OrderLines] AS [o0]
    WHERE [o0].[OrderId] = [o].[Id]) AS [LineCount]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n
ORDER BY [o].[Id]";
const R32: &str = "SELECT [o].[Id] AS [OrderId]
FROM [dbo].[Orders] AS [o]
WHERE (
    SELECT MAX([o0].[Quantity])
    FROM [dbo].[OrderLines] AS [o0]
    WHERE [o0].[OrderId] = [o].[Id]) >= @n
ORDER BY [o].[Id]";

#[test]
fn scalar_projection_and_filter_are_single_native_subqueries() {
    let count = check(R31, &[40, 50], &[84]);
    assert!(count.sql.contains("(SELECT count(*)::int4"));
    assert_eq!(count.columns[1].name, "LineCount");
    assert!(count.columns[1].nullable);
    assert_eq!(
        scoped(&count).scopes[0].outputs[1].value,
        ScopeValue::Scalar(1)
    );
    assert_eq!(
        scoped(&count).scopes[1].outputs[0].value,
        ScopeValue::CountStar
    );
    let max = check(R32, &[40, 50], &[84]);
    assert!(max.sql.contains("WHERE (SELECT max("));
    assert!(max.sql.contains(") >= $1::int4"));
    assert_eq!(
        scoped(&max).scopes[1].outputs[0].value,
        ScopeValue::Max(ScopeField::Base(504))
    );
    assert_eq!(max.columns.len(), 1);
    let quantity = R31
        .replace("COUNT(*)", "[o0].[Quantity]")
        .replace("LineCount", "Quantity")
        .replace(" <= ", " = ");
    let direct = check(&quantity, &[40, 50], &[84]);
    assert!(direct.columns[1].nullable);
    assert!(!scoped(&direct).scopes[1].outputs[0].column.nullable);
    assert!(direct.sql.contains(r#"(SELECT t1."quantity""#));
    for n in [104, 102, 101] {
        assert_eq!(arg(&quantity, Some(n)).unwrap().sql, direct.sql);
    }
}

#[test]
fn scalar_inputs_and_slots_are_scoped_and_ordered() {
    let sql = "SELECT o.Id, (SELECT MAX(l.Quantity) FROM dbo.OrderLines l WHERE l.Quantity > 42 AND o.Id = l.OrderId) AS Peak FROM dbo.Orders o WHERE @n >= (SELECT COUNT(*) FROM dbo.OrderLines l WHERE l.OrderId = o.Id AND l.Quantity < 77)";
    let plan = check(sql, &[40, 50, 50], &[42, 84, 77]);
    assert_eq!(plan.sql.matches("(SELECT ").count(), 2);
    assert_eq!(scoped(&plan).scopes[0].slots, [2]);
    assert_eq!(scoped(&plan).scopes[1].slots, [1]);
    assert_eq!(scoped(&plan).scopes[2].slots, [3]);
    assert!(!plan.sql.contains("Peak"));
    assert!(plan.sql.contains("$2::int4 >= (SELECT count(*)::int4"));
    assert_eq!(
        plan.catalog.unwrap().dependencies,
        [(0, 401), (1, 504), (1, 501), (2, 501), (2, 504)]
    );
}

#[test]
fn scalar_rejects_uncorrelated_modified_or_untyped_shapes() {
    for expression in [
        "COUNT([o0].[LineNo])",
        "SUM([o0].[Quantity])",
        "MAX([o0].[LineTotal])",
        "MAX(DISTINCT [o0].[Quantity])",
        "MAX([o].[Id])",
        "COUNT(*) OVER ()",
        "[o0].[LineNo], [o0].[Quantity]",
        "TOP 1 [o0].[LineNo]",
        "1",
        "(SELECT COUNT(*) FROM dbo.Orders v WHERE v.Id=[o0].[OrderId])",
    ] {
        assert!(
            arg(&R31.replace("COUNT(*)", expression), None).is_err(),
            "{expression}"
        );
    }
    for sql in [
        R31.replace(" AS [LineCount]", ""),
        R31.replace("[o0].[OrderId] = [o].[Id]", "[o0].[OrderId] > 0"),
        R31.replace("[o].[Id]) AS", "[o].[Id] GROUP BY [o0].[OrderId]) AS"),
        R31.replace(
            "[o].[Id]) AS",
            "[o].[Id] AND EXISTS (SELECT 1 FROM dbo.Orders t WHERE t.Id=[o0].[OrderId])) AS",
        ),
        R32.replace(">= @n", ">= [o].[Id] AND [o].[Id] >= @n"),
        R32.replace(">= @n", "IS NOT NULL AND [o].[Id] >= @n"),
    ] {
        assert!(arg(&sql, None).is_err(), "{sql}");
    }
}
