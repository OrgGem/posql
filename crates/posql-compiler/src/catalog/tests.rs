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

const V2: &str = include_str!("../../../posql-catalog/src/lab-v2.toml");
const R04: &str =
    "SELECT [c].[Id] FROM [dbo].[Customers] AS [c] WHERE [c].[Name] = @name ORDER BY [c].[Id]";
const R06: &str = "SELECT c.Id, r.Id AS RegionId, r.Code, r.Active
FROM dbo.Customers AS c LEFT JOIN dbo.Regions AS r ON c.RegionId = r.Id
WHERE c.Id <= @max ORDER BY c.Id";

fn typed(sql: &str, params: &[(&str, BindValue)]) -> Result<QueryPlan> {
    let catalog = CatalogSnapshot::parse(V2).unwrap();
    let params: Vec<_> = params
        .iter()
        .map(|(n, v)| ((*n).to_owned(), v.clone()))
        .collect();
    compile_catalog_typed(&catalog, sql, &params)
}

fn nvarchar(units: u16, s: Option<&str>) -> BindValue {
    BindValue::NVarChar {
        units,
        value: s.map(str::to_owned),
    }
}

#[test]
fn format_two_keeps_r01_r02_r03_plans_with_typed_parameters() {
    for (sql, params) in [
        (KEY, vec![("@id", None)]),
        (TAKE, vec![("@p", Some(2))]),
        (SKIP, vec![("@p1", Some(2)), ("@p", Some(1))]),
    ] {
        let old = compile(sql, &params).unwrap();
        let params: Vec<_> = params
            .iter()
            .map(|(n, v)| (*n, BindValue::Int(*v)))
            .collect();
        let new = typed(sql, &params).unwrap();
        assert!(old.catalog.is_none());
        assert_eq!(new.sql, old.sql);
        assert_eq!(new.columns, old.columns);
        assert!(new.params.is_empty());
        let deps = new.catalog.unwrap();
        assert_eq!(deps.epoch, 1);
        assert_eq!(deps.join, None);
        assert_eq!(
            deps.params,
            old.params
                .into_iter()
                .map(BindValue::Int)
                .collect::<Vec<_>>()
        );
        assert_eq!(deps.outputs.len(), old.columns.len());
    }
    let legacy = CatalogSnapshot::parse(LAB).unwrap();
    assert!(compile_catalog_typed(&legacy, "SELECT Id FROM dbo.Customers", &[]).is_err());
    assert!(compile("SELECT COUNT(*) FROM dbo.Customers", &[]).is_err());
    assert!(compile(R06, &[("@max", Some(1))]).is_err());
}

#[test]
fn r04_validates_utf16_without_truncating_or_changing_data() {
    for arg in [
        nvarchar(1, None),
        nvarchar(1, Some("")),
        nvarchar(1, Some("ế")),
        nvarchar(50, Some("Huế \t  ")),
        nvarchar(50, Some(&"🦀".repeat(25))),
        nvarchar(4000, Some(&"🦀".repeat(2000))),
    ] {
        let plan = typed(R04, &[("@NAME", arg.clone())]).unwrap();
        assert_eq!(plan.catalog.unwrap().params, [arg]);
        assert_eq!(
            plan.sql,
            r#"SELECT t0."customer_id" AS "v0" FROM ONLY "public"."customers" AS t0 WHERE (pg_catalog.rtrim(t0."customer_name"::text, ' ') COLLATE pg_catalog."C") = (pg_catalog.rtrim($1::text, ' ') COLLATE pg_catalog."C") ORDER BY t0."customer_id" ASC LIMIT 1001"#
        );
    }
    for arg in [
        nvarchar(0, None),
        nvarchar(4001, None),
        nvarchar(1, Some("🦀")),
        nvarchar(50, Some("a\0b")),
        nvarchar(50, Some(&"a".repeat(51))),
        BindValue::Int(None),
    ] {
        assert!(typed(R04, &[("@name", arg)]).is_err());
    }
    for op in ["IS NULL", "IS NOT NULL"] {
        let query = format!("SELECT Name FROM dbo.Customers WHERE Name {op}");
        let plan = typed(&query, &[]).unwrap();
        assert!(!plan.sql.contains("rtrim"));
        assert!(
            plan.sql
                .ends_with(&format!("WHERE t0.\"customer_name\" {op} LIMIT 1001"))
        );
        assert!(
            typed(
                &format!("SELECT Code FROM dbo.Regions WHERE Code {op}"),
                &[]
            )
            .is_err()
        );
    }
}

