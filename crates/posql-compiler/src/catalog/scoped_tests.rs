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
pub(super) const R30: &str = "SELECT [c].[Id] AS [CustomerId]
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
pub(super) const T1: &str = "WITH [Latest] AS (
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

fn repeated_filter(n: usize) -> String {
    vec!["Id > 1"; n].join(" AND ")
}

#[test]
fn cte_and_root_share_all_bind_and_node_budgets() {
    let statement = |n| {
        format!(
            "WITH A AS (SELECT Id FROM dbo.Orders o WHERE {}), B AS (SELECT Id FROM A a WHERE {}) SELECT Id FROM B b WHERE {}",
            repeated_filter(11),
            repeated_filter(11),
            repeated_filter(n)
        )
    };
    // 3 projections + 32 comparisons (3 nodes each) + 29 ANDs = 128.
    let sql = statement(10);
    let plan = query(&sql).unwrap();
    assert_eq!(
        plan.catalog.unwrap().params,
        vec![BindValue::Int(Some(1)); 32]
    );
    assert!(query(&format!("{sql} ORDER BY Id")).is_err()); // node 129
    assert!(query(&statement(11)).is_err());
    // Check depth and node counters independently of parser recursion.
    let mut budget = Budget::default();
    for _ in 0..128 {
        budget.charge(16).unwrap();
    }
    assert!(budget.charge(1).is_err());
    assert!(Budget::default().charge(17).is_err());
    let statement = |leaves| {
        format!(
            "WITH A AS (SELECT Id FROM dbo.Orders o WHERE {}) SELECT Id FROM A a",
            repeated_filter(leaves)
        )
    };
    assert!(query(&statement(15)).is_ok());
    assert!(query(&statement(16)).is_err());
}

#[test]
fn occurrence_depth_and_scope_budgets_are_distinct() {
    let clause = "EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId = c.Id)";
    let statement = |n| {
        format!(
            "SELECT c.Id FROM dbo.Customers c WHERE {}",
            vec![clause; n].join(" AND ")
        )
    };
    let valid = query(&statement(5)).unwrap();
    assert_eq!(scoped(&valid).tables, [10, 40, 40, 40, 40, 40]);
    assert_eq!(valid.catalog.unwrap().params.len(), 5);
    assert!(query(&statement(6)).is_err());
    assert!(arg(R30, None).is_ok());
    let grandchild = " AND EXISTS (SELECT 1 FROM dbo.Products p WHERE p.Id = [o0].[ProductId])";
    let too_deep = R30.replace(">= @n", &format!(">= @n{grandchild}"));
    assert!(arg(&too_deep, None).is_err());
}

