//! Independent T-SQL requests and an unrelated physical mapping.
use super::*;
use posql_core::ReadOp;

const T99: [&str; 8] = [
    "SELECT p.Id, DATEDIFF(day, CONVERT(date,p.Updated), p.Published) AS Elapsed FROM dbo.Products p WHERE p.Id<=4 ORDER BY p.Id",
    "SELECT p.Id, DATEPART(month,p.Updated) AS M FROM dbo.Products p WHERE DATEPART(day,p.Published)=29 ORDER BY p.Id",
    "SELECT p.Id, p.Amount+p.Amount AS Twice FROM dbo.Payments p WHERE p.Id<=104 ORDER BY p.Id",
    "SELECT l.OrderId,l.LineNo,l.Quantity*p.Price AS Total FROM dbo.OrderLines l JOIN dbo.Products p ON l.ProductId=p.Id WHERE l.OrderId<=103 ORDER BY l.OrderId,l.LineNo",
    "SELECT p.Id,COALESCE(p.Amount,CAST(p.Id AS decimal(12,2))) AS Net FROM dbo.Payments p WHERE p.Id<=104 ORDER BY p.Id",
    "SELECT l.OrderId,l.LineNo,COALESCE(l.LineTotal,p.Price) AS Chosen FROM dbo.OrderLines l INNER JOIN dbo.Products p ON p.Id=l.ProductId WHERE l.OrderId<=106 AND p.Price+p.Price>l.LineTotal ORDER BY l.OrderId,l.LineNo",
    "SELECT p.Id,DATEPART(year,CAST(p.Updated AS date)) AS Y FROM dbo.Products p WHERE DATEDIFF(day,p.Published,CAST(p.Updated AS date))=1 ORDER BY p.Id",
    "SELECT o.Id,p.Id AS PaymentId,COALESCE(p.Amount,0.0)+COALESCE(p.Amount,0.0) AS Twice FROM dbo.Orders o LEFT JOIN dbo.Payments p ON p.OrderId=o.Id WHERE o.Id<=104 ORDER BY o.Id,p.Id",
];

#[test]
fn all_eight_tsql_statements_prove_outputs_in_logical_order() {
    let money = decimal(12, 2);
    let expected = [
        (
            ComputeOp::DateDiffDay,
            Kind::Int,
            true,
            vec![(0, 308), (0, 307)],
        ),
        (
            ComputeOp::DatePart(posql_core::DateUnit::Month),
            Kind::Int,
            false,
            vec![(0, 308)],
        ),
        (ComputeOp::DecimalAdd, decimal(13, 2), true, vec![(0, 603)]),
        (
            ComputeOp::DecimalMul,
            decimal(23, 2),
            false,
            vec![(0, 504), (1, 306)],
        ),
        (
            ComputeOp::DecimalCoalesce,
            money,
            false,
            vec![(0, 603), (0, 601)],
        ),
        (
            ComputeOp::DecimalCoalesce,
            money,
            false,
            vec![(0, 505), (1, 306)],
        ),
        (
            ComputeOp::DatePart(posql_core::DateUnit::Year),
            Kind::Int,
            false,
            vec![(0, 308)],
        ),
        (ComputeOp::DecimalAdd, decimal(13, 2), false, vec![(1, 603)]),
    ];
    for (i, (op, kind, nullable, columns)) in expected.into_iter().enumerate() {
        let plan = query(T99[i]);
        let spec = plan.catalog.unwrap();
        assert_eq!(
            spec.outputs.last(),
            Some(&OutputOrigin::Computed {
                op,
                kind,
                nullable,
                columns,
                slots: if i == 7 { vec![1, 2] } else { vec![] }
            }),
            "T99.{:02}",
            i + 1
        );
        assert!(spec.read.as_ref().unwrap().filter.is_some());
        if i == 7 {
            assert_eq!(spec.params.len(), 3);
            assert_eq!(spec.params[0], spec.params[1]);
            assert_eq!(spec.params[2], BindValue::Int(Some(104)));
            assert!(plan.sql.contains("$1::numeric(1,1)"));
            assert!(plan.sql.contains("$2::numeric(1,1)"));
        }
    }
}

#[test]
fn rpc_and_literal_are_distinct_roles_even_for_equal_values() {
    for (i, limit) in [(0, 4), (2, 104), (3, 103), (7, 104)] {
        let sql = T99[i];
        let new = sql.replace(&format!("<={limit}"), "<=@n");
        let old = query(sql);
        let args = [("@n".to_owned(), Some(limit))];
        let rpc = compile_catalog(&LAB, &new, &args).unwrap();
        let (a, b) = (old.catalog.unwrap(), rpc.catalog.unwrap());
        assert_eq!(old.sql, rpc.sql);
        assert_eq!(a.params, b.params);
        assert_ne!(a.read, b.read);
        let slot = b.params.len();
        assert!(
            a.read
                .unwrap()
                .nodes
                .iter()
                .any(|n| n.op == ReadOp::Literal(slot) && !n.nullable)
        );
        assert!(
            b.read
                .unwrap()
                .nodes
                .iter()
                .any(|n| n.op == ReadOp::Slot(slot) && n.nullable)
        );
    }
}

