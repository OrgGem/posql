//! G7 request and schema fixtures with SQL expectations from docs/g8/order-by.md.
use crate::{classify, compile};
use posql_core::{
    Column, Command, Kind, MAPPING_VERSION, QueryPlan, SessionCommand, Source,
    SqlProfile::{CustomersV1, SalesV2},
};

pub(crate) const J1: &str = "SELECT TOP (@take) o.Id AS OrderId, c.Id AS CustomerId, c.Name AS Name, \
    ISNULL(c.SortKey, 0) AS RankKey, o.Paid AS Paid \
    FROM dbo.Customers AS c INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId ORDER BY o.Id ASC";
pub(crate) const K1: &str = "SELECT COUNT(*) AS Total FROM dbo.Customers AS c \
    INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId";
const EXPECTED_PAGE: &str = "SELECT o.order_id AS \"OrderId\", c.customer_id AS \"CustomerId\", \
    c.customer_name AS \"Name\", COALESCE(c.sort_key, 0) AS \"RankKey\", o.is_paid AS \"Paid\" \
    FROM ONLY public.customers AS c INNER JOIN ONLY public.orders AS o ON c.customer_id = o.customer_id";
const EXPECTED_COUNT: &str = "SELECT count(*)::integer AS \"Total\" FROM ONLY public.customers AS c \
    INNER JOIN ONLY public.orders AS o ON c.customer_id = o.customer_id";

pub(crate) fn j2() -> String {
    J1.replace("ORDER BY", "WHERE o.Id > @after ORDER BY")
}

fn query(sql: &str, inputs: &[(String, Option<i32>)]) -> QueryPlan {
    let rpc = !inputs.is_empty();
    assert!(classify(CustomersV1, rpc, sql, inputs).is_err(), "{sql}");
    let Ok(Command::Query(plan)) = classify(SalesV2, rpc, sql, inputs) else {
        panic!("expected sales query for {sql}");
    };
    assert_eq!(plan.source, Source::CustomersOrders);
    assert_eq!(plan.mapping_version, "sales-v2");
    plan
}

fn metadata(plan: &QueryPlan, expected: &[(&str, Kind, bool)]) {
    assert_eq!(plan.columns.len(), expected.len());
    for (
        Column {
            name,
            kind,
            nullable,
        },
        (label, ty, nulls),
    ) in plan.columns.iter().zip(expected)
    {
        assert_eq!(name, label);
        assert_eq!(kind, ty);
        assert_eq!(nullable, nulls);
    }
}

fn reject(sql: &str, inputs: &[(String, Option<i32>)]) {
    for profile in [CustomersV1, SalesV2] {
        assert!(
            classify(profile, !inputs.is_empty(), sql, inputs).is_err(),
            "{profile:?} accepted {sql}"
        );
    }
}

#[test]
fn session_requires_exact_unparameterized_batch_and_preserves_labels() {
    use SessionCommand::*;
    for (sql, command) in [
        ("SELECT @@VERSION", Version { named: false }),
        (" SELECT\t@@version AS [VeRsIon]; ", Version { named: true }),
        ("SELECT DB_NAME()", DatabaseName { named: false }),
        (
            "Select Db_Name ( ) as [databaseName] ;\r\n",
            DatabaseName { named: true },
        ),
        ("SET NOCOUNT ON", SetNoCount(true)),
        ("set\nnocount\toFf;", SetNoCount(false)),
    ] {
        assert_eq!(
            classify(SalesV2, false, sql, &[]),
            Ok(Command::Session(command)),
            "{sql}"
        );
        assert!(classify(CustomersV1, false, sql, &[]).is_err());
        assert!(classify(SalesV2, true, sql, &[]).is_err());
        assert!(classify(SalesV2, false, sql, &[("@p".into(), Some(1))]).is_err());
        assert!(classify(SalesV2, true, sql, &[("@p".into(), Some(1))]).is_err());
        for other in [
            format!("/*ignored*/ {sql}"),
            format!("{sql} -- end"),
            format!("{sql};;"),
            format!(";{sql}"),
            format!("{sql}; SELECT 1"),
        ] {
            reject(&other, &[]);
        }
    }
    for sql in [
        "SELECT [@@VERSION]",
        "SELECT @@VERSION AS [X]",
        "SELECT @@VERSION [Version]",
        "SELECT @@VERSION AS Version",
        "SELECT @@VERSION, DB_NAME()",
        "SELECT [DB_NAME]()",
        "SELECT DB_NAME() AS [Version]",
        "SELECT dbo.DB_NAME()",
        "SELECT DB_NAME() + N'x'",
        "SET NOCOUNT = ON",
        "SET [NOCOUNT] ON",
        "SET NOCOUNT ON extra",
    ] {
        reject(sql, &[]);
    }
    reject(&format!("SET NOCOUNT ON{}", " ".repeat(8192)), &[]);
}

