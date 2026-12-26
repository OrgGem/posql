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
const T1: &str = "WITH [Latest] AS (
    SELECT [s].[OrderId], MAX([s].[DeliveredDay]) AS [LastDay]
    FROM [dbo].[Shipments] AS [s]
    GROUP BY [s].[OrderId]
)
SELECT [l].[OrderId], [l].[LastDay]
FROM [Latest] AS [l]
WHERE [l].[OrderId] <= @n
ORDER BY [l].[OrderId]";
const T2: &str = "WITH [Delivered] AS (
    SELECT [s].[OrderId], [s].[DeliveredDay]
    FROM [dbo].[Shipments] AS [s]
    WHERE [s].[DeliveredDay] IS NOT NULL
), [Totals] AS (
    SELECT [d].[OrderId], COUNT(*) AS [DeliveredCount]
    FROM [Delivered] AS [d]
    GROUP BY [d].[OrderId]
)
SELECT [t].[OrderId], [t].[DeliveredCount]
FROM [Totals] AS [t]
WHERE [t].[OrderId] <= @n
ORDER BY [t].[OrderId]";

#[test]
fn ordered_cte_outputs_preserve_type_nullability_and_physical_origin() {
    use posql_core::ScopeSource;
    for (sql, label, depth) in [(T1, "LastDay", 1), (T2, "DeliveredCount", 2)] {
        let plan = check(sql, &[70], &[84]);
        assert!(plan.sql.starts_with("WITH w0 AS (SELECT "));
        assert_eq!(plan.sql.matches(" AS (SELECT ").count(), depth);
        assert_eq!(plan.sql.matches(" FROM w").count(), depth);
        assert!(!plan.sql.contains(label));
        assert_eq!(plan.columns[0].name, "OrderId");
        assert!(!plan.columns[0].nullable);
        assert_eq!(plan.columns[1].name, label);
        assert!(plan.columns[1].nullable);
        assert_eq!(
            plan.catalog.as_ref().unwrap().dependencies,
            [(0, 702), (0, 703)]
        );
        let graph = scoped(&plan);
        assert_eq!(graph.scopes.len(), depth + 1);
        assert_eq!(graph.scopes[0].source, ScopeSource::Table(0));
        for i in 1..=depth {
            assert_eq!(graph.scopes[i - 1].usage, ScopeUse::Cte);
            assert_eq!(graph.scopes[i].source, ScopeSource::Cte((i - 1) as u8));
        }
        let root = graph.root().unwrap();
        assert_eq!(root.outputs[1].value, ScopeValue::Field(ScopeField::Cte(1)));
        assert_eq!(root.inputs, [ScopeField::Cte(0), ScopeField::Cte(1)]);
        assert_eq!(root.slots, [1]);
        for n in [100, 101, 104, 106] {
            let batch = query(&sql.replace("@n", &n.to_string())).unwrap();
            assert_eq!(plan.sql, batch.sql);
            assert_eq!(batch.catalog.unwrap().params, [BindValue::Int(Some(n))]);
        }
    }
    let t1 = arg(T1, None).unwrap();
    let t2 = arg(T2, None).unwrap();
    assert_eq!(scoped(&t1).scopes[0].group, Some(ScopeField::Base(702)));
    assert_eq!(scoped(&t2).scopes[1].group, Some(ScopeField::Cte(0)));
    assert!(t2.sql.contains("count(*)::int4"));
}