#[test]
fn mixed_bind_order_tracks_first_use_and_repeated_names() {
    let query = "SELECT TOP (@n) Name FROM dbo.Customers WHERE (@name = Name AND Id > 2) AND Name = @Name ORDER BY Id";
    let arg = nvarchar(50, Some("Huế"));
    let plan = typed(
        query,
        &[("@NAME", arg.clone()), ("@N", BindValue::Int(Some(4)))],
    )
    .unwrap();
    assert_eq!(
        plan.catalog.unwrap().params,
        [BindValue::Int(Some(4)), arg, BindValue::Int(Some(2))]
    );
    assert_eq!(plan.sql.matches("$2::text").count(), 2);
    assert!(plan.sql.contains(" > $3::integer"));
    assert!(plan.sql.ends_with(" LIMIT $1::integer"));
    let p = nvarchar(50, Some("a"));
    for query in [
        "SELECT Id FROM dbo.Customers WHERE Name LIKE @p",
        "SELECT Id FROM dbo.Customers WHERE Name <> @p",
        "SELECT Id FROM dbo.Customers WHERE Name >= @p",
        "SELECT Id FROM dbo.Customers WHERE Name = @p ORDER BY Name",
        "SELECT Id FROM dbo.Customers WHERE Name = @p AND Id = @p",
        "SELECT Id FROM dbo.Customers WHERE Name = [@p]",
        "SELECT Id FROM dbo.Regions WHERE Code = @p",
        TAKE,
    ] {
        assert!(typed(query, &[("@p", p.clone())]).is_err(), "{query}");
    }
    assert!(typed(R04, &[]).is_err());
    assert!(typed(R04, &[("@name", p.clone()), ("@NAME", p.clone())]).is_err());
    assert!(typed(R04, &[("@name", p.clone()), ("@unused", p)]).is_err());
    assert!(typed("SELECT Id FROM dbo.Customers WHERE Name = N'Huế'", &[]).is_err());
}

#[test]
fn r05_only_plain_count_star_yields_a_single_computed_column() {
    let plan = typed(
        "SELECT COUNT(*) FROM [dbo].[Customers] AS [c] WHERE [c].[RegionId] = @region",
        &[("@region", BindValue::Int(Some(2)))],
    )
    .unwrap();
    assert_eq!(
        plan.sql,
        r#"SELECT count(*)::integer AS "v0" FROM ONLY "public"."customers" AS t0 WHERE t0."region_id" = $1::integer"#
    );
    assert_eq!(plan.catalog.unwrap().outputs, [OutputOrigin::CountStar]);
    assert_eq!(
        plan.columns,
        [Column {
            name: String::new(),
            kind: Kind::Int,
            nullable: true
        }]
    );
    assert_eq!(
        typed("SELECT count(*) AS Total FROM dbo.Regions", &[])
            .unwrap()
            .columns[0]
            .name,
        "Total"
    );
    for query in [
        "SELECT COUNT(Id) FROM dbo.Customers",
        "SELECT dbo.COUNT(*) FROM dbo.Customers",
        "SELECT COUNT_BIG(*) FROM dbo.Customers",
        "SELECT COUNT(*) OVER () FROM dbo.Customers",
        "SELECT COUNT(*), Id FROM dbo.Customers",
        "SELECT COUNT(DISTINCT Id) FROM dbo.Customers",
        "SELECT DISTINCT COUNT(*) FROM dbo.Customers",
        "SELECT COUNT(*) FROM dbo.Customers GROUP BY Id",
        "SELECT COUNT(*) FROM dbo.Customers ORDER BY Id",
        "SELECT TOP (1) COUNT(*) FROM dbo.Customers ORDER BY Id",
        "SELECT COUNT(*) FROM dbo.Customers c INNER JOIN dbo.Regions r ON c.RegionId = r.Id",
    ] {
        assert!(typed(query, &[]).is_err(), "{query}");
    }
}