#[test]
fn page_schema_and_bind_positions_match_j1_j2() {
    let expected = [
        ("OrderId", Kind::Int, false),
        ("CustomerId", Kind::Int, false),
        ("Name", Kind::NVarChar, true),
        ("RankKey", Kind::Int, false),
        ("Paid", Kind::Bit, true),
    ];
    let order = " ORDER BY o.order_id ASC LIMIT ";
    for take in [0, 1, 2, 256, 1000] {
        let page = query(J1, &[("@TAKE".into(), Some(take))]);
        assert_eq!(page.sql, format!("{EXPECTED_PAGE}{order}$1::integer"));
        assert_eq!(page.params, [Some(take)]);
        metadata(&page, &expected);

        let literal = query(&J1.replace("@take", &take.to_string()), &[]);
        assert_eq!(literal.sql, format!("{EXPECTED_PAGE}{order}{take}"));
        assert!(literal.params.is_empty());
        metadata(&literal, &expected);
        for after in [None, Some(i32::MIN), Some(20), Some(take), Some(i32::MAX)] {
            let next = query(
                &j2(),
                &[("@AFter".into(), after), ("@take".into(), Some(take))],
            );
            assert_eq!(next.params, [Some(take), after]);
            assert_eq!(
                next.sql,
                format!("{EXPECTED_PAGE} WHERE o.order_id > $2::integer{order}$1::integer")
            );
            metadata(&next, &expected);

            let next = query(
                &j2().replace("@take", &take.to_string()),
                &[("@after".into(), after)],
            );
            assert_eq!(next.params, [after]);
            assert_eq!(
                next.sql,
                format!("{EXPECTED_PAGE} WHERE o.order_id > $1::integer{order}{take}")
            );
            metadata(&next, &expected);
        }
    }
}

#[test]
fn canonical_names_and_exact_count_metadata() {
    let quoted = "SELECT TOP (@TaKe) [O].[ID] AS [orderID], [C].[iD] AS [customerid], \
        [C].[NAME] AS [name], isnull([c].[sortKEY], 0) AS [RANKKey], [o].[PAID] AS [pAiD] \
        FROM [dbo].[cusTomers] AS [C] INNER JOIN [dBo].[orders] AS [o] \
        ON [C].[Id] = [O].[CustomerID] ORDER BY [O].[Id] ASC;";
    let take = [("@take".into(), Some(2))];
    assert_eq!(query(quoted, &take), query(J1, &take));
    let count = query(K1, &[]);
    assert_eq!(count.sql, EXPECTED_COUNT);
    assert!(count.params.is_empty());
    metadata(&count, &[("Total", Kind::Int, true)]);
    assert_eq!(
        count,
        query(&K1.to_lowercase().replace("as total", "AS [total]"), &[])
    );
    for after in [None, Some(i32::MIN), Some(20), Some(i32::MAX)] {
        let k2 = query(
            &format!("{K1} WHERE o.Id > @after"),
            &[("@AFTER".into(), after)],
        );
        assert_eq!(k2.columns, count.columns);
        assert_eq!(k2.params, [after]);
        assert_eq!(
            k2.sql,
            format!("{EXPECTED_COUNT} WHERE o.order_id > $1::integer")
        );
    }
}

