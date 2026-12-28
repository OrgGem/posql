use super::{CatalogSnapshot, compile_catalog, compile_catalog_typed};
use posql_core::{BindValue, ComputeOp, Kind, OutputOrigin, ReadOp};

const V7: &str = include_str!("../../../posql-catalog/src/lab-v7.toml");
const V6: &str = include_str!("../../../posql-catalog/src/lab-v6.toml");

#[test]
fn empty_and_padded_collections_retain_all_sources_and_distinct_slots() {
    let lab = CatalogSnapshot::parse(V7).unwrap();
    let old = CatalogSnapshot::parse(V6).unwrap();
    let empty = "SELECT Id,RegionId FROM dbo.Customers WHERE 0 = 1 ORDER BY Id";
    let plan = compile_catalog(&lab, empty, &[]).unwrap();
    let spec = plan.catalog.unwrap();
    assert_eq!(
        spec.params,
        [BindValue::Int(Some(0)), BindValue::Int(Some(1))]
    );
    assert_eq!(spec.dependencies, [(0, 101), (0, 103)]);
    assert!(plan.sql.contains("WHERE ($1::integer = $2::integer)"));
    assert!(compile_catalog(&old, empty, &[]).is_err());
    for n in [16, 17, 20, 21] {
        let args: Vec<_> = (1..=n)
            .map(|i| (format!("@ids{i}"), Some(i.min(12))))
            .collect();
        let list = args
            .iter()
            .map(|(s, _)| s.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!("SELECT Id FROM dbo.Customers WHERE Id IN ({list})");
        assert_eq!(compile_catalog(&old, &sql, &args).is_ok(), n <= 16);
        let plan = compile_catalog(&lab, &sql, &args);
        assert_eq!(plan.is_ok(), n <= 20);
        if let Ok(plan) = plan {
            assert_eq!(plan.catalog.unwrap().params.len(), args.len());
        }
        if n > 16 {
            assert!(compile_catalog(&lab, &sql.replace(" IN", " NOT IN"), &args).is_err());
        }
    }
    for sql in [
        "SELECT Id FROM dbo.Customers WHERE Id IN ()",
        "SELECT Id FROM dbo.Customers WHERE 0 = 1 OR Missing = 0",
        "SELECT Id FROM dbo.Missing WHERE 0 = 1",
        "SELECT Id FROM dbo.Customers WHERE 0 = 1; SELECT 1",
    ] {
        assert!(compile_catalog(&lab, sql, &[]).is_err(), "{sql}");
    }
}

#[test]
fn searched_case_uses_one_typed_plan_for_join_filter_and_projection() {
    let lab = CatalogSnapshot::parse(V7).unwrap();
    let code = "CASE WHEN o.PreviousOrderId IS NULL THEN 0 WHEN o.PreviousOrderId < @pivot THEN 1 ELSE 2 END";
    let sql =
        format!("SELECT o.Id,{code} AS Band FROM dbo.Orders o WHERE o.Id <= @n ORDER BY o.Id");
    let args = [("@n".into(), Some(105)), ("@pivot".into(), Some(102))];
    let plan = compile_catalog(&lab, &sql, &args).unwrap();
    let spec = plan.catalog.unwrap();
    assert_eq!(
        spec.params,
        [0, 102, 1, 2, 105].map(|n| BindValue::Int(Some(n)))
    );
    assert_eq!(
        spec.outputs[1],
        OutputOrigin::Computed {
            op: ComputeOp::Case,
            kind: Kind::Int,
            nullable: false,
            columns: vec![(0, 403)],
            slots: vec![1, 2, 3, 4]
        }
    );
    let read = spec.read.unwrap();
    assert!(matches!(&read.nodes[read.outputs[1]].op,ReadOp::Case{arms,..} if arms.len()==2));
    assert!(compile_catalog(&CatalogSnapshot::parse(V6).unwrap(), &sql, &args).is_err());
    let joined = format!(
        "SELECT c.Id,{code} AS Level FROM dbo.Customers c LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId WHERE c.Id IN (@n,@pivot,@n) ORDER BY c.Id,o.Id"
    );
    let spec = compile_catalog(&lab, &joined, &args)
        .unwrap()
        .catalog
        .unwrap();
    assert_eq!(spec.params.len(), 5);
    assert!(spec.dependencies.contains(&(1, 403)));
    assert!(spec.dependencies.contains(&(1, 402)));
    for bad in [
        joined.replace(" ELSE 2", ""),
        joined.replace(" ELSE 2", " ELSE c.Name"),
        joined.replace(" ELSE 2", " ELSE CASE WHEN c.Id=1 THEN 2 ELSE 3 END"),
        joined.replace("o.CustomerId WHERE", "o.CustomerId AND c.Id>0 WHERE"),
    ] {
        assert!(compile_catalog(&lab, &bad, &args).is_err(), "{bad}");
    }
}

#[test]
fn case_metadata_and_proof_are_stable_across_null_rebinds() {
    let lab = CatalogSnapshot::parse(V7).unwrap();
    for expr in [
        "WHEN Id=1 THEN @p WHEN Id=2 THEN 3 ELSE 0",
        "WHEN Id=1 THEN 0 WHEN Id=2 THEN 3 ELSE @p",
        "WHEN Id=@p THEN @p WHEN Id=2 THEN 3 ELSE 0",
    ] {
        let sql = format!("SELECT CASE {expr} END AS Band FROM dbo.Customers ORDER BY Id");
        let compile = |value| compile_catalog(&lab, &sql, &[("@p".into(), value)]).unwrap();
        let bound = compile(Some(5));
        let null = compile(None);
        assert_eq!(bound.sql, null.sql);
        assert!(bound.columns[0].nullable);
        assert_eq!(bound.columns, null.columns);
        let bound = bound.catalog.unwrap();
        let null = null.catalog.unwrap();
        assert_ne!(bound.params, null.params);
        assert_eq!(bound.outputs, null.outputs);
        assert_eq!(bound.read, null.read);
        for node in bound.read.unwrap().nodes {
            match node.op {
                ReadOp::Literal(_) => assert!(!node.nullable),
                ReadOp::Slot(_) => assert!(node.nullable),
                _ => {}
            }
        }
    }
    // A nullable condition cannot make the two non-null result arms nullable.
    let sql =
        "SELECT CASE WHEN Id=@p THEN 0 WHEN Id=2 THEN 3 ELSE 5 END AS Band FROM dbo.Customers";
    for value in [Some(5), None] {
        let plan = compile_catalog(&lab, sql, &[("@p".into(), value)]).unwrap();
        assert!(!plan.columns[0].nullable);
    }
}

#[test]
fn bounded_read_case_budget_and_kind_checks() {
    let lab = CatalogSnapshot::parse(V7).unwrap();
    for n in [4, 5] {
        let sql = format!(
            "SELECT CASE {} ELSE Id END AS Band FROM dbo.Orders",
            "WHEN Id=1 THEN 1 ".repeat(n)
        );
        assert_eq!(compile_catalog(&lab, &sql, &[]).is_ok(), n == 4);
    }
    let sql = "SELECT CASE WHEN Id=1 THEN 0 WHEN Id=2 THEN @v ELSE 2 END AS Band FROM dbo.Orders";
    let bad = BindValue::NVarChar {
        units: 50,
        value: Some("3".into()),
    };
    assert!(compile_catalog_typed(&lab, sql, &[("@v".into(), bad)]).is_err());
    for n in [20, 21] {
        let sql = format!(
            "SELECT CASE {} ELSE 9 END AS Band FROM dbo.Orders WHERE Id IN ({})",
            "WHEN Id=1 THEN 1 ".repeat(4),
            vec!["3"; n].join(",")
        );
        assert_eq!(compile_catalog(&lab, &sql, &[]).is_ok(), n == 20);
    }
}

fn prefix_bind(units: u16, value: Option<&str>) -> BindValue {
    BindValue::NVarChar {
        units,
        value: value.map(str::to_owned),
    }
}

#[test]
fn prefix_policy_preserves_whitespace_and_unicode_and_decodes_once_per_request() {
    let catalog = CatalogSnapshot::parse(V7).unwrap();
    let old = CatalogSnapshot::parse(V6).unwrap();
    let disabled = CatalogSnapshot::parse(&V7.replace(r#", prefix = "ordinal""#, "")).unwrap();
    let sql = r"SELECT Id,Name FROM dbo.Customers WHERE Name LIKE @p ESCAPE N'\' OR Name LIKE @p ESCAPE N'\' ORDER BY Id";
    for (pat, prefix) in [
        ("%", ""),
        ("Huế %", "Huế "),
        ("Hue\u{302}\u{301}%", "Hue\u{302}\u{301}"),
        (r"\%\_\[\\%", r"%_[\"),
        ("😀%", "😀"),
        ("' OR 1=1%", "' OR 1=1"),
    ] {
        let args = [("@p".to_owned(), prefix_bind(50, Some(pat)))];
        let plan = compile_catalog_typed(&catalog, sql, &args).unwrap();
        assert_eq!(plan.sql.matches("pg_catalog.starts_with(").count(), 2);
        assert!(!plan.sql.contains(pat));
        assert_eq!(
            plan.catalog.unwrap().params,
            [prefix_bind(50, Some(prefix))]
        );
        for db in [&old, &disabled] {
            assert!(compile_catalog_typed(db, sql, &args).is_err());
        }
    }
    let valid = format!("{}a%", "😀".repeat(24));
    let invalid = format!("{}%", "😀".repeat(25));
    assert!(
        compile_catalog_typed(
            &catalog,
            sql,
            &[("@p".into(), prefix_bind(50, Some(&valid)))]
        )
        .is_ok()
    );
    for pat in [
        "", "abc", "_abc%", "A%B%", "[a]%", "%%", r"\%", r"abc\", r"\a%", &invalid,
    ] {
        assert!(
            compile_catalog_typed(&catalog, sql, &[("@p".into(), prefix_bind(50, Some(pat)))])
                .is_err(),
            "{pat}"
        );
    }
    for bind in [
        prefix_bind(50, None),
        prefix_bind(51, Some("a%")),
        BindValue::Int(Some(1)),
    ] {
        assert!(compile_catalog_typed(&catalog, sql, &[("@p".into(), bind)]).is_err());
    }
    for bad in [
        sql.replace(r" ESCAPE N'\'", ""),
        sql.replace(r"N'\'", "N'/'"),
        sql.replace("LIKE", "NOT LIKE"),
        sql.replace("OR Name LIKE", "OR Name ="),
        sql.replace("OR Name LIKE @p ESCAPE N'\\'", "AND Name = @p"),
        sql.replace("LIKE @p", "LIKE 'abc%'"),
    ] {
        assert!(
            compile_catalog_typed(
                &catalog,
                &bad,
                &[("@p".into(), prefix_bind(50, Some("a%")))]
            )
            .is_err(),
            "{bad}"
        );
    }
}

#[test]
fn typed_join_pages_keep_hidden_dependencies_and_all_keys() {
    use posql_core::{PageDomain, Value};
    let catalog = CatalogSnapshot::parse(V7).unwrap();
    let sql = r"SELECT c.Id AS CustomerId,o.Id AS OrderId FROM dbo.Customers c LEFT JOIN dbo.Orders o ON o.CustomerId=c.Id WHERE c.Name IS NOT NULL AND c.Name LIKE @p ESCAPE N'\' ORDER BY c.Id,o.Id OFFSET @k ROWS FETCH NEXT @k ROWS ONLY";
    let args = [
        ("@k".into(), BindValue::Int(Some(2))),
        ("@p".into(), prefix_bind(50, Some(r"\%%"))),
    ];
    let plan = compile_catalog_typed(&catalog, sql, &args).unwrap();
    assert!(plan.sql.ends_with("ASC NULLS FIRST LIMIT $2 OFFSET $2"));
    let spec = plan.catalog.unwrap();
    assert!(spec.dependencies.contains(&(0, 102)));
    assert!(spec.read.unwrap().order.is_empty());
    assert_eq!(spec.page.unwrap().domain, PageDomain::Join);
    assert_eq!(
        spec.params,
        [prefix_bind(50, Some("%")), BindValue::Int(Some(2))]
    );
    for bad in [
        sql.replace("c.Id,o.Id", "c.Id"),
        sql.replace("c.Id,o.Id", "o.Id"),
        sql.replace("LEFT", "FULL"),
        sql.replace("c.Id,o.Id", "c.Id,c.Name,o.Id"),
    ] {
        assert!(compile_catalog_typed(&catalog, &bad, &args).is_err());
    }
    let sql = "SELECT l.OrderId,l.LineNo,l.ProductId FROM dbo.OrderLines l JOIN dbo.Products p ON p.Id=l.ProductId WHERE p.Price>=@price ORDER BY l.OrderId,l.LineNo,p.Id OFFSET 0 ROWS FETCH NEXT 9 ROWS ONLY";
    for scale in [2, 3] {
        let price = BindValue::new(
            Kind::Decimal {
                precision: 12,
                scale,
            },
            Value::Decimal(10),
        )
        .unwrap();
        let result = compile_catalog_typed(&catalog, sql, &[("@price".into(), price)]);
        assert_eq!(result.is_ok(), scale == 2);
        if let Ok(plan) = result {
            assert!(plan.sql.contains("$1::numeric(12,2)"));
            assert!(plan.catalog.unwrap().dependencies.contains(&(1, 306)));
        }
    }
}

#[test]
fn scalar_exists_is_the_only_new_tableless_form() {
    let lab = CatalogSnapshot::parse(V7).unwrap();
    let sql = "SELECT CASE WHEN EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId=@cid) THEN CAST(1 AS bit) ELSE CAST(0 AS bit) END";
    let args = [("@cid".into(), Some(4))];
    let plan = compile_catalog(&lab, sql, &args).unwrap();
    assert_eq!(plan.columns.len(), 1);
    let column = &plan.columns[0];
    assert_eq!(
        (&*column.name, column.kind, column.nullable),
        ("", Kind::Bit, false)
    );
    let spec = plan.catalog.unwrap();
    assert_eq!(spec.params, [1, 4, 1, 0].map(|n| BindValue::Int(Some(n))));
    assert_eq!(spec.dependencies, [(0, 402)]);
    assert_eq!(
        spec.outputs,
        [OutputOrigin::Computed {
            op: ComputeOp::Case,
            kind: Kind::Bit,
            nullable: false,
            columns: Vec::new(),
            slots: vec![1, 3, 4]
        }]
    );
    assert_eq!(spec.relation.unwrap().tables, [40]);
    assert!(plan.sql.contains(r#"EXISTS (SELECT $1::integer FROM ONLY "public"."orders" AS t0 WHERE (t0."customer_id" = $2::integer))"#));
    assert!(compile_catalog(&CatalogSnapshot::parse(V6).unwrap(), sql, &args).is_err());
    for bad in [
        sql.replace("SELECT 1", "SELECT 2"),
        sql.replace("SELECT 1", "SELECT DISTINCT 1"),
        sql.replace("SELECT 1", "SELECT TOP(1) 1"),
        sql.replace("EXISTS", "NOT EXISTS"),
        sql.replace("dbo.Orders", "dbo.Other"),
        sql.replace("@cid)", "@cid ORDER BY o.Id)"),
        sql.replace("CAST(1 AS bit)", "CAST(0 AS bit)"),
        sql.replace("CAST(0 AS bit)", "CAST(0 AS int)"),
        sql.replace("CAST(0 AS bit)", "CAST(@cid AS bit)"),
        format!("{sql} FROM dbo.Customers"),
        format!("{sql} WHERE 1=1"),
        format!("{sql} ORDER BY 1"),
        format!("{sql},1"),
        sql.replace("SELECT CASE", "SELECT DISTINCT CASE"),
        sql.replace("SELECT CASE", "SELECT TOP(1) CASE"),
    ] {
        assert!(compile_catalog(&lab, &bad, &args).is_err(), "{bad}");
    }
    assert!(compile_catalog(&lab, "SELECT CAST(1 AS bit)", &[]).is_err());
}

#[test]
fn unordered_single_requires_the_entire_primary_key_as_mandatory_equalities() {
    let lab = CatalogSnapshot::parse(V7).unwrap();
    let sql = "SELECT TOP(2) l.OrderId,l.LineNo FROM dbo.OrderLines l WHERE @line=l.LineNo AND (l.OrderId=@id)";
    let args = [("@id".into(), Some(101)), ("@line".into(), Some(1))];
    let plan = compile_catalog(&lab, sql, &args).unwrap();
    assert!(!plan.sql.contains("ORDER BY"));
    assert!(plan.sql.ends_with("LIMIT $1"));
    let spec = plan.catalog.unwrap();
    assert_eq!(spec.params, [2, 1, 101].map(|n| BindValue::Int(Some(n))));
    assert_eq!(
        spec.page.unwrap().domain,
        posql_core::PageDomain::UniqueLookup
    );
    for bad in [
        sql.replace(" AND ", " OR "),
        sql.replace(" AND ", " AND NOT "),
        sql.replace("@line=l.LineNo", "l.LineNo>=@line"),
        sql.replace("l.OrderId=@id", "l.OrderId IN (@id)"),
        sql.replace("l.OrderId=@id", "l.OrderId+0=@id"),
        sql.replace("TOP(2)", "TOP(1)"),
        sql.replace("TOP(2)", "TOP(3)"),
        sql.replace("TOP(2)", "TOP(@line)"),
        sql.replace("TOP(2)", "TOP(2) WITH TIES"),
        format!("{sql} AND l.LineNo=@line"),
    ] {
        assert!(compile_catalog(&lab, &bad, &args).is_err(), "{bad}");
    }
    assert!(
        compile_catalog(
            &lab,
            sql,
            &[("@id".into(), None), ("@line".into(), Some(1))]
        )
        .is_err()
    );
    for bad in [
        "SELECT TOP(2) OrderId FROM dbo.OrderLines WHERE OrderId=101",
        "SELECT TOP(2) Id FROM dbo.Orders WHERE CustomerId=1",
        "SELECT TOP(2) c.Id FROM dbo.Customers c JOIN dbo.Orders o ON c.Id=o.CustomerId WHERE c.Id=1",
        "SELECT TOP(2) Id FROM dbo.Customers",
        "SELECT TOP(2) Id FROM dbo.Customers WHERE Id=1 OR Id=1",
        "SELECT TOP(2) Id FROM dbo.Customers WHERE Id=1 ORDER BY RegionId",
    ] {
        assert!(compile_catalog(&lab, bad, &[]).is_err(), "{bad}");
    }
}

#[test]
fn grouped_join_pages_only_after_having_and_all_group_keys() {
    use posql_core::{PageBounds, PageDomain};
    let lab = CatalogSnapshot::parse(V7).unwrap();
    let sql = "SELECT o.CustomerId,COUNT(*) AS Lines FROM dbo.Orders o INNER JOIN dbo.OrderLines l ON l.OrderId=o.Id GROUP BY o.CustomerId HAVING COUNT(*)>=@n ORDER BY o.CustomerId OFFSET @p ROWS FETCH NEXT @p ROWS ONLY";
    let args = [("@p".into(), Some(2)), ("@n".into(), Some(1))];
    let plan = compile_catalog(&lab, sql, &args).unwrap();
    let spec = plan.catalog.unwrap();
    assert_eq!(
        spec.params,
        [BindValue::Int(Some(1)), BindValue::Int(Some(2))]
    );
    let read = spec.read.unwrap();
    assert_eq!(read.groups, [(0, 402)]);
    assert!(read.having.is_some());
    let page = spec.page.unwrap();
    assert_eq!(page.domain, PageDomain::JoinedGroup);
    assert_eq!(page.bounds, PageBounds::OffsetFetch { skip: 2, take: 2 });
    assert!(plan.sql.ends_with(r#" GROUP BY t0."customer_id" HAVING (count(*)::integer >= $1::integer) ORDER BY t0."customer_id" ASC LIMIT $2 OFFSET $2"#));
    assert_eq!(plan.sql.matches(" LIMIT ").count(), 1);
    assert!(compile_catalog(&CatalogSnapshot::parse(V6).unwrap(), sql, &args).is_err());
    let extra = sql.replace("GROUP BY o.CustomerId", "GROUP BY o.CustomerId, l.LineNo");
    let full = extra.replace("ORDER BY o.CustomerId", "ORDER BY l.LineNo,o.CustomerId");
    let plan = compile_catalog(&lab, &full, &args).unwrap();
    let spec = plan.catalog.unwrap();
    assert_eq!(spec.read.unwrap().groups, [(0, 402), (1, 502)]);
    assert!(spec.dependencies.contains(&(1, 502)));
    for bad in [
        extra,
        sql.replace("ORDER BY o.CustomerId", "ORDER BY Lines"),
        sql.replace("ORDER BY o.CustomerId", "ORDER BY o.Id"),
        sql.replace(" ORDER BY o.CustomerId", ""),
        sql.replace("GROUP BY o.CustomerId", "GROUP BY o.Id"),
        sql.replace(
            "GROUP BY o.CustomerId",
            "GROUP BY o.CustomerId,o.CustomerId",
        ),
        sql.replace("COUNT(*)>=", "SUM(l.LineNo)>="),
        sql.replace("COUNT(*) AS", "SUM(l.LineNo) AS"),
        sql.replace(" INNER ", " FULL "),
        sql.replace("FETCH NEXT @p", "FETCH NEXT 0"),
        sql.replace("OFFSET @p", "OFFSET -1"),
    ] {
        assert!(compile_catalog(&lab, &bad, &args).is_err(), "{bad}");
    }
}

#[test]
fn count_conditional_ignores_the_null_extension_and_keeps_a_typed_slot() {
    let lab = CatalogSnapshot::parse(V7).unwrap();
    let sql = "SELECT c.Id AS CustomerId,COUNT(CASE WHEN o.Id IS NOT NULL THEN 1 END) AS Orders FROM dbo.Customers c LEFT JOIN dbo.Orders o ON o.CustomerId=c.Id WHERE c.Id<=@n GROUP BY c.Id ORDER BY c.Id";
    let args = [("@n".into(), Some(9))];
    let plan = compile_catalog(&lab, sql, &args).unwrap();
    let spec = plan.catalog.unwrap();
    assert!(
        plan.sql.contains(
            r#"count(CASE WHEN t1."order_id" IS NOT NULL THEN $1::integer END)::integer"#
        )
    );
    assert!(plan.columns[1].nullable);
    assert_eq!(
        spec.outputs[1],
        OutputOrigin::Computed {
            op: ComputeOp::Count,
            kind: Kind::Int,
            nullable: true,
            columns: vec![(1, 401)],
            slots: vec![1]
        }
    );
    assert_eq!(
        spec.params,
        [BindValue::Int(Some(1)), BindValue::Int(Some(9))]
    );
    assert!(spec.dependencies.contains(&(1, 401)));
    assert!(compile_catalog(&CatalogSnapshot::parse(V6).unwrap(), sql, &args).is_err());
    for bad in [
        sql.replace("1 END", "1 ELSE 0 END"),
        sql.replace("THEN 1", "THEN 2"),
        sql.replace("THEN 1", "THEN @n"),
        sql.replace("IS NOT NULL", "IS NULL"),
        sql.replace("IS NOT NULL", "IS NOT NULL AND c.Id=1"),
        sql.replace("WHEN o.Id", "WHEN c.Name"),
        sql.replace("COUNT(", "COUNT(DISTINCT "),
        sql.replace(" GROUP BY c.Id ORDER BY c.Id", ""),
    ] {
        assert!(compile_catalog(&lab, &bad, &args).is_err(), "{bad}");
    }
}

#[test]
fn read_budgets_cover_all_nodes_before_and_after_lowering() {
    let lab = CatalogSnapshot::parse(V7).unwrap();
    let args = [("@k".into(), Some(1))];
    // 31 comparisons + 30 operators + 5 projected nodes = 128.
    let sql = format!(
        "SELECT Id,Id AS c2,Id AS c3,Id AS c4,Id AS c5 FROM dbo.Orders WHERE 0=1 OR {}",
        ["Id=@k AND Id=@k AND Id=@k"; 10].join(" OR ")
    );
    let spec = compile_catalog(&lab, &sql, &args).unwrap().catalog.unwrap();
    assert_eq!(spec.params.len(), 3);
    assert_eq!(spec.read.unwrap().nodes.len(), 128);
    assert!(compile_catalog(&lab, &format!("{sql} ORDER BY Id"), &args).is_err());
    for n in [15, 16] {
        let sql = format!(
            "SELECT Id FROM dbo.Orders WHERE 0=1{}",
            " AND Id=@k".repeat(n - 1)
        );
        assert_eq!(compile_catalog(&lab, &sql, &args).is_ok(), n == 15);
    }
    let list = |n| vec!["1"; n].join(",");
    for n in [32, 33] {
        let sql = format!(
            "SELECT Id FROM dbo.Orders WHERE Id IN ({}) OR Id IN ({})",
            list(20),
            list(n - 20)
        );
        assert_eq!(compile_catalog(&lab, &sql, &[]).is_ok(), n == 32);
        let fields = (1..=n)
            .map(|i| format!("Id AS col{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!("SELECT {fields} FROM dbo.Orders WHERE 0=1");
        assert_eq!(compile_catalog(&lab, &sql, &[]).is_ok(), n == 32);
    }
    let base = "SELECT Id FROM dbo.Orders WHERE 0=1";
    for n in [8192, 8193] {
        let sql = format!("{base:width$}", width = n);
        assert_eq!(compile_catalog(&lab, &sql, &[]).is_ok(), n == 8192);
    }
    for n in [256, 257] {
        let sql = format!("{base}{}", ";".repeat(n - 10));
        assert_eq!(compile_catalog(&lab, &sql, &[]).is_ok(), n == 256);
    }
    for n in [16, 17] {
        let old_form = format!("SELECT Id FROM dbo.Orders WHERE Id NOT IN ({})", list(n));
        assert_eq!(compile_catalog(&lab, &old_form, &[]).is_ok(), n == 16);
        for expr in ["NOT (Id IN (items))", "NOT (Id IN (items) OR Id=1)"] {
            let sql = format!(
                "SELECT Id FROM dbo.Orders WHERE 0=1 OR {}",
                expr.replace("items", &list(n))
            );
            assert_eq!(compile_catalog(&lab, &sql, &[]).is_ok(), n == 16, "{sql}");
        }
    }
}

#[test]
fn bounded_join_depth_and_order_keys_are_independent() {
    let lab = CatalogSnapshot::parse(V7).unwrap();
    let query = |n| {
        let mut sql = "SELECT x0.Id FROM dbo.Orders x0".to_owned();
        for i in 1..n {
            sql.push_str(&format!(
                " JOIN dbo.Orders x{i} ON x{}.PreviousOrderId=x{i}.Id",
                i - 1
            ));
        }
        format!("{sql} WHERE 0=1")
    };
    assert!(compile_catalog(&lab, &query(6), &[]).is_ok());
    assert!(compile_catalog(&lab, &query(7), &[]).is_err());
    let terms = (0..5)
        .flat_map(|i| [format!("x{i}.Id"), format!("x{i}.CustomerId")])
        .collect::<Vec<_>>();
    for n in [8, 9] {
        let sql = format!("{} ORDER BY {}", query(5), terms[..n].join(","));
        assert_eq!(compile_catalog(&lab, &sql, &[]).is_ok(), n == 8);
    }
}

#[test]
fn renamed_catalog_recombines_operators_without_fixed_names_or_ordinals() {
    let renamed = V7
        .replace(r#"["dbo", "Customers"]"#, r#"["front", "Members"]"#)
        .replace(r#"["dbo", "Orders"]"#, r#"["front", "Reservations"]"#)
        .replace(
            r#"["public", "orders"]"#,
            r#"["Tenant.Example", "Room \"records\""]"#,
        )
        .replace(
            r#"["public", "customers"]"#,
            r#"["Tenant.Example", "people"]"#,
        )
        .replace("name = \"Name\"", "name = \"Nickname\"")
        .replace("name = \"CustomerId\"", "name = \"MemberNo\"")
        .replace("customer_name", "nick")
        .replace("customer_id", "account_key")
        .replace("101", "8101")
        .replace("102", "8102")
        .replace("402", "8402");
    let lab = CatalogSnapshot::parse(&renamed).unwrap();
    let sql = r"SELECT r.Id,CASE WHEN r.PreviousOrderId IS NULL THEN 0 WHEN m.Id<@p THEN 1 ELSE 2 END AS TierCode
        FROM front.Reservations r JOIN front.Members m ON m.Id=r.MemberNo
        WHERE m.Nickname LIKE @prefix ESCAPE N'\' AND m.Id IN (@p, @other, @p)
        ORDER BY r.Id";
    let args = [
        ("@other".into(), BindValue::Int(Some(9))),
        ("@prefix".into(), prefix_bind(50, Some("Huế%"))),
        ("@p".into(), BindValue::Int(Some(9))),
    ];
    let plan = compile_catalog_typed(&lab, sql, &args).unwrap();
    let spec = plan.catalog.unwrap();
    assert_eq!(
        spec.params,
        [
            BindValue::Int(Some(0)),
            BindValue::Int(Some(9)),
            BindValue::Int(Some(1)),
            BindValue::Int(Some(2)),
            prefix_bind(50, Some("Huế")),
            BindValue::Int(Some(9))
        ]
    );
    assert_eq!(spec.relation.unwrap().tables, [40, 10]);
    for key in [(0, 8402), (1, 8101), (1, 8102)] {
        assert!(spec.dependencies.contains(&key));
    }
    assert!(plan.sql.contains(r#""Tenant.Example"."Room ""records""""#));
    assert!(plan.sql.contains(r#"t1."nick""#));
    for logical in ["Members", "Reservations", "TierCode", "@prefix", "Huế"] {
        assert!(!plan.sql.contains(logical));
    }
    for wrong in [
        sql.replace("m.Id=r.MemberNo", "m.Id=r.Id"),
        sql.replace("Nickname", "Name"),
        sql.replace("m.Id IN", "m.Nickname IN"),
    ] {
        assert!(
            compile_catalog_typed(&lab, &wrong, &args).is_err(),
            "{wrong}"
        );
    }
}
