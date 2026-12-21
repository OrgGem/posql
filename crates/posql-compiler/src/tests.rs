use super::*;

#[test]
fn literal_and_label() {
    let plan = compile("SELECT 1 AS [Value];", &[]).unwrap();
    assert_eq!(plan.sql, "SELECT 1 AS \"Value\"");
    assert_eq!(plan.columns[0].name, "Value");
    assert!(!plan.reads_customers);
    assert_eq!(plan.mapping_version, posql_core::MAPPING_VERSION);
    assert_eq!(plan.columns[0].kind, Kind::Int);
    assert!(!plan.columns[0].nullable);
    assert_eq!(compile("SELECT 1", &[]).unwrap().columns[0].name, "");
}

#[test]
fn only_quoted_aliases_cross_the_boundary() {
    let plan = compile("SELECT 1 AS [Năm \"2026\"]", &[]).unwrap();
    assert_eq!(plan.sql, "SELECT 1 AS \"Năm \"\"2026\"\"\"");
    assert_eq!(plan.columns[0].name, "Năm \"2026\"");
}

#[test]
fn rpc_filters_null_and_returns_logical_schema() {
    let sql = "SELECT TOP (2) [Id], [Name] FROM [dbo].[Customers]
               WHERE [Id] > @minId ORDER BY [Id] ASC;";
    let plan = compile(sql, &[("@minId".into(), None)]).unwrap();
    assert_eq!(
        plan.sql,
        "SELECT customer_id AS \"Id\", customer_name AS \"Name\" FROM ONLY public.customers WHERE customer_id > $1::integer ORDER BY customer_id ASC NULLS FIRST LIMIT 2"
    );
    assert_eq!(plan.params, vec![None]);
    assert_eq!(plan.columns[1].kind, Kind::NVarChar);
    assert!(plan.columns[1].nullable);
    assert!(compile(sql, &[]).is_err());
}

#[test]
fn reuse_bind_positions_by_name_and_preserve_input_order() {
    let params = [("@q".into(), Some(1)), ("@p".into(), Some(7))];
    let plan = compile("SELECT @p + @P AS Total, @q AS [Other]", &params).unwrap();
    assert_eq!(plan.params, vec![Some(7), Some(1)]);
    assert_eq!(
        plan.sql,
        "SELECT $1::integer + $1::integer AS \"Total\", $2::integer AS \"Other\""
    );
    assert!(plan.columns[0].nullable);
    assert!(compile("SELECT @p", &[("@p".into(), None), ("@P".into(), Some(7))]).is_err());
}

#[test]
fn explicit_null_precedence_and_top_tie_breaker() {
    let plan = compile(
        "SELECT TOP 1 [Id] FROM dbo.Customers ORDER BY SortKey ASC, Id DESC",
        &[],
    )
    .unwrap();
    assert!(
        plan.sql
            .ends_with("ORDER BY sort_key ASC NULLS FIRST, customer_id DESC NULLS LAST LIMIT 1")
    );
}

#[test]
fn empty_result_predicate() {
    let plan = compile(
        "SELECT Id, Name FROM dbo.Customers WHERE 1 = 0 ORDER BY Id",
        &[],
    )
    .unwrap();
    assert!(plan.sql.contains("WHERE 1 = 0"));
    assert_eq!(plan.columns.len(), 2);
}

