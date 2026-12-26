use super::*;
use posql_core::Kind;

const LAB: &str = include_str!("../../../posql-catalog/src/lab.toml");
const KEY: &str = "SELECT [c].[Id], [c].[Name] FROM [dbo].[Customers] AS [c] WHERE [c].[Id] = @id";
const TAKE: &str = "SELECT TOP(@p) [c].[Id] FROM [dbo].[Customers] AS [c] ORDER BY [c].[Id]";
const SKIP: &str = "SELECT [c].[Id] FROM [dbo].[Customers] AS [c] ORDER BY [c].[Id]
                    OFFSET @p ROWS FETCH NEXT @p1 ROWS ONLY";

fn compile(sql: &str, params: &[(&str, Option<i32>)]) -> Result<QueryPlan> {
    let catalog = CatalogSnapshot::parse(LAB).unwrap();
    let params: Vec<_> = params.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect();
    compile_catalog(&catalog, sql, &params)
}

#[test]
fn r01_resolves_typed_projection_without_a_result_row() {
    let catalog = CatalogSnapshot::parse(LAB).unwrap();
    let plan = compile(KEY, &[("@ID", None)]).unwrap();
    assert_eq!(plan.mapping_version, CATALOG_MAPPING_VERSION);
    assert_eq!(
        plan.source,
        Source::Catalog {
            table_id: catalog.table("dbo", "Customers").unwrap().id,
            digest: catalog.digest(),
        }
    );
    assert_eq!(
        plan.sql,
        r#"SELECT t0."customer_id" AS "v0", t0."customer_name" AS "v1" FROM ONLY "public"."customers" AS t0 WHERE t0."customer_id" = $1::integer LIMIT 1001"#
    );
    assert_eq!(plan.params, [None]);
    assert_eq!(
        plan.columns,
        [
            Column {
                name: "Id".into(),
                kind: Kind::Int,
                nullable: false
            },
            Column {
                name: "Name".into(),
                kind: Kind::NVarChar,
                nullable: true
            },
        ]
    );
    let other = compile(KEY, &[("@id", Some(2))]).unwrap();
    assert_eq!(plan.sql, other.sql);
    assert_eq!(other.params, [Some(2)]);
}