#[test]
fn aliases_keys_and_quoted_storage_come_from_the_current_snapshot() {
    fn rename(s: &str) -> String {
        s.replace("dbo", "store")
            .replace("Products", "Inventory")
            .replace("OrderLines", "Details")
            .replace("Orders", "Tickets")
            .replace("Payments", "Receipts")
            .replace("Id", "Key")
            .replace("LineNo", "Seq")
            .replace("Published", "Opened")
            .replace("Updated", "Modified")
            .replace("Quantity", "Units")
            .replace("Amount", "Due")
            .replace("Price", "Cost")
            .replace("LineTotal", "Balance")
    }
    let text = rename(V9)
        .replace(
            r#"physical = ["public", ""#,
            r#"physical = ["New\"place", "test."#,
        )
        .replace(r#"column = ""#, r#"column = "col\"."#);
    let catalog = crate::catalog::tests::renumber(&LAB, text);
    for sql in T99 {
        let changed = rename(sql)
            .replace("p.Key=l.ProductKey", "l.ProductKey=p.Key")
            .replace("p.OrderKey=o.Key", "o.Key=p.OrderKey")
            .replace(" p ", " pay_src ")
            .replace("p.", "pay_src.");
        reject(&changed);
        let plan = compile_catalog(&catalog, &changed, &[])
            .unwrap_or_else(|e| panic!("{e} for {changed}"));
        assert!(plan.sql.contains(r#""New""place"."test."#));
        assert!(plan.sql.contains(r#"."col""."#));
        assert!(!plan.sql.contains("pay_src"));
        assert!(!plan.sql.contains("store."));
        let spec = plan.catalog.unwrap();
        assert!(spec.dependencies.iter().all(|&(_, id)| id > 1000));
        assert!(spec.relation.unwrap().tables.iter().all(|&id| id > 1000));
    }
}

#[test]
fn same_nullable_operand_can_be_in_projection_and_filter_with_one_named_slot() {
    let sql = "SELECT Id, COALESCE(Amount,@x)+Amount AS Total FROM dbo.Payments WHERE COALESCE(Amount,@X)+Amount IS NULL ORDER BY Id";
    let bind = |kind, value| {
        let v = BindValue::new(kind, value).unwrap();
        compile_catalog_typed(&LAB, sql, &[("@x".to_owned(), v)])
    };
    let a = bind(decimal(12, 2), Value::Null).unwrap();
    let b = bind(decimal(12, 2), Value::Decimal(0)).unwrap();
    assert_eq!(a.sql, b.sql);
    assert_eq!(a.columns, b.columns);
    assert!(a.columns[1].nullable);
    assert_eq!(a.sql.matches("$1::numeric(12,2)").count(), 2);
    let spec = a.catalog.unwrap();
    assert_eq!(spec.params.len(), 1);
    assert_eq!(spec.read, b.catalog.unwrap().read);
    assert!(bind(decimal(1, 1), Value::Decimal(0)).is_err());
    assert!(bind(decimal(13, 2), Value::Null).is_err());
}

#[test]
fn only_v9_adds_t99_and_no_snapshot_changes_the_customer_key() {
    let snapshots = [
        include_str!("../../../../posql-catalog/src/lab.toml"),
        include_str!("../../../../posql-catalog/src/lab-v2.toml"),
        include_str!("../../../../posql-catalog/src/lab-v3.toml"),
        include_str!("../../../../posql-catalog/src/lab-v4.toml"),
        include_str!("../../../../posql-catalog/src/lab-v5.toml"),
        include_str!("../../../../posql-catalog/src/lab-v6.toml"),
        include_str!("../../../../posql-catalog/src/lab-v7.toml"),
        include_str!("../../../../posql-catalog/src/lab-v8.toml"),
        V9,
    ];
    let key = "SELECT Id FROM dbo.Customers WHERE Id=@id";
    let args = [("@id".to_owned(), Some(1))];
    let expected = compile_catalog(&LAB, key, &args).unwrap();
    let mut seen = std::collections::HashSet::new();
    for (i, text) in snapshots.into_iter().enumerate() {
        let catalog = CatalogSnapshot::parse(text).unwrap();
        assert_eq!(catalog.format() as usize, i + 1);
        assert!(seen.insert(catalog.digest()));
        let current = compile_catalog(&catalog, key, &args).unwrap();
        assert_eq!(current.columns, expected.columns);
        assert_eq!(current.sql, expected.sql);
        for sql in T99 {
            assert_eq!(
                compile_catalog(&catalog, sql, &[]).is_ok(),
                i == 8,
                "v{} {sql}",
                i + 1
            );
        }
    }
}

#[test]
fn both_nullable_and_non_null_sources_follow_join_direction() {
    let sql = "SELECT o.Id, p.Id AS PaymentId, COALESCE(p.Amount,p.Amount)+p.Amount AS Total FROM dbo.Orders o LEFT JOIN dbo.Payments p ON o.Id=p.OrderId WHERE (p.Amount+p.Amount) IS NOT NULL ORDER BY o.Id,p.Id DESC";
    let plan = query(sql);
    assert!(!plan.columns[0].nullable);
    assert!(plan.columns[1].nullable && plan.columns[2].nullable);
    assert!(plan.sql.contains(" DESC NULLS LAST"));
    let from_parent = "SELECT p.Id, l.LineNo,l.LineTotal, l.Quantity*p.Price AS Total FROM dbo.Products p LEFT JOIN dbo.OrderLines l ON p.Id=l.ProductId ORDER BY p.Id,l.OrderId,l.LineNo";
    let p = query(from_parent);
    assert!(p.columns[1..].iter().all(|c| c.nullable));
    assert_eq!(p.columns[2].kind, decimal(12, 2));
    assert_eq!(p.columns[3].kind, decimal(23, 2));
    reject(&from_parent.replace(",l.OrderId,l.LineNo", ",l.LineNo"));
    let inner = query(&from_parent.replace("LEFT JOIN", "INNER JOIN"));
    assert!(inner.columns.iter().all(|c| !c.nullable));
    assert!(!inner.sql.contains("NULLS "));
}
