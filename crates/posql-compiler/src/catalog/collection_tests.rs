//! Verify format 10 semantics and dispatch without a backend.
use super::*;
use posql_core::ReadOp;
use std::sync::LazyLock;

const V10: &str = include_str!("../../../posql-catalog/src/lab-v10.toml");
static LAB: LazyLock<CatalogSnapshot> = LazyLock::new(|| CatalogSnapshot::parse(V10).unwrap());
static OLD: LazyLock<CatalogSnapshot> = LazyLock::new(|| {
    CatalogSnapshot::parse(include_str!("../../../posql-catalog/src/lab-v9.toml")).unwrap()
});

fn customers(filter: &str) -> String {
    format!("SELECT c.Id FROM dbo.Customers AS c WHERE {filter} ORDER BY c.Id")
}

#[test]
fn expansion_respects_per_list_and_statement_budgets() {
    for n in [16, 17, 20, 21, 30, 31, 32, 33] {
        let values = (1..=n).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        for (filter, old_limit) in [
            (format!("c.Id IN ({values})"), 20),
            (format!("c.Id NOT IN ({values})"), 16),
            (format!("NOT (c.Id IN ({values}))"), 16),
        ] {
            let sql = customers(&filter);
            assert_eq!(
                compile_catalog(&OLD, &sql, &[]).is_ok(),
                n <= old_limit,
                "{sql}"
            );
            let result = compile_catalog(&LAB, &sql, &[]);
            if n > 32 {
                assert!(result.is_err(), "{sql}");
                continue;
            }
            let plan = result.unwrap_or_else(|e| panic!("{e} for {sql}"));
            assert_eq!(plan.catalog.unwrap().params.len(), n);
        }
    }
    let repeated = ["@p"; 33].join(",");
    assert!(
        compile_catalog(
            &LAB,
            &customers(&format!("c.Id IN ({repeated})")),
            &[("@p".into(), Some(1))]
        )
        .is_err()
    );
    let literal = ["1"; 32].join(",");
    assert!(
        compile_catalog(
            &LAB,
            &customers(&format!("c.Id IN ({literal}) OR c.Id IN (2)")),
            &[]
        )
        .is_err()
    );
}

