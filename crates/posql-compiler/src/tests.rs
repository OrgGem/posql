use super::*;

const CUSTOMERS: &str = "SELECT [Id], [Name] FROM dbo.Customers ORDER BY [Id]";
const CUSTOMERS_SQL: &str =
    "SELECT customer_id AS \"Id\", customer_name AS \"Name\" FROM ONLY public.customers";
const RANGE: &str = "SELECT Id, Name FROM dbo.Customers WHERE @lo <= Id AND Id < @hi ORDER BY Id";

#[test]
fn literal_and_label() {
    let plan = compile("SELECT 1 AS [Value];", &[]).unwrap();
    assert_eq!(plan.sql, "SELECT 1 AS \"Value\"");
    assert_eq!(plan.columns[0].name, "Value");
    assert_eq!(plan.source, Source::NoTable);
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
fn alias_escaping_preserves_consecutive_and_trailing_quotes() {
    for alias in ["\"", "\"\"", "\"Đà\"Nẵng\"\"", "a\"\"\"b", &"\"".repeat(63)] {
        let plan = compile(&format!("SELECT 1 AS [{alias}]"), &[]).unwrap();
        assert_eq!(plan.columns[0].name, alias);
        assert_eq!(
            plan.sql,
            format!("SELECT 1 AS \"{}\"", alias.replace('"', "\"\""))
        );
    }
}

#[test]
fn rpc_filters_null_and_returns_logical_schema() {
    let sql = "SELECT TOP (2) [Id], [Name] FROM [dbo].[Customers]
               WHERE [Id] > @minId ORDER BY [Id] ASC;";
    let plan = compile(sql, &[("@minId".into(), None)]).unwrap();
    assert_eq!(
        plan.sql,
        "SELECT customer_id AS \"Id\", customer_name AS \"Name\" FROM ONLY public.customers WHERE customer_id > $1::integer ORDER BY customer_id ASC LIMIT 2"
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
            .ends_with("ORDER BY sort_key ASC NULLS FIRST, customer_id DESC LIMIT 1")
    );
}

#[test]
fn null_order_is_per_key_and_never_rewrites_aliases() {
    for (order, expected) in [
        ("", ""),
        (" ORDER BY Id", " ORDER BY customer_id ASC"),
        (" ORDER BY [id] DESC", " ORDER BY customer_id DESC"),
        (" ORDER BY SortKey", " ORDER BY sort_key ASC NULLS FIRST"),
        (
            " ORDER BY SortKey DESC",
            " ORDER BY sort_key DESC NULLS LAST",
        ),
        (
            " ORDER BY Id DESC, SortKey ASC",
            " ORDER BY customer_id DESC, sort_key ASC NULLS FIRST",
        ),
        (
            " ORDER BY SortKey DESC, Id ASC",
            " ORDER BY sort_key DESC NULLS LAST, customer_id ASC",
        ),
    ] {
        let sql = format!(
            "SELECT Id AS [NULLS FIRST], SortKey AS [NULLS LAST] FROM dbo.Customers \
             WHERE SortKey IS NOT NULL{order}"
        );
        let plan = compile(&sql, &[]).unwrap();
        assert_eq!(
            plan.sql,
            format!(
                "SELECT customer_id AS \"NULLS FIRST\", sort_key AS \"NULLS LAST\" \
                 FROM ONLY public.customers WHERE sort_key IS NOT NULL{expected} LIMIT 1001"
            )
        );
        assert_eq!(plan.source, Source::Customers);
        assert_eq!(plan.mapping_version, posql_core::MAPPING_VERSION);
        assert!(plan.params.is_empty());
        assert_eq!(plan.columns.len(), 2);
        for (column, (name, nullable)) in plan
            .columns
            .iter()
            .zip([("NULLS FIRST", false), ("NULLS LAST", true)])
        {
            assert_eq!(column.name, name);
            assert_eq!(column.kind, Kind::Int);
            assert_eq!(column.nullable, nullable);
        }
        for profile in [SqlProfile::CustomersV1, SqlProfile::SalesV2] {
            assert_eq!(
                classify(profile, false, &sql, &[]),
                Ok(Command::Query(plan.clone()))
            );
        }
    }
}

#[test]
fn neither_profile_accepts_unsupported_order_terms() {
    for term in [
        "Id ASC NULLS FIRST",
        "Id DESC NULLS LAST",
        "SortKey NULLS FIRST",
        "SortKey DESC NULLS LAST",
        "Id, [ID] DESC",
        "SortKey, sortkey",
        "Name",
        "Id + 1",
    ] {
        let sql = format!("SELECT Id FROM dbo.Customers ORDER BY {term}");
        for profile in [SqlProfile::CustomersV1, SqlProfile::SalesV2] {
            assert!(
                classify(profile, false, &sql, &[]).is_err(),
                "{profile:?} accepted {sql}"
            );
        }
    }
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
fn mapping_applies_even_to_nonprojected_fields() {
    let plan = compile(
        "SELECT 1 AS [Value] FROM dbo.Customers WHERE SortKey > @p ORDER BY Id",
        &[("@p".into(), Some(0))],
    )
    .unwrap();
    assert_eq!(plan.source, Source::Customers);
    assert_eq!(plan.mapping_version, "customers-v1");
    assert_eq!(
        plan.sql,
        "SELECT 1 AS \"Value\" FROM ONLY public.customers WHERE sort_key > $1::integer ORDER BY customer_id ASC LIMIT 1001"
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
    // Five prefix tokens, 63 comparisons and 62 ANDs reach exactly 256.
    let flat = format!(
        "SELECT 1 AS [Value] WHERE {}",
        vec!["1 = 1"; 63].join(" AND ")
    );
    assert!(compile(&flat, &[]).is_ok());
    assert_eq!(compile(&format!("{flat};"), &[]), Err(UNSUPPORTED));
}

#[test]
fn customer_range_binds_in_expression_order_even_for_nulls() {
    for (lo, hi) in [
        (Some(1), Some(3)),
        (Some(i32::MIN), Some(i32::MAX)),
        (Some(1), None),
        (None, Some(3)),
    ] {
        let plan = compile(RANGE, &[("@hi".into(), hi), ("@lo".into(), lo)]).unwrap();
        assert_eq!(plan.params, [lo, hi]);
        assert_eq!(
            plan.sql,
            format!("{CUSTOMERS_SQL} WHERE $1::integer <= customer_id AND customer_id < $2::integer ORDER BY customer_id ASC LIMIT 1001")
        );
        assert_eq!(plan.mapping_version, "customers-v1");
        assert_eq!(plan.source, Source::Customers);
        assert_eq!(plan.columns[0].kind, Kind::Int);
        assert!(!plan.columns[0].nullable);
        assert_eq!(plan.columns[1].kind, Kind::NVarChar);
        assert!(plan.columns[1].nullable);
    }
    assert!(compile(RANGE, &[("@lo".into(), Some(1))]).is_err());
}

#[test]
fn nullable_sort_key_only_filters_when_requested() {
    for test in ["IS NULL", "IS NOT NULL"] {
        let standalone = format!("SELECT Id FROM dbo.Customers WHERE SortKey {test} ORDER BY Id");
        let plan = compile(&standalone, &[]).unwrap();
        assert_eq!(
            plan.sql,
            format!(
                "SELECT customer_id AS \"Id\" FROM ONLY public.customers WHERE sort_key {test} ORDER BY customer_id ASC LIMIT 1001"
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
                "SELECT customer_id AS \"Id\" FROM ONLY public.customers WHERE $1::integer <= customer_id AND customer_id <= $1::integer AND sort_key {test} ORDER BY customer_id ASC LIMIT 1001"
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

// Check the SQLBatch/RPC adapter as well as the original Customers API.
fn expect_customers(
    sql: &str,
    inputs: &[(String, Option<i32>)],
    tail: &str,
    params: &[Option<i32>],
) {
    let expected = QueryPlan {
        mapping_version: "customers-v1",
        source: Source::Customers,
        sql: format!("{CUSTOMERS_SQL} {tail}"),
        params: params.to_vec(),
        columns: vec![
            Column {
                name: "Id".into(),
                kind: Kind::Int,
                nullable: false,
            },
            Column {
                name: "Name".into(),
                kind: Kind::NVarChar,
                nullable: true,
            },
        ],
    };
    assert_eq!(compile(sql, inputs).unwrap(), expected, "{sql}");
    for profile in [SqlProfile::CustomersV1, SqlProfile::SalesV2] {
        assert_eq!(
            classify(profile, !inputs.is_empty(), sql, inputs),
            Ok(Command::Query(expected.clone())),
            "{profile:?} {sql}"
        );
    }
}

#[test]
fn missing_top_preserves_order_and_reads_one_extra_row() {
    for (sql, tail) in [
        ("SELECT Id, Name FROM dbo.Customers", "LIMIT 1001"),
        (CUSTOMERS, "ORDER BY customer_id ASC LIMIT 1001"),
        (
            "SELECT Id, Name FROM dbo.Customers ORDER BY SortKey",
            "ORDER BY sort_key ASC NULLS FIRST LIMIT 1001",
        ),
    ] {
        expect_customers(sql, &[], tail, &[]);
    }
    for lo in [Some(7), None] {
        expect_customers(
            "SELECT Id, Name FROM dbo.Customers WHERE Id > @lo ORDER BY SortKey DESC, Id",
            &[("@lo".into(), lo)],
            "WHERE customer_id > $1::integer ORDER BY sort_key DESC NULLS LAST, customer_id ASC LIMIT 1001",
            &[lo],
        );
    }

    let ids = compile("SELECT [Id] FROM dbo.Customers ORDER BY [Id]", &[]).unwrap();
    assert_eq!(
        ids.sql,
        "SELECT customer_id AS \"Id\" FROM ONLY public.customers ORDER BY customer_id ASC LIMIT 1001"
    );
    assert_eq!(ids.columns, compile(CUSTOMERS, &[]).unwrap().columns[..1]);
    assert_eq!(ids.source, Source::Customers);

    let alias = compile("SELECT Id AS [\"LIMIT 1001\"] FROM dbo.Customers", &[]).unwrap();
    assert_eq!(
        alias.sql,
        "SELECT customer_id AS \"\"\"LIMIT 1001\"\"\" FROM ONLY public.customers LIMIT 1001"
    );
}

#[test]
fn constant_top_preserves_short_pages_and_caps_only_oversized_reads() {
    for n in [0, 1, 16, 256, 999, 1000, 1001, 1002, i32::MAX] {
        for top in [n.to_string(), format!("({n})")] {
            for order in ["ASC", "DESC"] {
                let sql = format!("SELECT TOP {top} [Id], [Name] FROM [dbo].[Customers] ORDER BY [Id] {order}");
                let tail = format!("ORDER BY customer_id {order} LIMIT {}", n.min(1001));
                expect_customers(&sql, &[], &tail, &[]);
            }
        }
    }
    expect_customers(
        "SELECT TOP (2147483647) Id, Name FROM dbo.Customers ORDER BY SortKey, Id DESC",
        &[],
        "ORDER BY sort_key ASC NULLS FIRST, customer_id DESC LIMIT 1001",
        &[],
    );
}

#[test]
fn explicit_top_still_requires_valid_size_and_order_before_capping() {
    for sql in [
        "SELECT TOP 0 Id FROM dbo.Customers",
        "SELECT TOP (1001) Id FROM dbo.Customers",
        "SELECT TOP 1002 Id FROM dbo.Customers ORDER BY SortKey",
        "SELECT TOP 2147483647 Name AS Id FROM dbo.Customers ORDER BY Id",
        "SELECT TOP 2147483648 Id FROM dbo.Customers ORDER BY Id",
        "SELECT TOP (2147483648) Id FROM dbo.Customers ORDER BY Id",
        "SELECT TOP (-1) Id FROM dbo.Customers ORDER BY Id",
        "SELECT TOP (1001 + 1) Id FROM dbo.Customers ORDER BY Id",
        "SELECT TOP 1002 PERCENT Id FROM dbo.Customers ORDER BY Id",
        "SELECT TOP 1002 WITH TIES Id FROM dbo.Customers ORDER BY Id",
        "SELECT TOP 1002 1 AS [Value]",
    ] {
        assert!(compile(sql, &[]).is_err(), "{sql}");
        for profile in [SqlProfile::CustomersV1, SqlProfile::SalesV2] {
            assert!(classify(profile, false, sql, &[]).is_err(), "{profile:?} {sql}");
        }
    }
}

#[test]
fn repeated_rpc_must_rebind_after_null_or_reordered_inputs() {
    let sql = "SELECT @lo AS [Cận], Name FROM dbo.Customers
               WHERE @LO <= Id AND Id < @hi ORDER BY SortKey DESC, Id";
    let cases = [
        [("@hi".into(), Some(2)), ("@lo".into(), Some(1))],
        [("@lo".into(), None), ("@hi".into(), Some(3))],
        [("@hi".into(), None), ("@lo".into(), Some(3))],
        [("@lo".into(), Some(-1)), ("@hi".into(), Some(257))],
    ];
    for (params, expected) in cases.into_iter().zip([
        [Some(1), Some(2)],
        [None, Some(3)],
        [Some(3), None],
        [Some(-1), Some(257)],
    ]) {
        let plan = compile(sql, &params).unwrap();
        assert_eq!(
            plan.sql,
            "SELECT $1::integer AS \"Cận\", customer_name AS \"Name\" FROM ONLY public.customers WHERE $1::integer <= customer_id AND customer_id < $2::integer ORDER BY sort_key DESC NULLS LAST, customer_id ASC LIMIT 1001"
        );
        assert_eq!(plan.params, expected);
        assert!(plan.columns[0].nullable);
        assert_eq!(plan.columns[0].name, "Cận");
        assert_eq!(plan.columns[0].kind, Kind::Int);
    }
    assert_eq!(compile(sql, &[("@lo".into(), Some(0))]), Err(INVALID_PARAM));
}

#[test]
fn aliases_must_not_change_ordered_keys() {
    for alias in ["Id", "iD", "customer_id", "SORTKEY", "sort_key"] {
        let sql =
            format!("SELECT TOP (16) Name AS [{alias}] FROM dbo.Customers ORDER BY SortKey, Id");
        assert_eq!(compile(&sql, &[]), Err(UNSUPPORTED));
    }
    assert_eq!(
        compile(
            "SELECT Id AS [Id], Name AS [Name] FROM dbo.Customers ORDER BY Id",
            &[]
        ),
        compile(CUSTOMERS, &[])
    );
}

const FIRST: &str = "SELECT TOP (@take) Id, Name FROM dbo.Customers ORDER BY Id ASC";
const NEXT: &str = "SELECT TOP (@take) Id, Name FROM dbo.Customers WHERE Id > @last ORDER BY Id";

#[test]
fn page_size_is_a_typed_bind_checked_on_every_request() {
    let all = compile(CUSTOMERS, &[]).unwrap();
    let sql = format!("{CUSTOMERS_SQL} ORDER BY customer_id ASC LIMIT $1::integer");
    for take in [Some(16), None, Some(-1), Some(0), Some(1001), Some(1000)] {
        let result = compile(FIRST, &[("@Take".into(), take)]);
        if matches!(take, Some(0..=1000)) {
            let page = result.unwrap();
            assert_eq!(page.sql, sql);
            assert_eq!(page.params, [take]);
            assert_eq!(page.columns, all.columns);
            assert_eq!(page.source, Source::Customers);
            assert_eq!(page.mapping_version, all.mapping_version);
        } else {
            assert_eq!(result, Err(INVALID_PARAM));
        }
    }
    assert!(compile(FIRST, &[]).is_err());
    for extra in ["@TAKE", "@unused"] {
        assert!(compile(FIRST, &[("@take".into(), Some(1)), (extra.into(), Some(2))]).is_err());
    }
}

#[test]
fn page_parameter_positions_follow_tsql_even_when_values_match() {
    for (last, take) in [
        (Some(256), Some(256)),
        (Some(256), Some(1000)),
        (Some(256), Some(16)),
        (Some(i32::MIN), Some(1)),
        (Some(i32::MAX), Some(1000)),
        (None, Some(256)),
    ] {
        let inputs = [("@LAST".into(), last), ("@take".into(), take)];
        expect_customers(
            NEXT,
            &inputs,
            "WHERE customer_id > $2::integer ORDER BY customer_id ASC LIMIT $1::integer",
            &[take, last],
        );
    }
    for take in [None, Some(-1), Some(1001)] {
        let params = [("@last".into(), Some(1)), ("@take".into(), take)];
        assert_eq!(compile(NEXT, &params), Err(INVALID_PARAM));
        for profile in [SqlProfile::CustomersV1, SqlProfile::SalesV2] {
            assert_eq!(classify(profile, true, NEXT, &params), Err(INVALID_PARAM));
        }
    }
    let sql = "SELECT TOP (@take) Id FROM dbo.Customers WHERE Id > @TAKE ORDER BY Id";
    let plan = compile(sql, &[("@take".into(), Some(2))]).unwrap();
    assert_eq!(plan.params, [Some(2)]);
    assert_eq!(
        plan.sql,
        "SELECT customer_id AS \"Id\" FROM ONLY public.customers WHERE customer_id > $1::integer ORDER BY customer_id ASC LIMIT $1::integer"
    );
}

#[test]
fn page_bind_precedes_projection_and_range_parameters() {
    let sql = "SELECT TOP ( /* size */ @n ) Id AS [Mã], @lo AS Floor, @N AS Size
               FROM [dbo].[Customers] WHERE Id < @last AND Id > @LO ORDER BY [Id] DESC";
    let plan = compile(
        sql,
        &[
            ("@last".into(), Some(9)),
            ("@lo".into(), None),
            ("@n".into(), Some(4)),
        ],
    )
    .unwrap();
    assert_eq!(plan.params, [Some(4), None, Some(9)]);
    assert_eq!(
        plan.sql,
        "SELECT customer_id AS \"Mã\", $2::integer AS \"Floor\", $1::integer AS \"Size\" FROM ONLY public.customers WHERE customer_id < $3::integer AND customer_id > $2::integer ORDER BY customer_id DESC LIMIT $1::integer"
    );
    assert_eq!(plan.columns[0].name, "Mã");
    assert!(!plan.columns[0].nullable);
    assert!(plan.columns[1].nullable);
}

#[test]
fn page_requires_a_single_unquoted_parameter_and_unambiguous_id_order() {
    let params = [("@take".into(), Some(1))];
    for quantity in [
        "@take + 1",
        "@take + @take",
        "(@take)",
        "CAST(@take AS int)",
        "[@take]",
        "NULL",
        "@@take",
        "Id",
        "@missing",
    ] {
        let sql = FIRST.replace("(@take)", &format!("({quantity})"));
        assert!(compile(&sql, &params).is_err(), "{sql}");
    }
    for clause in ["PERCENT", "WITH TIES"] {
        let sql = FIRST.replace("(@take)", &format!("(@take) {clause}"));
        assert!(compile(&sql, &params).is_err(), "{sql}");
    }
    for tail in [
        "",
        "ORDER BY Name",
        "ORDER BY SortKey",
        "ORDER BY Id, SortKey",
        "ORDER BY SortKey, Id",
        "ORDER BY Id, Id",
        "ORDER BY Id LIMIT 1",
        "ORDER BY Id LIMIT ALL",
        "ORDER BY Id LiMit /* no bound */ aLl",
        "ORDER BY Id OFFSET 1 ROWS",
        "ORDER BY Id OFFSET 0 ROWS FETCH NEXT 1 ROWS ONLY",
        "ORDER BY Id; SELECT 1",
    ] {
        let sql = format!("SELECT TOP (@take) Id FROM dbo.Customers {tail}");
        assert!(compile(&sql, &params).is_err(), "{sql}");
        for profile in [SqlProfile::CustomersV1, SqlProfile::SalesV2] {
            assert!(classify(profile, true, &sql, &params).is_err(), "{profile:?} {sql}");
        }
    }
    for alias in ["iD", "customer_id"] {
        let sql = format!("SELECT TOP (@take) Name AS [{alias}] FROM dbo.Customers ORDER BY Id");
        assert!(compile(&sql, &params).is_err(), "{sql}");
    }
    assert!(compile("SELECT TOP (@take) 1 AS Id ORDER BY Id", &params).is_err());
    let quoted =
        "SELECT TOP (@take) Id AS [LIMIT ALL] FROM dbo.Customers ORDER BY Id /* LIMIT ALL */";
    assert_eq!(
        compile(quoted, &params).unwrap().columns[0].name,
        "LIMIT ALL"
    );
}

#[test]
fn page_bind_counts_towards_the_same_request_budget() {
    for n in [32, 33] {
        let params: Vec<_> = (1..=n).map(|i| (format!("@p{i}"), Some(i))).collect();
        let columns = (2..=n)
            .map(|i| format!("@p{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!("SELECT TOP (@p1) {columns} FROM dbo.Customers ORDER BY Id");
        assert_eq!(compile(&sql, &params).is_ok(), n == 32);
    }
}

#[test]
fn all_rpc_slots_can_be_bound_in_reverse_order_and_reused() {
    let columns = (2..=32)
        .map(|i| format!("@p{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql =
        format!("SELECT TOP (@p1) {columns}, @P1 FROM dbo.Customers WHERE Id > @P32 ORDER BY Id");
    let mut params: Vec<_> = (1..=32)
        .rev()
        .map(|i| (format!("@p{i}"), Some(i)))
        .collect();
    let plan = compile(&sql, &params).unwrap();
    assert_eq!(plan.params, (1..=32).map(Some).collect::<Vec<_>>());
    assert!(plan.sql.ends_with(
        "$32::integer, $1::integer FROM ONLY public.customers WHERE customer_id > $32::integer ORDER BY customer_id ASC LIMIT $1::integer"
    ));
    params[0].1 = None;
    assert_eq!(compile(&sql, &params).unwrap().params[31], None);
    params[31].1 = None;
    assert_eq!(compile(&sql, &params), Err(INVALID_PARAM));
}

// Run explicitly with --release --ignored --nocapture. Keep the measurements
// independent of PostgreSQL, the TDS encoder and tracing in the gateway.
#[test]
#[ignore = "G5/G7 compiler diagnostics, run with --release --ignored --nocapture"]
fn measure_compile() {
    use std::{hint::black_box, time::Instant};

    const N: usize = 20_000;
    let binds = [("@hi".into(), Some(257)), ("@lo".into(), Some(1))];
    for (shape, sql, params) in [
        ("literal", "SELECT 1 AS [Value]", &[][..]),
        ("customers", CUSTOMERS, &[][..]),
        ("range", RANGE, &binds[..]),
    ] {
        let expected = compile(sql, params).unwrap();
        for _ in 0..1000 {
            black_box(compile(black_box(sql), params).unwrap());
        }
        let mut times = [(); 4].map(|()| Vec::with_capacity(N));
        for _ in 0..N {
            // End-to-end timing has no intermediate clock reads. The second
            // invocation measures stages using the same private functions.
            let start = Instant::now();
            let full = compile(black_box(sql), black_box(params)).unwrap();
            times[0].push(start.elapsed().as_nanos());
            let start = Instant::now();
            let tokens = tokenize(black_box(sql)).unwrap();
            let tokenized = Instant::now();
            let statements = parse(tokens).unwrap();
            let parsed = Instant::now();
            let split = plan(&statements, black_box(params)).unwrap();
            let planned = Instant::now();
            times[1].push((tokenized - start).as_nanos());
            times[2].push((parsed - tokenized).as_nanos());
            times[3].push((planned - parsed).as_nanos());
            assert_eq!(full, expected);
            assert_eq!(split, expected);
        }
        for (stage, mut values) in ["compile", "tokenize", "parse", "plan"]
            .into_iter()
            .zip(times)
        {
            values.sort_unstable();
            let [p50, p95, p99] = [50, 95, 99].map(|p| values[N * p / 100 - 1]);
            println!("B5 {shape} {stage} n={N} p50/p95/p99={p50}/{p95}/{p99} ns");
        }
    }

    // Include the profile dispatch and JOIN grammar separately. Keep the
    // historical G5 measurements above on the original compile API.
    let take = ("@take".into(), Some(256));
    let next = [("@last".into(), Some(512)), take.clone()];
    let after = [("@after".into(), Some(512)), take.clone()];
    let j2 = sales::tests::j2();
    for (shape, sql, params) in [
        ("customers", NEXT, &next[..]),
        ("K1", sales::tests::K1, &[][..]),
        ("J1", sales::tests::J1, std::slice::from_ref(&take)),
        ("J2", &j2, &after[..]),
    ] {
        let run = || {
            classify(
                SqlProfile::SalesV2,
                !params.is_empty(),
                black_box(sql),
                black_box(params),
            )
            .unwrap()
        };
        let expected = run();
        for _ in 0..1000 {
            black_box(run());
        }
        let mut values = Vec::with_capacity(N);
        for _ in 0..N {
            let start = Instant::now();
            let command = run();
            values.push(start.elapsed().as_nanos());
            assert_eq!(command, expected);
        }
        values.sort_unstable();
        let [p50, p95, p99] = [50, 95, 99].map(|p| values[N * p / 100 - 1]);
        println!("B7 {shape} classify n={N} p50/p95/p99={p50}/{p95}/{p99} ns");
    }
}