#[test]
fn reject_unsupported_before_execution() {
    for sql in [
        "SELECT [Id] FROM dbo.Customers WITH (NOLOCK)",
        "SELECT Id INTO dbo.Copy FROM dbo.Customers",
        "SELECT LEN(Name) FROM dbo.Customers",
        "SELECT 1; DELETE FROM dbo.Customers",
        "SELECT COUNT(*) FROM dbo.Customers",
        "SELECT ISNULL(CAST(NULL AS varchar(3)), 'abcdef')",
        "SELECT * FROM dbo.Customers",
        "SELECT DISTINCT Id FROM dbo.Customers",
        "SELECT Id FROM dbo.Customers GROUP BY Id",
        "SELECT Id FROM dbo.Customers WHERE Name=1",
        "SELECT Id FROM dbo.Customers WHERE Id IN (1,2)",
        "SELECT Id FROM dbo.Customers ORDER BY Name",
        "SELECT TOP 1 Name FROM dbo.Customers ORDER BY SortKey",
        "SELECT TOP 10 PERCENT Id FROM dbo.Customers ORDER BY Id",
        "SELECT TOP 10 WITH TIES Id FROM dbo.Customers ORDER BY Id",
        "SELECT Name AS Id FROM dbo.Customers ORDER BY Id",
        "SELECT Name AS customer_id FROM dbo.Customers ORDER BY Id",
        "SELECT 1 UNION SELECT 2",
        "SELECT Id FROM public.customers",
        "SELECT customer_name FROM dbo.Customers",
        "SELECT Id FROM dbo.Orders",
        "SELECT Id FROM Sales.dbo.Customers",
        "SELECT Id FROM dbo.Customers WHERE Unmapped = 0",
        "SELECT Id FROM dbo.Customers ORDER BY Unmapped",
        "SELECT TOP (1000) Id, Name FROM dbo.Customers",
        "SELECT TOP (1000) Id FROM dbo.Customers ORDER BY SortKey",
        "SELECT Id FROM dbo.Customers ORDER BY Id OFFSET 1 ROWS",
        "SELECT Id FROM dbo.Customers JOIN dbo.Other ON 1=1",
        "SELECT Name",
        "SELECT @p AS Total",
        "SELECT @@VERSION",
        "SELECT 2147483648 AS Big",
        "SELECT 1 FOR XML AUTO",
        "WITH c AS (SELECT 1) SELECT 2",
        "DELETE FROM dbo.Customers",
    ] {
        assert!(compile(sql, &[]).is_err(), "{sql}");
    }
}

#[test]
fn workload_read_preserves_explicit_and_unbounded_shapes() {
    // Only a TOP in the input may introduce a LIMIT. Runtime budgets belong to C.
    let all = compile("SELECT Id, Name FROM dbo.Customers ORDER BY Id", &[]).unwrap();
    let page = compile(
        "SELECT TOP (1000) [Id], [Name] FROM [dbo].[Customers] ORDER BY [Id]",
        &[],
    )
    .unwrap();
    assert_eq!(
        all.sql,
        "SELECT customer_id AS \"Id\", customer_name AS \"Name\" FROM ONLY public.customers ORDER BY customer_id ASC NULLS FIRST"
    );
    assert_eq!(page.sql, format!("{} LIMIT 1000", all.sql));
    assert_eq!(all.columns, page.columns);
    for plan in [all, page] {
        assert_eq!(plan.mapping_version, "customers-v1");
        assert!(plan.reads_customers);
        assert!(plan.params.is_empty());
    }
}

#[test]
fn mapping_applies_even_to_nonprojected_fields() {
    let plan = compile(
        "SELECT 1 AS [Value] FROM dbo.Customers WHERE SortKey > @p ORDER BY Id",
        &[("@p".into(), Some(0))],
    )
    .unwrap();
    assert!(plan.reads_customers);
    assert_eq!(plan.mapping_version, "customers-v1");
    assert_eq!(
        plan.sql,
        "SELECT 1 AS \"Value\" FROM ONLY public.customers WHERE sort_key > $1::integer ORDER BY customer_id ASC NULLS FIRST"
    );
}

#[test]
fn wide_request_limits_are_checked_before_execution() {
    let padded = format!("SELECT 1 AS [Value] /*{}*/", "x".repeat(5000));
    assert_eq!(compile(&padded, &[]), compile("SELECT 1 AS [Value]", &[]));
    let columns = |n| format!("SELECT {}", vec!["1"; n].join(", "));
    assert_eq!(compile(&columns(32), &[]).unwrap().columns.len(), 32);
    assert!(compile(&columns(33), &[]).is_err());
    assert!(compile(&format!("SELECT 1 AS [{}]", "a".repeat(64)), &[]).is_err());
    assert!(compile(&format!("SELECT 1 /*{}*/", "x".repeat(8192)), &[]).is_err());
}