#[test]
fn r02_top_is_checked_for_each_request_even_with_identical_sql() {
    for n in [0, 1, 3, 1000] {
        let plan = compile(TAKE, &[("@p", Some(n))]).unwrap();
        assert_eq!(plan.params, [Some(n)]);
        assert!(
            plan.sql
                .ends_with(r#" ORDER BY t0."customer_id" ASC LIMIT $1::integer"#)
        );
    }
    for n in [None, Some(-1), Some(1001)] {
        assert!(compile(TAKE, &[("@p", n)]).is_err());
    }
}

#[test]
fn r03_offset_fetch_binds_in_source_order_and_checks_both_domains() {
    for (skip, take) in [(0, 1), (7, 3), (10, 5), (i32::MAX, 1000)] {
        let plan = compile(SKIP, &[("@P1", Some(take)), ("@p", Some(skip))]).unwrap();
        assert!(plan.sql.ends_with(" LIMIT $2::integer OFFSET $1::integer"));
        assert_eq!(plan.params, [Some(skip), Some(take)]);
    }
    for (skip, take) in [
        (None, Some(1)),
        (Some(-1), Some(1)),
        (Some(1), None),
        (Some(0), Some(0)),
        (Some(1), Some(-1)),
        (Some(1), Some(1001)),
    ] {
        assert!(compile(SKIP, &[("@p", skip), ("@p1", take)]).is_err());
    }
    let repeated = compile(&SKIP.replace("@p1", "@P"), &[("@p", Some(4))]).unwrap();
    assert_eq!(repeated.params, [Some(4)]);
    assert!(
        repeated
            .sql
            .ends_with(" LIMIT $1::integer OFFSET $1::integer")
    );
    let literal = compile(
        "SELECT Id FROM dbo.Customers ORDER BY Id OFFSET 7 ROWS FETCH FIRST 2 ROWS ONLY;",
        &[],
    )
    .unwrap();
    assert_eq!(literal.params, [Some(7), Some(2)]);
    assert!(
        literal
            .sql
            .ends_with(" LIMIT $2::integer OFFSET $1::integer")
    );
}

#[test]
fn table_and_column_identity_are_data_not_fixed_cases() {
    let config = LAB
        .replace("Regions", "Divisions")
        .replace("region_code", "DivisionCode");
    let catalog = CatalogSnapshot::parse(&config).unwrap();
    let sql = "SELECT TOP 3 d.[Code] AS CodeValue, [D].active Flag
               FROM [DBO].divisions d WHERE D.Id >= 7 ORDER BY d.Id DESC";
    let plan = compile_catalog(&catalog, sql, &[]).unwrap();
    assert_eq!(
        plan.sql,
        r#"SELECT t0."DivisionCode" AS "v0", t0."is_active" AS "v1" FROM ONLY "public"."regions" AS t0 WHERE t0."region_id" >= $2::integer ORDER BY t0."region_id" DESC LIMIT $1::integer"#
    );
    assert_eq!(plan.params, [Some(3), Some(7)]);
    assert_eq!(plan.columns[0].name, "CodeValue");
    assert_eq!(
        plan.columns[1],
        Column {
            name: "Flag".into(),
            kind: Kind::Bit,
            nullable: false
        }
    );
    assert!(compile_catalog(&catalog, "SELECT Code FROM dbo.Regions", &[]).is_err());
    assert!(compile(sql, &[]).is_err());
}

#[test]
fn names_are_scoped_and_constants_and_repeated_names_use_typed_slots() {
    let plan = compile(
        "SELECT TOP (@take) c.Id AS [Key] FROM dbo.Customers c
        WHERE (c.Id > @last AND c.Id <> 7) AND c.RegionId = @LAST
        ORDER BY RegionId DESC, [Key]",
        &[("@last", None), ("@take", Some(3))],
    )
    .unwrap();
    assert_eq!(
        plan.sql,
        r#"SELECT t0."customer_id" AS "v0" FROM ONLY "public"."customers" AS t0 WHERE t0."customer_id" > $2::integer AND t0."customer_id" <> $3::integer AND t0."region_id" = $2::integer ORDER BY t0."region_id" DESC NULLS LAST, t0."customer_id" ASC LIMIT $1::integer"#
    );
    assert_eq!(plan.params, [Some(3), None, Some(7)]);
    let sql =
        "SELECT Customers.Id FROM dbo.Customers WHERE RegionId IS NOT NULL ORDER BY RegionId, Id";
    let plan = compile(sql, &[]).unwrap();
    assert!(plan.sql.ends_with(r#" WHERE t0."region_id" IS NOT NULL ORDER BY t0."region_id" ASC NULLS FIRST, t0."customer_id" ASC LIMIT 1001"#));
}

#[test]
fn rejects_unmapped_ambiguous_out_of_scope_and_untyped_references() {
    for sql in [
        "SELECT secret FROM dbo.Customers",
        "SELECT Id FROM dbo.Customers WHERE secret = 1",
        "SELECT Id FROM dbo.Customers ORDER BY secret",
        "SELECT Id FROM dbo.Customers WHERE customer_id = 1",
        "SELECT Id FROM Customers",
        "SELECT Id FROM public.customers",
        "SELECT Id FROM Sales.dbo.Customers",
        "SELECT Id FROM dbo.Customer",
        "SELECT c.Id FROM dbo.Customers d",
        "SELECT Customers.Id FROM dbo.Customers c",
        "SELECT c.Id FROM dbo.Customers c WHERE Customers.Id = 1",
        "SELECT c.Id FROM dbo.Customers c ORDER BY x.Id",
        "SELECT Id, RegionId AS [ID] FROM dbo.Customers",
        "SELECT RegionId AS Id FROM dbo.Customers ORDER BY Id",
        "SELECT Name FROM dbo.Customers WHERE Name = 1",
        "SELECT Name FROM dbo.Customers ORDER BY Name",
        "SELECT Code FROM dbo.Regions WHERE Active = 1",
        "SELECT Id FROM dbo.Customers WHERE Id = 2147483648",
        "SELECT @id = Id FROM dbo.Customers",
    ] {
        assert!(compile(sql, &[]).is_err(), "{sql}");
    }
}

#[test]
fn rejects_unsupported_clauses_and_partial_or_nondeterministic_paging() {
    for sql in [
        "SELECT Id FROM dbo.Customers; SELECT Id FROM dbo.Regions",
        "SELECT * FROM dbo.Customers",
        "SELECT COUNT(*) FROM dbo.Customers",
        "SELECT Id INTO x FROM dbo.Customers",
        "SELECT Id FROM dbo.Customers WITH (NOLOCK)",
        "SELECT Id FROM dbo.Customers c JOIN dbo.Regions r ON c.Id = r.Id",
        "SELECT Id FROM dbo.Customers WHERE Id = 1 OR Id = 2",
        "SELECT Id FROM dbo.Customers ORDER BY Id NULLS LAST",
        "SELECT Id FROM dbo.Customers ORDER BY Id, Id",
        "SELECT TOP 2 Id FROM dbo.Customers",
        "SELECT TOP 2 Id FROM dbo.Customers ORDER BY RegionId",
        "SELECT TOP 2 PERCENT Id FROM dbo.Customers ORDER BY Id",
        "SELECT TOP 2 WITH TIES Id FROM dbo.Customers ORDER BY Id",
        "SELECT TOP 2 Id FROM dbo.Customers ORDER BY Id OFFSET 1 ROWS FETCH NEXT 1 ROWS ONLY",
        "SELECT Id FROM dbo.Customers LIMIT ALL",
        "SELECT Id FROM dbo.Customers LIMIT 1",
        "SELECT Id FROM dbo.Customers OFFSET 0 ROWS FETCH NEXT 1 ROWS ONLY",
        "SELECT Id FROM dbo.Customers ORDER BY RegionId OFFSET 0 ROWS FETCH NEXT 1 ROWS ONLY",
        "SELECT Id FROM dbo.Customers ORDER BY Id OFFSET 1 ROWS",
        "SELECT Id FROM dbo.Customers ORDER BY Id FETCH NEXT 2 ROWS ONLY",
        "SELECT Id FROM dbo.Customers ORDER BY Id OFFSET 0 FETCH NEXT 2 ROWS ONLY",
        "SELECT Id FROM dbo.Customers ORDER BY Id OFFSET 1 ROWS FETCH NEXT 0 ROWS ONLY",
        "SELECT Id FROM dbo.Customers ORDER BY Id OFFSET 1 ROWS FETCH NEXT 2",
        "SELECT Id FROM dbo.Customers ORDER BY Id OFFSET 1 ROWS FETCH 2 ROWS ONLY",
        "SELECT Id FROM dbo.Customers ORDER BY Id OFFSET 1 ROWS FETCH NEXT 2 ROWS WITH TIES",
        "DELETE FROM dbo.Customers",
    ] {
        assert!(compile(sql, &[]).is_err(), "{sql}");
    }
}

#[test]
fn binder_and_statement_limits_include_literal_slots() {
    for sql in [KEY, TAKE, SKIP] {
        assert!(compile(sql, &[]).is_err());
    }
    assert!(compile(KEY, &[("@id", Some(1)), ("@ID", Some(2))]).is_err());
    assert!(compile(KEY, &[("@id", Some(1)), ("@x", Some(2))]).is_err());
    let fields: Vec<_> = (0..33).map(|i| format!("Id AS C{i}")).collect();
    let select = |n| format!("SELECT {} FROM dbo.Customers", fields[..n].join(","));
    assert!(compile(&select(32), &[]).is_ok());
    assert!(compile(&select(33), &[]).is_err());
    let predicate = |n| {
        format!(
            "SELECT Id FROM dbo.Customers WHERE {}",
            vec!["Id > 0"; n].join(" AND ")
        )
    };
    assert_eq!(compile(&predicate(32), &[]).unwrap().params.len(), 32);
    assert!(compile(&predicate(33), &[]).is_err());
    assert!(
        compile(
            &format!("SELECT Id FROM dbo.Customers {}", " ".repeat(8192)),
            &[]
        )
        .is_err()
    );
    assert!(
        compile(
            &format!(
                "SELECT Id FROM dbo.Customers WHERE {}Id=1{}",
                "(".repeat(20),
                ")".repeat(20)
            ),
            &[]
        )
        .is_err()
    );
}

#[test]
fn paging_requires_every_component_of_a_mapped_key() {
    let config = LAB
        .replace("primary_key = [101]", "primary_key = [101,103]")
        .replace(
            r#"column = "region_id", pg = "int4", tds = "int", nullable = true"#,
            r#"column = "region_id", pg = "int4", tds = "int", nullable = false"#,
        );
    let catalog = CatalogSnapshot::parse(&config).unwrap();
    let sql = "SELECT TOP 1 c.Name FROM dbo.Customers c ORDER BY c.Id";
    assert!(compile_catalog(&catalog, sql, &[]).is_err());
    let plan = compile_catalog(&catalog, &format!("{sql}, c.RegionId DESC"), &[]).unwrap();
    assert!(
        plan.sql
            .ends_with(r#"ORDER BY t0."customer_id" ASC, t0."region_id" DESC LIMIT $1::integer"#)
    );
}

#[test]
fn client_aliases_and_physical_names_are_independent() {
    let config = LAB
        .replace(
            r#"["public", "customers"]"#,
            r#"['Sales.lab', 'Buyer "records"']"#,
        )
        .replace(r#"column = "customer_id""#, r#"column = 'Column"Id'"#);
    let catalog = CatalogSnapshot::parse(&config).unwrap();
    let sql = "SELECT sourceA.Id AS LabelA FROM dbo.Customers AS sourceA ORDER BY LabelA";
    let first = compile_catalog(&catalog, sql, &[]).unwrap();
    let second = compile_catalog(
        &catalog,
        &sql.replace("sourceA", "sourceB")
            .replace("LabelA", "LabelB"),
        &[],
    )
    .unwrap();
    assert_eq!(
        first.sql,
        r#"SELECT t0."Column""Id" AS "v0" FROM ONLY "Sales.lab"."Buyer ""records""" AS t0 ORDER BY t0."Column""Id" ASC LIMIT 1001"#
    );
    assert_eq!(first.sql, second.sql);
    assert_eq!(first.columns[0].name, "LabelA");
    assert_eq!(second.columns[0].name, "LabelB");
}

#[test]
fn mixed_paging_and_predicates_keep_rpc_and_literal_slots_distinct() {
    let sql = "SELECT dbo.Customers.Id FROM dbo.Customers WHERE -2 < Id AND @id >= Id
               ORDER BY Id OFFSET @skip ROW FETCH NEXT @take ROW ONLY";
    let plan = compile(
        sql,
        &[("@take", Some(2)), ("@skip", Some(7)), ("@id", Some(7))],
    )
    .unwrap();
    assert_eq!(plan.params, [Some(-2), Some(7), Some(7), Some(2)]);
    assert!(plan.sql.ends_with(r#"WHERE $1::integer < t0."customer_id" AND $2::integer >= t0."customer_id" ORDER BY t0."customer_id" ASC LIMIT $4::integer OFFSET $3::integer"#));
    assert!(
        compile(
            &sql.replace("@id", "7"),
            &[("@take", Some(2)), ("@skip", Some(7)), ("@id", Some(7))]
        )
        .is_err()
    );
    for malformed in ["@@take", "[@take]", ":take", "@9", "?", "@take + 1"] {
        assert!(
            compile(
                &SKIP.replace("@p1", malformed),
                &[("@p", Some(1)), (malformed, Some(2))]
            )
            .is_err(),
            "{malformed}"
        );
    }
}