#[test]
fn both_profiles_preserve_legacy_plans_and_rejections() {
    for (sql, source) in [
        ("SELECT 1 AS [Value]", Source::NoTable),
        (
            "SELECT TOP (1001) Id, Name FROM dbo.Customers ORDER BY Id",
            Source::Customers,
        ),
        (
            "SELECT Id FROM dbo.Customers WHERE SortKey IS NULL ORDER BY Id",
            Source::Customers,
        ),
    ] {
        let expected = compile(sql, &[]).unwrap();
        assert_eq!(expected.source, source);
        assert_eq!(expected.mapping_version, MAPPING_VERSION);
        for profile in [CustomersV1, SalesV2] {
            assert_eq!(
                classify(profile, false, sql, &[]),
                Ok(Command::Query(expected.clone()))
            );
        }
    }
    let sql = "SELECT TOP (@take) Id FROM dbo.Customers WHERE Id > @last ORDER BY Id";
    let params = [("@last".into(), Some(2)), ("@take".into(), Some(3))];
    assert_eq!(
        classify(SalesV2, true, sql, &params),
        compile(sql, &params).map(Command::Query)
    );
    reject("SELECT COUNT(*) FROM dbo.Customers", &[]);
    reject("SELECT ISNULL(CAST(NULL AS varchar(3)), 'abcdef')", &[]);
    reject("SELECT Id FROM dbo.Orders", &[]);
}

#[test]
fn rej_07_complete_matrix() {
    let take = [("@take".into(), Some(2))];
    let after = ("@after".to_owned(), Some(20));
    let mut seen = 0;
    let mut case = |id, sql: &str, params: &[(String, Option<i32>)]| {
        seen += 1;
        assert_eq!(seen, id);
        reject(sql, params);
    };
    case(1, "SET NOCOUNT 1", &[]);
    case(2, "SET NOCOUNT ON; SELECT 1", &[]);
    case(3, "SELECT DB_NAME(1)", &[]);
    case(4, "SELECT @@VERSION FROM dbo.Customers", &[]);
    case(5, "SELECT SERVERPROPERTY('Edition')", &[]);
    case(6, "SET TRANSACTION ISOLATION LEVEL READ COMMITTED", &[]);
    case(7, "SELECT @@VERSION AS [Version]", &take);
    case(8, "SET /*comment*/ NOCOUNT ON", &[]);
    case(9, &J1.replace("INNER", "LEFT"), &take);
    case(10, &J1.replace("INNER", "CROSS"), &take);
    case(11, &J1.replace("o.CustomerId", "o.Id"), &take);
    case(
        12,
        &J1.replace(
            "ORDER BY",
            "INNER JOIN dbo.Orders AS x ON c.Id = x.CustomerId ORDER BY",
        ),
        &take,
    );
    case(13, &J1.replace("o.Id AS OrderId", "Id AS OrderId"), &take);
    case(14, &J1.replace("dbo.Orders", "other.Orders"), &take);
    case(15, &J1.replace("BY o.Id", "BY c.Id"), &take);
    case(16, &J1.replace("c.SortKey, 0", "c.Name, N'x'"), &take);
    case(17, &j2(), &[after.clone(), ("@take".into(), None)]);
    case(18, &j2(), &[after.clone(), ("@take".into(), Some(1001))]);
    case(19, &j2(), &take);
    case(
        20,
        &j2(),
        &[after, take[0].clone(), ("@unused".into(), None)],
    );
    case(21, &K1.replace("COUNT(*)", "COUNT(DISTINCT o.Id)"), &[]);
    case(22, &K1.replace("COUNT(*)", "COUNT(o.Id)"), &[]);
    case(23, &format!("{K1} GROUP BY c.Id"), &[]);
    case(24, &K1.replace("COUNT(*)", "COUNT(*) OVER ()"), &[]);
    assert_eq!(seen, 24);
}