#[test]
fn r06_sources_follow_logical_occurrence_and_left_join_extends_nullability() {
    for left in [false, true] {
        let join = if left { "LEFT" } else { "INNER" };
        let sql = R06.replace("LEFT", join);
        let params = [("@max", BindValue::Int(Some(4)))];
        let plan = typed(&sql, &params).unwrap();
        assert_eq!(
            plan.sql,
            format!(
                r#"SELECT t0."customer_id" AS "v0", t1."region_id" AS "v1", t1."region_code" AS "v2", t1."is_active" AS "v3" FROM ONLY "public"."customers" AS t0 {join} JOIN ONLY "public"."regions" AS t1 ON t0."region_id" = t1."region_id" WHERE t0."customer_id" <= $1::integer ORDER BY t0."customer_id" ASC LIMIT 1001"#
            )
        );
        let swapped = sql
            .replace("c.RegionId = r.Id", "r.Id = RegionId")
            .replace("c.", "[cust].")
            .replace("AS c ", "AS [cust] ");
        assert_eq!(typed(&swapped, &params).unwrap(), plan);
        let deps = plan.catalog.unwrap();
        assert_eq!(
            deps.join,
            Some(CatalogJoin {
                table_id: 20,
                from_column: 103,
                to_column: 201,
                left
            })
        );
        assert_eq!(
            deps.outputs,
            [(0, 101), (1, 201), (1, 202), (1, 203)].map(|(occurrence, column_id)| {
                OutputOrigin::Mapped {
                    occurrence,
                    column_id,
                }
            })
        );
        assert_eq!(
            plan.columns
                .iter()
                .map(|c| (c.name.as_str(), c.kind, c.nullable))
                .collect::<Vec<_>>(),
            [
                ("Id", Kind::Int, false),
                ("RegionId", Kind::Int, left),
                ("Code", Kind::NVarChar, left),
                ("Active", Kind::Bit, left)
            ]
        );
    }
    let other = V2
        .replace("\"customers\"", "\"zz_clients\"")
        .replace("\"region_code\"", "\"a_code\"");
    let catalog = CatalogSnapshot::parse(&other).unwrap();
    let plan =
        compile_catalog_typed(&catalog, R06, &[("@max".into(), BindValue::Int(Some(4)))]).unwrap();
    assert!(plan.sql.contains(
        r#"FROM ONLY "public"."zz_clients" AS t0 LEFT JOIN ONLY "public"."regions" AS t1"#
    ));
    assert!(plan.sql.contains(r#"t1."a_code" AS "v2""#));
}

#[test]
fn r06_rejects_unapproved_names_and_relationships_everywhere() {
    for (old, new) in [
        ("LEFT JOIN", "RIGHT JOIN"),
        ("LEFT JOIN", "FULL JOIN"),
        ("c.Id,", "Id,"),
        ("r.Id AS RegionId", "r.Id"),
        ("ORDER BY c.Id", "ORDER BY Id"),
        ("ORDER BY c.Id", "ORDER BY r.Id"),
        ("ORDER BY c.Id", "ORDER BY c.Hidden"),
        ("WHERE c.Id", "WHERE Id"),
        ("WHERE c.Id", "WHERE r.Id"),
        ("WHERE c.Id", "WHERE c.Hidden"),
        ("WHERE c.Id", "WHERE @max"),
        ("WHERE c.Id", "WHERE 1"),
        ("WHERE c.Id", "WHERE 1 = 1 AND c.Id"),
        ("c.RegionId = r.Id", "c.Hidden = r.Id"),
        ("c.RegionId = r.Id", "c.Id = r.Id"),
        ("c.RegionId = r.Id", "c.RegionId = r.Id AND c.Id = 1"),
        ("AS c LEFT", "LEFT"),
        ("AS r ON", "AS C ON"),
        ("Regions", "Customers"),
        ("WHERE", "INNER JOIN dbo.Customers x ON x.Id = r.Id WHERE"),
        ("SELECT", "SELECT TOP (1)"),
    ] {
        let sql = R06.replace(old, new);
        assert_ne!(sql, R06);
        assert!(
            typed(&sql, &[("@max", BindValue::Int(Some(1)))]).is_err(),
            "{sql}"
        );
    }
    let inner = R06.replace("LEFT JOIN", "INNER JOIN");
    assert!(typed(&inner.replace("c.Id <= @max", "1 = 1"), &[]).is_err());
    let reversed = inner.replace("c.Id <= @max", "@max >= c.Id");
    assert!(typed(&reversed, &[("@max", BindValue::Int(Some(1)))]).is_ok());
    // The left-column requirement only applies to JOIN predicates.
    assert!(typed("SELECT Id FROM dbo.Customers WHERE 1 = 1", &[]).is_ok());
    let no_join = V2.split("[[joins]]").next().unwrap();
    let catalog = CatalogSnapshot::parse(no_join).unwrap();
    assert!(
        compile_catalog_typed(&catalog, R06, &[("@max".into(), BindValue::Int(Some(1)))]).is_err()
    );
}

#[test]
fn reload_changes_logical_names_and_epoch_without_remapping_the_physical_column() {
    let first = CatalogSnapshot::parse(V2).unwrap();
    let next = first
        .reload(&V2.replace(
            "name = \"Name\"",
            "name = \"Title\", rename_from = \"Name\"",
        ))
        .unwrap();
    let old = "SELECT Name FROM dbo.Customers";
    let new = "SELECT Title FROM dbo.Customers";
    let a = compile_catalog_typed(&first, old, &[]).unwrap();
    let b = compile_catalog_typed(&next, new, &[]).unwrap();
    assert_eq!(a.sql, b.sql);
    assert_ne!(a.source, b.source);
    assert_eq!(a.catalog.unwrap().epoch, 1);
    assert_eq!(b.catalog.unwrap().epoch, 2);
    assert!(compile_catalog_typed(&first, new, &[]).is_err());
    assert!(compile_catalog_typed(&next, old, &[]).is_err());
}

pub(super) fn renumber(lab: &CatalogSnapshot, mut text: String) -> CatalogSnapshot {
    // Keep logical names, but move every relation and column. A hidden
    // dependency on fixture IDs must not survive this second mapping.
    for table in lab.tables() {
        let id = table.id;
        text = text.replace(&format!("id = {id}\n"), &format!("id = {}\n", id + 1000));
        for column in &table.columns {
            let id = column.id;
            text = text.replace(&format!("id = {id},"), &format!("id = {},", id + 1000));
        }
        let pk = table
            .primary_key
            .iter()
            .map(|id| id + 1000)
            .collect::<Vec<_>>();
        text = text.replace(&format!("{:?}", table.primary_key), &format!("{pk:?}"));
    }
    for (from, to) in lab.joins() {
        for endpoint in [from, to] {
            let moved = endpoint.map(|id| id + 1000);
            text = text.replace(&format!("{endpoint:?}"), &format!("{moved:?}"));
        }
    }
    CatalogSnapshot::parse(&text).unwrap()
}