#[test]
fn customer_range_binds_in_expression_order_even_for_nulls() {
    let query = "SELECT Id, Name FROM dbo.Customers WHERE @lo <= Id AND Id < @hi ORDER BY Id";
    for (lo, hi) in [
        (Some(1), Some(3)),
        (Some(i32::MIN), Some(i32::MAX)),
        (Some(1), None),
        (None, Some(3)),
    ] {
        let plan = compile(query, &[("@hi".into(), hi), ("@lo".into(), lo)]).unwrap();
        assert_eq!(plan.params, [lo, hi]);
        assert_eq!(
            plan.sql,
            "SELECT customer_id AS \"Id\", customer_name AS \"Name\" FROM ONLY public.customers WHERE $1::integer <= customer_id AND customer_id < $2::integer ORDER BY customer_id ASC NULLS FIRST"
        );
        assert_eq!(plan.mapping_version, "customers-v1");
        assert!(plan.reads_customers);
        assert_eq!(plan.columns[0].kind, Kind::Int);
        assert!(!plan.columns[0].nullable);
        assert_eq!(plan.columns[1].kind, Kind::NVarChar);
        assert!(plan.columns[1].nullable);
    }
    assert!(compile(query, &[("@lo".into(), Some(1))]).is_err());
}

#[test]
fn nullable_sort_key_only_filters_when_requested() {
    for test in ["IS NULL", "IS NOT NULL"] {
        let standalone = format!("SELECT Id FROM dbo.Customers WHERE SortKey {test} ORDER BY Id");
        let plan = compile(&standalone, &[]).unwrap();
        assert_eq!(
            plan.sql,
            format!(
                "SELECT customer_id AS \"Id\" FROM ONLY public.customers WHERE sort_key {test} ORDER BY customer_id ASC NULLS FIRST"
            )
        );
        // Comments and brackets must not change binding or create extra predicates.
        let nested = format!(
            "SELECT [Id] FROM [dbo].[Customers] WHERE
            (@p <= [Id] /* AND Name = @ignored */ AnD [Id] <= @P)
             AND ([SortKey] {test}) -- OR extra\n ORDER BY Id"
        );
        let plan = compile(&nested, &[("@p".into(), Some(2))]).unwrap();
        assert_eq!(plan.params, [Some(2)]);
        let flat = format!(
            "SELECT Id FROM dbo.Customers WHERE @p <= Id AND Id <= @p AND SortKey {test} ORDER BY Id"
        );
        assert_eq!(compile(&flat, &[("@p".into(), Some(2))]).unwrap(), plan);
        assert_eq!(
            plan.sql,
            format!(
                "SELECT customer_id AS \"Id\" FROM ONLY public.customers WHERE $1::integer <= customer_id AND customer_id <= $1::integer AND sort_key {test} ORDER BY customer_id ASC NULLS FIRST"
            )
        );
    }
}

#[test]
fn invalid_range_member_rejects_whole_query() {
    for predicate in [
        "Id > 1 OR SortKey IS NULL",
        "Id > 1 AND (SortKey IS NULL OR Id < 3)",
        "Id > 1 AND NOT (SortKey IS NULL)",
        "Id > 1 AND LEN(Name) > 2",
        "Id > 1 AND Name = 1",
        "Id > 1 AND Name IS NOT NULL",
        "Id > 1 AND [sort_key] IS NULL",
        "Id > 1 AND [SortKey IS NULL]",
        "Id > 1 AND Id < @missing",
        "Id > 1 AND SortKey = NULL",
        "Id > 1 AND SortKey IS NULL; SELECT 2",
        "SortKey IS NULL AND Id IN (SELECT Id FROM dbo.Customers)",
        "(1 = 0) AND [Unmapped] = 1",
    ] {
        let query = format!("SELECT Id FROM dbo.Customers WHERE {predicate}");
        assert!(compile(&query, &[]).is_err(), "{predicate}");
    }
    assert!(compile("SELECT 1 WHERE SortKey IS NULL", &[]).is_err());
}