#[test]
fn only_verified_shapes_and_parameters_reach_sales_plans() {
    let take = [("@take".into(), Some(1))];
    for (from, to) in [
        ("INNER JOIN", "JOIN"),
        ("AS o ON", "AS c ON"),
        ("AS c INNER", "AS c (Id, Name, SortKey) INNER"),
        ("AS o ON", "AS o WITH (NOLOCK) ON"),
        ("dbo.Orders", "Sales.dbo.Orders"),
        ("dbo.Orders", "public.orders"),
        ("dbo.Customers", "dbo.Other"),
        ("o.CustomerId ORDER", "o.CustomerId AND o.Paid = 1 ORDER"),
        ("c.Id AS CustomerId", "o.CustomerId AS CustomerId"),
        ("c.Name AS Name", "c.Name AS Other"),
        ("c.Name AS Name", "c.Name Name"),
        ("c.Name AS Name", "Name = c.Name"),
        ("o.Paid AS Paid", "o.Paid AS Paid, 1 AS Extra"),
        ("o.Paid AS Paid", "o.*"),
        (
            "c.Id AS CustomerId, c.Name AS Name",
            "c.Name AS Name, c.Id AS CustomerId",
        ),
        ("ISNULL", "dbo.ISNULL"),
        ("ISNULL", "COALESCE"),
        ("c.SortKey, 0", "c.SortKey, 1"),
        ("c.SortKey, 0", "ISNULL(c.SortKey, 0), 0"),
        ("c.SortKey, 0", "c.SortKey, @take"),
        ("c.SortKey, 0", "c.SortKey, 0, 0"),
        ("(@take)", "(@take) PERCENT"),
        ("(@take)", "(@take) WITH TIES"),
        ("(@take)", "([@take])"),
        ("(@take)", "(@take + 1)"),
        ("ORDER BY o.Id ASC", ""),
        ("ASC", "DESC"),
        (" ASC", ""),
        ("ASC", "ASC, c.Id ASC"),
        ("ASC", "ASC NULLS FIRST"),
        ("ASC", "ASC NULLS LAST"),
        ("ASC", "ASC LIMIT /* comment */ ALL"),
        ("ASC", "ASC OFFSET 1 ROWS"),
        ("ASC", "ASC; DELETE FROM dbo.Orders"),
    ] {
        assert!(J1.contains(from));
        reject(&J1.replace(from, to), &take);
    }
    for new in [
        "COUNT_BIG(*)",
        "COUNT(ALL *)",
        "COUNT(o.*)",
        "dbo.COUNT(*)",
        "COUNT(*) FILTER (WHERE o.Id > 0)",
        "COUNT(*) WITHIN GROUP (ORDER BY o.Id)",
    ] {
        reject(&K1.replace("COUNT(*)", new), &[]);
    }
    reject(&format!("{K1} ORDER BY o.Id ASC"), &[]);
    reject(&K1.replace("SELECT ", "SELECT TOP (1) "), &[]);
    reject(
        &K1.replace(" AS Total", " AS Total, COUNT(*) AS Total"),
        &[],
    );
    reject(&K1.replace(" AS Total", ""), &[]);
    reject(&K1.replace(" AS Total", " Total"), &[]);
    reject(&K1.replace("COUNT(*) AS Total", "Total = COUNT(*)"), &[]);
    for expr in ["NULL", "-1", "1001", "1002", "2147483647", "2147483648", "@other"] {
        reject(&J1.replace("@take", expr), &[]);
        reject(&j2().replace("@take", expr), &[("@after".into(), Some(256))]);
    }
    reject(J1, &[("@take".into(), Some(-1))]);
    reject(
        &J1.replace("@take", "@other"),
        &[("@other".into(), Some(1))],
    );
    reject(J1, &[take[0].clone(), ("@TAKE".into(), Some(2))]);
    reject(&j2().replace("@after", "@take"), &take);
    reject(&j2().replace("> @after", "> 1"), &take);
    reject(
        &j2().replace("> @after", ">= @after"),
        &[take[0].clone(), ("@after".into(), None)],
    );
    assert!(classify(SalesV2, false, J1, &take).is_err());
    assert!(classify(SalesV2, true, K1, &[]).is_err());
}