#[test]
fn padded_rpc_names_keep_logical_order_and_null_literals_keep_distinct_slots() {
    let mut args: Vec<_> = (1..=30)
        .rev()
        .map(|i| (format!("@ids{i}"), Some((i + 6).min(27))))
        .collect();
    let names = (1..=30)
        .map(|i| format!("@ids{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let sql = customers(&format!("c.Id NOT IN ({names})"));
    let plan = compile_catalog(&LAB, &sql, &args).unwrap();
    assert!(plan.sql.contains("NOT ("));
    assert!(plan.sql.contains("$30::integer"));
    assert!(!plan.sql.contains("@ids"));
    let spec = plan.catalog.unwrap();
    args.reverse();
    assert_eq!(
        spec.params,
        args.iter()
            .map(|(_, v)| BindValue::Int(*v))
            .collect::<Vec<_>>()
    );
    let values = vec!["@p"; 15].join(",");
    let sql = customers(&format!("c.RegionId IN ({values},NULL,NULL)"));
    let plan = compile_catalog(&LAB, &sql, &[("@P".into(), Some(3))]).unwrap();
    let spec = plan.catalog.unwrap();
    assert!(spec.relation.unwrap().collection_read);
    assert_eq!(
        spec.params,
        [
            BindValue::Int(Some(3)),
            BindValue::Int(None),
            BindValue::Int(None)
        ]
    );
    let read = spec.read.unwrap();
    assert_eq!(
        read.nodes
            .iter()
            .filter(|n| matches!(n.op, ReadOp::NullInt(_)))
            .count(),
        2
    );
    assert!(read.nodes[read.filter.unwrap()].nullable);
}

fn bag(name: &str, json: &str) -> (String, BindValue) {
    (
        name.to_owned(),
        BindValue::NVarChar {
            units: 4000,
            value: Some(json.to_owned()),
        },
    )
}

const INPUT: &str = "SELECT [j].[v] FROM OPENJSON(@bag) WITH ([v] int '$') AS [j]";
const EXISTS: &str = "EXISTS (SELECT 1 FROM OPENJSON(@bag) WITH (v int '$') AS j WHERE j.v = c.RegionId OR (j.v IS NULL AND c.RegionId IS NULL))";

#[test]
fn packed_ints_are_bound_once_and_not_in_preserves_sql_nulls() {
    let sql = customers(&format!(
        "c.RegionId NOT IN ({INPUT}) OR c.RegionId IS NULL"
    ));
    let mut emitted = None;
    for data in ["[]", "[null]", "[101,null,101]", "[2147483647,-2147483648]"] {
        let params = [bag("@Bag", data)];
        assert!(compile_catalog_typed(&OLD, &sql, &params).is_err());
        let plan = compile_catalog_typed(&LAB, &sql, &params).unwrap();
        assert!(
            plan.sql.contains(
                r#"(NOT (t0."region_id" = ANY($1::int4[]))) OR (t0."region_id" IS NULL)"#
            ),
            "{}",
            plan.sql
        );
        assert_eq!(emitted.get_or_insert(plan.sql.clone()), &plan.sql);
        let spec = plan.catalog.unwrap();
        assert!(spec.relation.unwrap().collection_read);
        assert_eq!(spec.params, [params[0].1.clone()]);
        let proof = spec.read.unwrap();
        assert!(proof.nodes.iter().any(|n| n.nullable
            && matches!(
                n.op,
                ReadOp::IntList {
                    slot: 1,
                    one: None,
                    ..
                }
            )));
        assert_eq!(spec.dependencies, [(0, 101), (0, 103)]);
    }
}

#[test]
fn compensated_exists_checks_matching_refs_and_is_two_valued() {
    for prefix in ["", "NOT "] {
        let sql = customers(&format!("{prefix}{EXISTS}"));
        let params = [bag("@bag", "[10,null]")];
        let plan = compile_catalog_typed(&LAB, &sql, &params).unwrap();
        assert!(plan.sql.contains(r#"EXISTS (SELECT $1::integer FROM pg_catalog.unnest($2::int4[]) AS x(v) WHERE x.v IS NOT DISTINCT FROM t0."region_id")"#));
        let spec = plan.catalog.unwrap();
        assert_eq!(spec.params, [BindValue::Int(Some(1)), params[0].1.clone()]);
        let proof = spec.read.unwrap();
        assert!(!proof.nodes[proof.filter.unwrap()].nullable);
    }
}

#[test]
fn two_arrays_keep_slot_order_by_occurrence_not_rpc_or_value() {
    let args = [bag("@skip", "[1]"), bag("@bag", "[1]")];
    let second = INPUT.replace("@bag", "@skip");
    let sql = customers(&format!(
        "c.Id IN ({INPUT}) AND c.RegionId NOT IN ({second})"
    ));
    let plan = compile_catalog_typed(&LAB, &sql, &args).unwrap();
    assert!(plan.sql.contains(r#"t0."customer_id" = ANY($1::int4[])"#));
    assert!(plan.sql.contains(r#"t0."region_id" = ANY($2::int4[])"#));
    assert_eq!(plan.catalog.unwrap().params.len(), 2);
    let plan =
        compile_catalog_typed(&LAB, &sql, &[bag("@skip", "[20]"), bag("@bag", "[1]")]).unwrap();
    assert_eq!(
        plan.catalog.unwrap().params,
        [bag("@bag", "[1]").1, bag("@skip", "[20]").1]
    );
    let same = sql.replace("@skip", "@BAG");
    let plan = compile_catalog_typed(&LAB, &same, &args[1..]).unwrap();
    assert_eq!(plan.catalog.unwrap().params.len(), 1);
    assert!(
        compile_catalog_typed(
            &LAB,
            &same.replace("ORDER BY", &format!("OR c.Id IN ({INPUT}) ORDER BY")),
            &args[1..]
        )
        .is_err()
    );
}

#[test]
fn reject_openjson_role_source_and_scope_changes() {
    let sql = customers(&format!("c.Id IN ({INPUT})"));
    let args = [bag("@bag", "[1,2]")];
    let invalid = [
        sql.replace("[j].[v]", "[v]"),
        sql.replace("[j].[v]", "[j].[id]"),
        sql.replace("[j].[v]", "[c].[Id]"),
        sql.replace("[j].[v]", "[j].[v] AS [v]"),
        sql.replace("[j].[v]", "[j].[v], [j].[v]"),
        sql.replace("[j]", "[C]"),
        sql.replace("[j].[v]", "j.v + 1"),
        sql.replace("int '$'", "int"),
        sql.replace("int '$'", "bigint '$'"),
        sql.replace("int '$'", "int '$' AS JSON"),
        sql.replace("int '$'", "int '$.id'"),
        sql.replace("int '$'", "int '$', k int '$'"),
        sql.replace("(@bag)", "(@bag, '$')"),
        sql.replace("(@bag)", "(c.Name)"),
        sql.replace("(@bag)", "('[1,2]')"),
        sql.replace("(@bag)", "([@bag])"),
        sql.replace("AS [j])", "AS [j] ([v]))"),
        sql.replace("AS [j])", "AS [j] WHERE j.v IS NOT NULL)"),
        sql.replace("AS [j])", "AS [j] ORDER BY j.v)"),
        sql.replace("[j].[v]", "TOP (1) [j].[v]"),
        sql.replace("c.Id IN", "c.Name IN"),
        sql.replace("c.Id IN", "COALESCE(c.Id,0) IN"),
        sql.replace("WHERE", "WHERE c.Id IN (@bag) OR"),
        sql.replace("ORDER BY c.Id", ""),
        sql.replace(
            "ORDER BY c.Id",
            "ORDER BY c.Id OFFSET 1 ROWS FETCH NEXT 1 ROWS ONLY",
        ),
        sql.replace("SELECT c.Id", "SELECT DISTINCT c.Id"),
        sql.replace("SELECT c.Id", "SELECT c.Id, c.RegionId AS ID"),
        sql.replace("SELECT c.Id", "SELECT TOP (1) c.Id"),
        sql.replace("SELECT c.Id", "SELECT COUNT(*)"),
        sql.replace("c.Id FROM", "c.Id, c.RegionId+1 AS n FROM"),
        sql.replace("c.Id FROM", "c.Id, DATEPART(year,c.Id) AS n FROM"),
        "SELECT j.v FROM OPENJSON(@bag) WITH (v int '$') AS j ORDER BY j.v".to_owned(),
        format!(
            "SELECT c.Id FROM dbo.Customers c WHERE c.Id IN (SELECT c.Id FROM dbo.Customers c WHERE c.Id IN ({INPUT})) ORDER BY c.Id"
        ),
    ];
    for stmt in invalid {
        assert!(compile_catalog_typed(&LAB, &stmt, &args).is_err(), "{stmt}");
        // Unsupported shapes must also fail independently of unused bindings.
        assert!(compile_catalog_typed(&LAB, &stmt, &[]).is_err(), "{stmt}");
    }
}

#[test]
fn reject_inexact_correlation_even_when_predicate_looks_similar() {
    let params = [bag("@bag", "[101,null]")];
    for changed in [
        EXISTS.replace("SELECT 1", "SELECT 2"),
        EXISTS.replace("SELECT 1", "SELECT j.v"),
        EXISTS.replace(" = ", " <> "),
        EXISTS.replace(" OR ", " AND "),
        EXISTS.replace(" AND ", " OR "),
        EXISTS.replace("j.v IS NULL", "j.v IS NOT NULL"),
        EXISTS.replace("c.RegionId IS NULL", "c.Id IS NULL"),
        EXISTS.replace("c.RegionId IS NULL", "RegionId IS NULL"),
        EXISTS.replace("j.v IS NULL", "j.k IS NULL"),
        EXISTS.replace("c.RegionId", "c.Name"),
        EXISTS.replace("c.RegionId", "j.v"),
        EXISTS.replace(" OR (j.v IS NULL AND c.RegionId IS NULL)", ""),
        EXISTS.replace("j.v =", "v ="),
        EXISTS.replace("c.RegionId", "RegionId"),
        EXISTS.replace("AS j", "AS c"),
    ] {
        assert!(
            compile_catalog_typed(&LAB, &customers(&changed), &params).is_err(),
            "{changed}"
        );
    }
}

#[test]
fn array_bounds_sql_null_and_named_roles_are_independent_of_shape() {
    let sql = customers(&format!("c.Id IN ({INPUT})"));
    for n in [0, 1, 255, 256, 257] {
        let data = format!("[{}]", vec!["null"; n].join(","));
        assert_eq!(
            compile_catalog_typed(&LAB, &sql, &[bag("@bag", &data)]).is_ok(),
            n <= 256
        );
    }
    for invalid in [
        "",
        "null",
        "[[]]",
        "[+1]",
        "[1.0]",
        "[1e0]",
        "[01]",
        "[2147483648]",
        "[-2147483649]",
        "[true]",
        "[{}]",
        r#"["1"]"#,
        "[1,]",
        "[1] garbage",
    ] {
        assert!(
            compile_catalog_typed(&LAB, &sql, &[bag("@bag", invalid)]).is_err(),
            "{invalid}"
        );
    }
    for args in [
        vec![],
        vec![bag("@wrong", "[]")],
        vec![bag("@bag", "[]"), bag("@BAG", "[]")],
        vec![bag("@bag", "[]"), bag("@unused", "[]")],
        vec![("@bag".to_owned(), BindValue::Int(Some(1)))],
        vec![(
            "@bag".to_owned(),
            BindValue::NVarChar {
                units: 3,
                value: None,
            },
        )],
        vec![(
            "@bag".to_owned(),
            BindValue::NVarChar {
                units: 2,
                value: Some("[1]".to_owned()),
            },
        )],
    ] {
        assert!(
            compile_catalog_typed(&LAB, &sql, &args).is_err(),
            "{args:?}"
        );
    }
    // Both EXISTS and the array need slots. 30 constants fit, 31 do not.
    for n in [30, 31] {
        let sql = customers(&format!(
            "c.Id IN ({}) AND {EXISTS}",
            vec!["1"; n].join(",")
        ));
        assert_eq!(
            compile_catalog_typed(&LAB, &sql, &[bag("@bag", "[]")]).is_ok(),
            n == 30
        );
    }
}

#[test]
fn collection_join_requires_fk_and_total_order_on_alternate_mapping() {
    let sql = format!(
        "SELECT c.Id, o.Id AS OrderId FROM dbo.Customers c LEFT JOIN dbo.Orders o ON o.CustomerId = c.Id WHERE c.Id IN ({INPUT}) ORDER BY c.Id, o.Id"
    );
    let args = [bag("@bag", "[2,7,2]")];
    let mapping = CatalogSnapshot::parse(
        &V10.replace("customer_id", "client_key")
            .replace("order_id", "sale_key"),
    )
    .unwrap();
    let plan = compile_catalog_typed(&mapping, &sql, &args).unwrap();
    assert_eq!(plan.columns[1].name, "OrderId");
    assert!(plan.columns[1].nullable);
    assert!(plan.sql.contains(r#"ON t1."client_key" = t0."client_key""#));
    assert!(
        plan.sql
            .contains(r#"WHERE (t0."client_key" = ANY($1::int4[]))"#)
    );
    assert!(
        plan.sql
            .contains(r#"ORDER BY t0."client_key" ASC, t1."sale_key" ASC NULLS FIRST"#)
    );
    assert_eq!(
        plan.catalog.unwrap().dependencies,
        [(0, 101), (1, 401), (1, 402)]
    );
    for invalid in [
        sql.replace(", o.Id", ""),
        sql.replace("ORDER BY c.Id, o.Id", "ORDER BY c.Id"),
        sql.replace("LEFT JOIN", "RIGHT JOIN"),
        sql.replace("o.CustomerId = c.Id", "o.Id = c.Id"),
        sql.replace(" WHERE ", " AND c.Id > 0 WHERE "),
        sql.replace("WHERE c.Id", "WHERE Id"),
        sql.replace("WHERE c.Id", "WHERE j.v"),
    ] {
        assert!(
            compile_catalog_typed(&mapping, &invalid, &args).is_err(),
            "{invalid}"
        );
    }
    let lines = format!(
        "SELECT l.OrderId, l.LineNo, o.CustomerId FROM dbo.OrderLines AS l INNER JOIN dbo.Orders o ON l.OrderId=o.Id WHERE o.CustomerId IN ({INPUT}) ORDER BY l.OrderId, l.LineNo"
    );
    assert!(compile_catalog_typed(&mapping, &lines, &args).is_ok());
    assert!(compile_catalog_typed(&mapping, lines.trim_end_matches(", l.LineNo"), &args).is_err());
}

#[test]
fn compatible_queries_and_shape_rejections_keep_their_routes() {
    let old_lists = [
        customers("c.RegionId NOT IN (10, NULL)"),
        customers("c.RegionId IN (10, NULL)"),
        customers("c.Id IN (SELECT o.CustomerId FROM dbo.Orders o)"),
        customers("c.RegionId IS NULL"),
        "SELECT Id,DATEPART(year,Published) AS Y FROM dbo.Products ORDER BY Id".to_owned(),
    ];
    for sql in old_lists {
        let before = compile_catalog(&OLD, &sql, &[]);
        let after = compile_catalog(&LAB, &sql, &[]);
        match (before, after) {
            (Ok(a), Ok(b)) => {
                assert_eq!(a.sql, b.sql);
                assert_eq!(a.catalog, b.catalog);
            }
            (Err(a), Err(b)) => assert_eq!(a, b),
            _ => panic!("route changed for {sql}"),
        }
    }
}