#[test]
fn cte_bind_positions_follow_definitions_before_root() {
    let sql = "WITH FirstRows AS (SELECT o.Id AS Key1, o.PreviousOrderId AS Key2 FROM dbo.Orders o WHERE Id > 5 AND o.Id <= @n), SecondRows AS (SELECT f.Key2 AS Value2, f.Key1 FROM FirstRows f WHERE Key1 >= 6) SELECT s.Value2 AS OutValue FROM SecondRows s WHERE s.Key1 <= @N AND s.Value2 <> 7 ORDER BY OutValue";
    let plan = check(sql, &[40], &[5, 84, 6, 7]);
    assert!(plan.columns[0].nullable);
    assert!(plan.sql.contains(r#"ORDER BY t2."v0" ASC NULLS FIRST"#));
    let graph = scoped(&plan);
    assert_eq!(graph.scopes[0].slots, [1, 2]);
    assert_eq!(graph.scopes[1].slots, [3]);
    assert_eq!(graph.scopes[2].slots, [2, 4]);
    for original in ["FirstRows", "Key1", "SecondRows", "OutValue"] {
        assert!(!plan.sql.contains(original));
    }
}

#[test]
fn cte_definitions_form_a_finite_chain_of_named_projection_boundaries() {
    let body = "SELECT o.Id AS Key1 FROM dbo.Orders o";
    let tail = "SELECT r.Key1 FROM MyRows r";
    let command = format!("WITH MyRows AS ({body}) {tail}");
    assert!(query(&command).is_ok());
    for invalid in [
        command.replace(body,"SELECT x.Key1 FROM MyRows x"),
        command.replace(body,"SELECT x.Key1 FROM NextRows x").replace(tail, &format!(", NextRows AS ({body}) {tail}")),
        command.replace("MyRows","orders"),
        command.replace("MyRows AS","MyRows(Key1) AS"),
        command.replace("Key1 FROM dbo", "Key1, o.CustomerId AS key1 FROM dbo"),
        command.replace("o.Id AS Key1","COUNT(*)").replace("o)", "o GROUP BY o.Id)"),
        command.replace("o.Id AS Key1","COUNT(*) AS Key1"),
        command.replace("o.Id AS Key1","o.Id AS Key1, COUNT(*) AS N").replace("o)", "o GROUP BY o.CustomerId)"),
        command.replace("o)", "o ORDER BY o.Id)"),
        command.replace(body, "DELETE FROM dbo.Orders"),
        command.replace(tail,"SELECT r.Id FROM MyRows r"),
        command.replace(tail,"SELECT r.Key1 FROM MyRows r, MyRows x"),
        command.replace(tail,"SELECT r.Key1 FROM MyRows r JOIN MyRows x ON x.Key1 = r.Key1"),
        command.replace(tail,"SELECT r.Key1 FROM MyRows r WHERE EXISTS (SELECT 1 FROM dbo.OrderLines l WHERE l.OrderId = r.Key1)"),
        command.replace(tail,"SELECT o.Id FROM dbo.Orders o"),
        command.replace(tail,"SELECT r.Key1 FROM dbo.MyRows r"),
        command.replace(tail,"SELECT r.Key1 FROM MyRows r WITH (NOLOCK)"),
        command.replace(tail,&format!(", NextRows AS ({tail}) {tail}")),
        command.replace(tail,&format!(", myrows AS ({tail}) {tail}")),
        command.replace(tail,&format!(", SecondRows AS ({tail}), ThirdRows AS (SELECT s.Key1 FROM SecondRows s) SELECT t.Key1 FROM ThirdRows t")),
    ] { assert!(query(&invalid).is_err(), "{invalid}"); }
}
const R33: &str = "SELECT [o].[Id] AS [OrderId]
FROM [dbo].[Orders] AS [o]
WHERE EXISTS (
    SELECT 1
    FROM [dbo].[Shipments] AS [s]
    WHERE [s].[OrderId] = [o].[Id] AND [s].[DeliveredDay] <= @n)
ORDER BY [o].[Id]";
const R34: &str = "SELECT [o].[Id] AS [OrderId], (
    SELECT MAX([s].[DeliveredDay])
    FROM [dbo].[Shipments] AS [s]
    WHERE [s].[OrderId] = [o].[Id]) AS [LastDay]
FROM [dbo].[Orders] AS [o]
WHERE [o].[Id] <= @n
ORDER BY [o].[Id]";

#[test]
fn extension_depends_on_the_approved_mapping_in_both_join_directions() {
    let exists = check(R33, &[40, 70], &[1, 84]);
    let max = check(R34, &[40, 70], &[84]);
    assert_eq!(
        exists.catalog.unwrap().dependencies,
        [(0, 401), (1, 702), (1, 703)]
    );
    assert!(max.columns[1].nullable);
    assert_eq!(max.columns[1].name, "LastDay");
    let six = CatalogSnapshot::parse(V5.split("[[tables]]\nid = 70").next().unwrap()).unwrap();
    let no_edge = CatalogSnapshot::parse(V5.rsplit_once("[[joins]]").unwrap().0).unwrap();
    let full = CatalogSnapshot::parse(V5).unwrap();
    let remapped = V5
        .replace("Shipments", "Drops")
        .replace("70", "81")
        .replace(r#""public", "shipments""#, r#""log.ist", 'New. "Rows"'"#)
        .replace(r#""delivered_day""#, r#"'Finish."Day"'"#);
    let changed = CatalogSnapshot::parse(&remapped).unwrap();
    let args = [("@n".to_owned(), Some(84))];
    for sql in [R33, R34] {
        for catalog in [&six, &no_edge, &changed] {
            assert!(compile_catalog(catalog, sql, &args).is_err());
        }
        let adjusted =
            compile_catalog(&changed, &sql.replace("Shipments", "Drops"), &args).unwrap();
        assert_eq!(scoped(&adjusted).tables, [40, 81]);
        assert!(adjusted.sql.contains(r#"ONLY "log.ist"."New. ""Rows""""#));
        assert!(adjusted.sql.contains(r#"t1."Finish.""Day""""#));
        assert!(adjusted.catalog.unwrap().dependencies.contains(&(1, 813)));
    }
    for from in [
        "dbo.Orders o JOIN dbo.Shipments s ON s.OrderId = o.Id",
        "dbo.Shipments s JOIN dbo.Orders o ON o.Id = s.OrderId",
    ] {
        let sql = format!("SELECT o.Id, s.DeliveredDay FROM {from}");
        let plan = compile_catalog(&full, &sql, &[]).unwrap();
        assert!(plan.catalog.unwrap().relation.is_some());
        assert!(compile_catalog(&no_edge, &sql, &[]).is_err());
        let adjusted = compile_catalog(&changed, &sql.replace("Shipments", "Drops"), &[]).unwrap();
        assert!(adjusted.sql.contains(r#"ONLY "log.ist"."New. ""Rows""""#));
    }
}