#[test]
fn projection_and_order_limits_apply_per_select() {
    let keys = |n| {
        (0..n)
            .map(|i| format!("Id AS Key{i}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let root = |n| {
        format!(
            "SELECT {} FROM dbo.Customers c WHERE EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId = c.Id)",
            keys(n)
        )
    };
    assert_eq!(query(&root(32)).unwrap().columns.len(), 32);
    assert!(query(&root(33)).is_err());
    let cte = |n, m| {
        format!(
            "WITH L AS (SELECT {} FROM dbo.Customers c) SELECT Key0 FROM L l ORDER BY {}",
            keys(n),
            (0..m)
                .map(|i| format!("Key{i}"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    assert!(query(&cte(32, 8)).is_ok());
    assert!(query(&cte(32, 9)).is_err());
    assert!(query(&cte(33, 8)).is_err());
}

#[test]
fn scoped_request_size_and_token_ceiling_are_global() {
    let select = R27.replace("@n", "2");
    let padded = format!("{}{}", select, " ".repeat(8192 - select.len()));
    assert!(query(&padded).is_ok());
    assert!(query(&(padded + " ")).is_err());
    let tokens = |sql: &str| {
        request_tokens(sql, &[] as &[(String, i32)])
            .unwrap()
            .into_iter()
            .filter(|t| !matches!(t.token, Token::Whitespace(_)))
            .count()
    };
    let mut near = format!(
        "WITH A AS (SELECT Id FROM dbo.Orders o WHERE {}), B AS (SELECT Id FROM A a WHERE {}) SELECT Id FROM B b WHERE {}",
        repeated_filter(11),
        repeated_filter(11),
        repeated_filter(10)
    );
    // At the lexer boundary isolate the token ceiling from node and
    // depth limits with trailing statement terminators.
    let n = tokens(&near);
    near.push_str(&";".repeat(256 - n));
    assert_eq!(tokens(&near), 256);
    assert!(request_tokens(&(near + ";"), &[] as &[(String, i32)]).is_err());
}

#[test]
fn scoped_values_require_exact_integer_binds_and_preserve_typed_null() {
    let catalog = CatalogSnapshot::parse(V5).unwrap();
    for sql in [R27, R28, R29, R30, R31, R32, R33, R34, T1, T2] {
        assert!(query(sql).is_err());
        let value = BindValue::new(Kind::SmallInt, posql_core::Value::Null).unwrap();
        assert!(compile_catalog_typed(&catalog, sql, &[("@n".into(), value)]).is_err());
        for args in [
            [("@n".into(), None), ("@unused".into(), None)],
            [("@N".into(), None), ("@n".into(), Some(0))],
        ] {
            assert!(compile_catalog(&catalog, sql, &args).is_err());
        }
        let nullable = arg(sql, None).unwrap();
        let args = &nullable.catalog.as_ref().unwrap().params;
        assert_eq!(
            args.iter()
                .filter(|v| matches!(v, BindValue::Int(None)))
                .count(),
            1
        );
    }
    for n in [i32::MIN, i32::MAX] {
        let plan = query(&R27.replace("@n", &n.to_string())).unwrap();
        assert_eq!(plan.catalog.unwrap().params[0], BindValue::Int(Some(n)));
    }
    for v in [
        "-2147483649",
        "2147483648",
        "'1'",
        "@x",
        "NULL",
        "1.5",
        "1 + 1",
    ] {
        assert!(query(&R27.replace("@n", v)).is_err(), "{v}");
    }
}

#[test]
fn no_fallback_or_flat_clause_mixing_for_scoped_shapes() {
    let sql = "SELECT c.Id FROM dbo.Customers c WHERE EXISTS (SELECT 1 FROM dbo.Orders o WHERE c.Id=o.CustomerId)";
    for statement in [
        sql.replace("c.Id FROM", "TOP 1 c.Id FROM"),
        sql.replace("c.Id FROM", "DISTINCT c.Id FROM"),
        sql.replace("c.Id FROM", "c.Name FROM"),
        sql.replace("c.Id FROM", "c.Id AS A, c.Id AS a FROM"),
        sql.replace("c.Id FROM", "c.Id INTO temp FROM"),
        sql.replace("c WHERE", "c JOIN dbo.Regions r ON c.RegionId=r.Id WHERE"),
        sql.replace("dbo.Orders o", "dbo.Orders o WITH (NOLOCK)"),
        sql.replace(
            "c.Id=o.CustomerId",
            "o.Id>0 AND (c.Id=o.CustomerId OR o.Id<10)",
        ),
        sql.replace(
            "c.Id=o.CustomerId",
            "c.Id=o.CustomerId AND o.Id IN (SELECT p.OrderId FROM dbo.Payments p)",
        ),
        sql.replace("c.Id FROM", "c.Id AS RegionId FROM") + " ORDER BY RegionId",
        format!("{sql} OFFSET 2 ROWS"),
        format!("{sql} UNION ALL {sql}"),
        format!("{sql} GROUP BY c.Id"),
        format!("{sql} ORDER BY c.Id, Id"),
        format!("{sql} ORDER BY c.Id NULLS LAST"),
        format!("{sql}; SELECT 1"),
    ] {
        assert!(query(&statement).is_err(), "{statement}");
    }
    assert!(query(&sql.replace("(SELECT", "( /* alias */ SELECT")).is_ok());
    // Parentheses around flat expressions and a quoted identifier do not
    // send a legacy statement down the scoped path.
    let flat = query("SELECT Id AS [SELECT] FROM dbo.Customers WHERE (Id > 1)").unwrap();
    assert!(flat.catalog.unwrap().scoped.is_none());
}

#[test]
fn emitted_pg_is_stable_for_each_bench95_shape() {
    // Freeze synthetic SQL used for EXPLAIN independently of request labels.
    for (query, expected) in [
        (
            R30,
            concat!(
                r#"SELECT t0."customer_id" AS "v0" FROM ONLY "public"."customers" AS t0 "#,
                r#"WHERE EXISTS (SELECT $1::int4 AS "v0" FROM ONLY "public"."orders" AS t1 "#,
                r#"WHERE t1."customer_id" = t0."customer_id" AND EXISTS ("#,
                r#"SELECT $2::int4 AS "v0" FROM ONLY "public"."order_lines" AS t2 "#,
                r#"WHERE t2."order_id" = t1."order_id" AND t2."quantity" >= $3::int4)) "#,
                r#"ORDER BY t0."customer_id" ASC LIMIT 1001"#,
            ),
        ),
        (
            R34,
            concat!(
                r#"SELECT t0."order_id" AS "v0", (SELECT max(t1."delivered_day") AS "v0" "#,
                r#"FROM ONLY "public"."shipments" AS t1 WHERE t1."order_id" = t0."order_id") AS "v1" "#,
                r#"FROM ONLY "public"."orders" AS t0 WHERE t0."order_id" <= $1::int4 "#,
                r#"ORDER BY t0."order_id" ASC LIMIT 1001"#,
            ),
        ),
        (
            T2,
            concat!(
                r#"WITH w0 AS (SELECT t0."order_id" AS "v0", t0."delivered_day" AS "v1" "#,
                r#"FROM ONLY "public"."shipments" AS t0 WHERE t0."delivered_day" IS NOT NULL), "#,
                r#"w1 AS (SELECT t1."v0" AS "v0", count(*)::int4 AS "v1" FROM w0 AS t1 GROUP BY t1."v0") "#,
                r#"SELECT t2."v0" AS "v0", t2."v1" AS "v1" FROM w1 AS t2 WHERE t2."v0" <= $1::int4 "#,
                r#"ORDER BY t2."v0" ASC LIMIT 1001"#,
            ),
        ),
    ] {
        assert_eq!(arg(query, Some(101)).unwrap().sql, expected);
        let renamed = query
            .replace("[o]", "[SomeOrder]")
            .replace("[s]", "[Bundle]")
            .replace("[c]", "[Client]")
            .replace("[Delivered]", "[FirstData]")
            .replace("[DeliveredCount]", "[NumberReceived]");
        assert_eq!(arg(&renamed, None).unwrap().sql, expected);
    }
}

#[test]
fn format_six_preserves_legacy_slots_and_plans() {
    let current =
        CatalogSnapshot::parse(include_str!("../../../posql-catalog/src/lab-v6.toml")).unwrap();
    for sql in [
        R27,
        R28,
        R29,
        "SELECT TOP (@n) Name FROM dbo.Customers ORDER BY Id",
        "SELECT l.LineNo FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId WHERE o.Id>@n",
        "SELECT OrderId, SUM(LineTotal) AS amount FROM dbo.OrderLines WHERE OrderId <= @n GROUP BY OrderId",
        "SELECT Id FROM dbo.Orders WHERE Id > @n UNION ALL SELECT Id FROM dbo.Payments WHERE Id <= @n",
    ] {
        let old = arg(sql, Some(10)).unwrap();
        let new = compile_catalog(&current, sql, &[("@n".into(), Some(10))]).unwrap();
        assert_ne!(new.source, old.source);
        assert_eq!(new.catalog, old.catalog);
        assert_eq!(new.sql, old.sql);
        assert_eq!(new.columns, old.columns);
        assert!(new.catalog.unwrap().page.is_none());
    }
}
