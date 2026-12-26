use super::*;
use posql_core::{ComputeOp, Value};

const V3: &str = include_str!("../../../posql-catalog/src/lab-v3.toml");

fn typed(sql: &str, params: &[(&str, Kind)]) -> Result<QueryPlan> {
    let catalog = CatalogSnapshot::parse(V3)?;
    let values: Vec<_> = params
        .iter()
        .map(|(n, k)| (n.to_string(), BindValue::new(*k, Value::Null).unwrap()))
        .collect();
    compile_catalog_typed(&catalog, sql, &values)
}

// Captured from EF Core 10.0.6 with CreateDbCommand. No execution of the
// provider or dependency on the docs package is needed to test the compiler.
const R07: &str = "SELECT [p].[Id], [p].[Sku], [p].[Tier], [p].[Stock], [p].[Active]
FROM [dbo].[Products] AS [p]
WHERE [p].[Sku] = @sku
ORDER BY [p].[Id]";
const R08: &str = "SELECT [p].[Id], [p].[Price], [p].[Active]
FROM [dbo].[Products] AS [p]
WHERE [p].[Price] >= @min AND [p].[Active] = @flag
ORDER BY [p].[Id]";
const R09: &str = "SELECT [p].[Id], [p].[Published], [p].[Updated]
FROM [dbo].[Products] AS [p]
WHERE [p].[Published] >= @from AND [p].[Updated] < @before
ORDER BY [p].[Id]";
const R10: &str =
    "SELECT [p].[Id], [p].[ExternalId], [p].[Tag], COALESCE([p].[Tag], @fallback) AS [Effective]
FROM [dbo].[Products] AS [p]
WHERE [p].[ExternalId] = @guid
ORDER BY [p].[Id]";
const R11: &str = "SELECT [p].[Id]
FROM [dbo].[Products] AS [p]
WHERE [p].[Id] IN (@ids1, @ids2, @ids3) AND ([p].[Tier] = @tier OR [p].[Active] IS NULL)
ORDER BY [p].[Id]";
const R12: &str = "SELECT [p].[Id], CAST([p].[Id] AS bigint) AS [Wide], COALESCE([p].[Stock], @unit) AS [Quantity], CASE
    WHEN [p].[Active] = CAST(1 AS bit) THEN 1
    ELSE 0
END AS [State]
FROM [dbo].[Products] AS [p]
WHERE [p].[Id] <= @n
ORDER BY [p].[Id]";
const R13: &str = "SELECT [p].[Id], [p].[Label]
FROM [dbo].[Products] AS [p]
WHERE [p].[Label] = @label
ORDER BY [p].[Id]";
const R14: &str = "SELECT [p].[Id], [p].[Weight], [p].[Ratio]
FROM [dbo].[Products] AS [p]
WHERE [p].[Weight] <= @max AND [p].[Ratio] >= @lower
ORDER BY [p].[Id]";

#[test]
fn ef_core_captured_commands_get_native_widths_and_deterministic_metadata() {
    use Kind::*;
    let price = Decimal {
        precision: 12,
        scale: 2,
    };
    let binary = VarBinary(16);
    type Shape<'a> = (&'a str, &'a [(&'a str, Kind)], &'a [Kind]);
    let cases: &[Shape<'_>] = &[
        (
            R07,
            &[("@sku", BigInt)],
            &[Int, BigInt, TinyInt, SmallInt, Bit],
        ),
        (R08, &[("@flag", Bit), ("@min", price)], &[Int, price, Bit]),
        (
            R09,
            &[("@before", DateTime2(3)), ("@from", Date)],
            &[Int, Date, DateTime2(3)],
        ),
        (
            R10,
            &[("@guid", Guid), ("@fallback", binary)],
            &[Int, Guid, binary, binary],
        ),
        (
            R11,
            &[
                ("@tier", TinyInt),
                ("@ids3", Int),
                ("@ids1", Int),
                ("@ids2", Int),
            ],
            &[Int],
        ),
        (
            R12,
            &[("@n", Int), ("@unit", SmallInt)],
            &[Int, BigInt, SmallInt, Int],
        ),
        (R13, &[("@label", NVarCharN(80))], &[Int, NVarCharN(80)]),
        (
            R14,
            &[("@max", Real), ("@lower", Float)],
            &[Int, Real, Float],
        ),
    ];
    for &(sql, params, cols) in cases {
        let plan = typed(sql, params).unwrap_or_else(|e| panic!("{sql}: {e}"));
        assert_eq!(
            plan.columns.iter().map(|c| c.kind).collect::<Vec<_>>(),
            cols
        );
        assert!(
            plan.sql
                .ends_with(" ORDER BY t0.\"product_id\" ASC LIMIT 1001")
        );
        assert!(!plan.sql.contains('@'));
        assert!(
            plan.catalog
                .as_ref()
                .unwrap()
                .dependencies
                .contains(&(0, 301))
        );
        assert_eq!(plan.sql, typed(sql, params).unwrap().sql);
        let upgraded =
            CatalogSnapshot::parse(include_str!("../../../posql-catalog/src/lab-v4.toml")).unwrap();
        let inputs = params
            .iter()
            .map(|(name, kind)| {
                (
                    name.to_string(),
                    BindValue::new(*kind, Value::Null).unwrap(),
                )
            })
            .collect::<Vec<_>>();
        let v4 = compile_catalog_typed(&upgraded, sql, &inputs).unwrap();
        assert_eq!(v4.sql, plan.sql);
        assert_eq!(v4.columns, plan.columns);
    }
}

#[test]
fn projection_binds_precede_predicates_and_origins_track_only_local_inputs() {
    let plan = typed(
        R10,
        &[("@guid", Kind::Guid), ("@fallback", Kind::VarBinary(16))],
    )
    .unwrap();
    let spec = plan.catalog.unwrap();
    assert_eq!(spec.params[0].kind(), Kind::VarBinary(16));
    assert_eq!(spec.params[1].kind(), Kind::Guid);
    assert!(plan.sql.contains("COALESCE(t0.\"tag\", $1::bytea)"));
    assert_eq!(
        spec.outputs[3],
        OutputOrigin::Computed {
            op: ComputeOp::Coalesce,
            kind: Kind::VarBinary(16),
            nullable: true,
            columns: vec![(0, 310)],
            slots: vec![1],
        }
    );
    let plan = typed(R12, &[("@n", Kind::Int), ("@unit", Kind::SmallInt)]).unwrap();
    let spec = plan.catalog.unwrap();
    assert_eq!(spec.params[0].kind(), Kind::SmallInt);
    assert_eq!(
        spec.params[1],
        BindValue::new(Kind::Bit, Value::Bit(true)).unwrap()
    );
    assert_eq!(
        spec.params[2..],
        [
            BindValue::Int(Some(1)),
            BindValue::Int(Some(0)),
            BindValue::Int(None)
        ]
    );
    assert_eq!(spec.dependencies, [(0, 301), (0, 304), (0, 305)]);
    assert_eq!(
        spec.outputs[3],
        OutputOrigin::Computed {
            op: ComputeOp::Case,
            kind: Kind::Int,
            nullable: false,
            columns: vec![(0, 305)],
            slots: vec![2, 3, 4],
        }
    );
    assert!(plan.columns[2].nullable);
    assert!(!plan.columns[1].nullable);
    assert!(
        plan.sql
            .contains(" = ($2::boolean)::boolean THEN $3::integer ELSE $4::integer")
    );
}

#[test]
fn catalog_nocount_requires_exactly_one_unquoted_command() {
    use crate::catalog_nocount;
    use posql_core::SessionCommand::SetNoCount;
    assert_eq!(
        catalog_nocount(" \nSET NoCount On; "),
        Some(SetNoCount(true))
    );
    assert_eq!(catalog_nocount("set nocount off"), Some(SetNoCount(false)));
    for sql in [
        "SET NOCOUNT ON; SELECT Id FROM dbo.Products",
        "SET NOCOUNT ON; SET NOCOUNT OFF",
        "SET [NOCOUNT] ON",
        "SET NOCOUNT ON /* comment */",
        "SET NOCOUNT 1",
        "SELECT @@VERSION",
        "SELECT DB_NAME()",
        "SELECT",
        "éé",
        &format!("SET NOCOUNT ON{}", " ".repeat(8192)),
    ] {
        assert_eq!(catalog_nocount(sql), None);
    }
}

#[test]
fn dapper_typed_commands_resolve_the_same_queries_as_ef() {
    use Kind::*;
    let cases = [
        (
            R07,
            "SELECT Id,Sku,Tier,Stock,Active FROM dbo.Products WHERE Sku=@sku ORDER BY Id",
            &[("@sku", BigInt)][..],
        ),
        (
            R08,
            "SELECT Id,Price,Active FROM dbo.Products WHERE Price>=@min AND Active=@flag ORDER BY Id",
            &[
                (
                    "@min",
                    Decimal {
                        precision: 12,
                        scale: 2,
                    },
                ),
                ("@flag", Bit),
            ][..],
        ),
        (
            R09,
            "SELECT Id,Published,Updated FROM dbo.Products WHERE Published>=@from AND Updated<@before ORDER BY Id",
            &[("@from", Date), ("@before", DateTime2(3))][..],
        ),
        (
            R10,
            "SELECT Id,ExternalId,Tag,COALESCE(Tag,@fallback) AS Effective FROM dbo.Products WHERE ExternalId=@guid ORDER BY Id",
            &[("@fallback", VarBinary(16)), ("@guid", Guid)][..],
        ),
        (
            R11,
            "SELECT Id FROM dbo.Products WHERE Id IN (@ids1,@ids2,@ids3) AND (Tier=@tier OR Active IS NULL) ORDER BY Id",
            &[
                ("@ids1", Int),
                ("@ids2", Int),
                ("@ids3", Int),
                ("@tier", TinyInt),
            ][..],
        ),
        (
            R12,
            "SELECT Id,CAST(Id AS bigint) AS Wide,COALESCE(Stock,@unit) AS Quantity,CASE WHEN Active=CAST(1 AS bit) THEN 1 ELSE 0 END AS State FROM dbo.Products WHERE Id<=@n ORDER BY Id",
            &[("@unit", SmallInt), ("@n", Int)][..],
        ),
        (
            R13,
            "SELECT Id,Label FROM dbo.Products WHERE Label=@label ORDER BY Id",
            &[("@label", NVarCharN(80))][..],
        ),
        (
            R14,
            "SELECT Id,Weight,Ratio FROM dbo.Products WHERE Weight<=@max AND Ratio>=@lower ORDER BY Id",
            &[("@max", Real), ("@lower", Float)][..],
        ),
    ];
    for (ef, sql, params) in cases {
        let plan = typed(sql, params).unwrap_or_else(|e| panic!("{sql}: {e}"));
        assert_eq!(plan, typed(ef, params).unwrap());
    }
}

#[test]
fn compact_less_than_does_not_erase_whitespace_or_qualifiers() {
    let sql = "SELECT Id FROM dbo.Products WHERE Id<@p";
    let params = [("@p", Kind::Int)];
    let expected = typed("SELECT Id FROM dbo.Products WHERE Id < @p", &params).unwrap();
    assert_eq!(typed(sql, &params).unwrap(), expected);
    for bad in [
        "<@ p",
        "<@/*skip*/p",
        "<@[p]",
        "<@@p",
        "<@p.other",
        "<@",
        "<@1",
    ] {
        assert!(typed(&sql.replace("<@p", bad), &params).is_err(), "{bad}");
    }
    assert!(typed(sql, &[]).is_err());
    assert!(typed(sql, &[("@p", Kind::Guid)]).is_err());
}

#[test]
fn filter_dependencies_include_non_projected_columns_and_join_keys() {
    let sql = "SELECT COUNT(*) FROM dbo.Products WHERE Tier BETWEEN @n AND 255 OR Tag IS NULL";
    let plan = typed(sql, &[("@n", Kind::TinyInt)]).unwrap();
    let spec = plan.catalog.unwrap();
    assert_eq!(spec.dependencies, [(0, 303), (0, 310)]);
    assert_eq!(spec.outputs, [OutputOrigin::CountStar]);
    let sql = "SELECT r.Code FROM dbo.Customers c LEFT JOIN dbo.Regions r ON r.Id=c.RegionId WHERE c.Id>0 ORDER BY c.Id";
    let plan = typed(sql, &[]).unwrap();
    assert_eq!(
        plan.catalog.unwrap().dependencies,
        [(1, 202), (0, 103), (1, 201), (0, 101)]
    );
    assert!(plan.columns[0].nullable);
    let sql = "SELECT Sku FROM dbo.Products WHERE (Tier = @n OR Tier IS NULL) AND Active IS NOT NULL ORDER BY Id";
    assert_eq!(
        typed(sql, &[("@n", Kind::TinyInt)])
            .unwrap()
            .catalog
            .unwrap()
            .dependencies,
        [(0, 302), (0, 303), (0, 305), (0, 301)]
    );
}

#[test]
fn groups_not_in_and_between_preserve_three_valued_sql_logic() {
    let q = |p: &str| typed(&format!("SELECT Id FROM dbo.Products WHERE {p}"), &[]).unwrap();
    let first = q("(Id = 1 OR Stock IS NULL) AND Active IS NOT NULL");
    let second = q("Id = 1 OR (Stock IS NULL AND Active IS NOT NULL)");
    assert_ne!(first.sql, second.sql);
    assert!(first.sql.contains(r#"WHERE ((t0."product_id" = $1::integer OR t0."stock" IS NULL) AND t0."is_active" IS NOT NULL)"#));
    assert!(second.sql.contains(r#"WHERE (t0."product_id" = $1::integer OR (t0."stock" IS NULL AND t0."is_active" IS NOT NULL))"#));
    let plan = q("Id NOT IN (1, NULL) OR NOT (Stock BETWEEN -32768 AND 32767)");
    assert!(
        plan.sql
            .contains(r#"t0."product_id" NOT IN ($1::integer, $2::integer)"#)
    );
    assert!(
        plan.sql
            .contains(r#"NOT ((t0."stock")::integer BETWEEN $3::integer AND $4::integer)"#)
    );
    assert_eq!(
        plan.catalog.unwrap().params,
        [
            BindValue::Int(Some(1)),
            BindValue::Int(None),
            BindValue::Int(Some(-32768)),
            BindValue::Int(Some(32767))
        ]
    );
    let null = q("Sku IN (NULL)");
    assert_eq!(null.catalog.unwrap().params[0].kind(), Kind::BigInt);
    assert!(
        q("Id NOT BETWEEN -2147483648 AND 2147483647")
            .sql
            .contains("NOT BETWEEN")
    );
}

#[test]
fn checked_casts_conditional_branches_and_additive_types_are_explicit() {
    let sql = "SELECT CONVERT(bigint, Id) AS Wide, CAST(Tier AS smallint) AS RankN,
        ISNULL(Stock,Tier) AS Fallback, COALESCE(Stock, 0) AS N,
        CASE WHEN Active IS NULL THEN CAST(NULL AS int) ELSE Tier END AS Flag,
        Stock + Tier AS Amount, Sku - Id AS Distance, CAST(Price AS decimal(8,1)) AS Cost
        FROM dbo.Products";
    let plan = typed(sql, &[]).unwrap();
    assert_eq!(
        plan.columns
            .iter()
            .map(|c| (c.kind, c.nullable))
            .collect::<Vec<_>>(),
        [
            (Kind::BigInt, false),
            (Kind::SmallInt, false),
            (Kind::SmallInt, false),
            (Kind::Int, false),
            (Kind::Int, true),
            (Kind::Int, true),
            (Kind::BigInt, false),
            (
                Kind::Decimal {
                    precision: 8,
                    scale: 1
                },
                false
            ),
        ]
    );
    assert!(plan.sql.contains(r#"(t0."price")::numeric(8,1)"#));
    assert!(
        plan.sql
            .contains(r#"((t0."stock")::integer + (t0."tier")::integer)"#)
    );
    assert!(
        plan.sql
            .contains(r#"(t0."sku" - (t0."product_id")::bigint)"#)
    );
    let p = typed(
        "SELECT CAST(@p AS numeric(3,2)) AS Fee FROM dbo.Products",
        &[(
            "@p",
            Kind::Decimal {
                precision: 5,
                scale: 3,
            },
        )],
    )
    .unwrap();
    assert!(p.sql.contains("($1::numeric(5,3))::numeric(3,2)"));
    assert!(p.columns[0].nullable);
}

#[test]
fn shared_parameter_slots_follow_source_order_for_top_select_where_and_paging() {
    let sql = "SELECT TOP (@n) Id + @n AS Total, ISNULL(Stock,@tier) AS Qty FROM dbo.Products
        WHERE Id <= @N AND Tier > @tier ORDER BY Id";
    let catalog = CatalogSnapshot::parse(V3).unwrap();
    let p = compile_catalog_typed(
        &catalog,
        sql,
        &[
            (
                "@tier".to_owned(),
                BindValue::new(Kind::TinyInt, Value::TinyInt(4)).unwrap(),
            ),
            ("@N".to_owned(), BindValue::Int(Some(3))),
        ],
    )
    .unwrap();
    let spec = p.catalog.unwrap();
    assert_eq!(spec.params.len(), 2);
    assert_eq!(spec.params[0], BindValue::Int(Some(3)));
    assert_eq!(p.sql.matches("$1::integer").count(), 3);
    assert_eq!(p.sql.matches("$2::smallint").count(), 2);
    assert!(p.sql.ends_with(" LIMIT $1::integer"));
    let sql = "SELECT Id+1 AS NextId FROM dbo.Products WHERE Id > 2 ORDER BY Id OFFSET 3 ROWS FETCH NEXT 4 ROWS ONLY";
    let p = typed(sql, &[]).unwrap();
    assert!(p.sql.ends_with("LIMIT $4::integer OFFSET $3::integer"));
    assert_eq!(
        p.catalog.unwrap().params,
        (1..=4).map(|n| BindValue::Int(Some(n))).collect::<Vec<_>>()
    );
}

#[test]
fn invalid_or_out_of_scope_expressions_are_rejected_before_emission() {
    for expr in [
        "Id+1",
        "Id+1 AS Cost, Id AS cost",
        "CAST(Id AS smallint) AS N",
        "CONVERT(bigint,Id,1) AS N",
        "TRY_CAST(Sku AS int) AS N",
        "TRY_CONVERT(bigint,Id) AS N",
        "CAST(2 AS bit) AS X",
        "CAST(1 AS bit(2)) AS X",
        "CAST(Price AS decimal(39,1)) AS N",
        "CAST(Price AS numeric(5,6)) AS N",
        "CAST(Price AS money) AS N",
        "Price+Price AS N",
        "Tier / 1 AS N",
        "Id * Id AS N",
        "Weight + Ratio AS N",
        "CASE WHEN Id=1 THEN 1 WHEN Id=2 THEN 2 ELSE 3 END AS N",
        "CASE WHEN Id=1 THEN Hidden ELSE 3 END AS N",
        "CASE Id WHEN 1 THEN 1 ELSE 0 END AS N",
        "CASE WHEN Id=1 THEN 1 END AS N",
        "CASE WHEN Id=1 THEN Tag ELSE Tag END AS N",
        "COALESCE(Stock,0,1) AS N",
        "ISNULL(Stock,0) AS N",
        "COALESCE(Sku,Ratio) AS N",
        "dbo.COALESCE(Stock,Stock) AS N",
        "ISNULL(Tag,Tag) AS N",
        "COUNT(*) OVER () AS N",
        "(SELECT 1) AS N",
        "1 AS N",
    ] {
        let sql = format!("SELECT {expr} FROM dbo.Products");
        assert!(typed(&sql, &[]).is_err(), "{sql}");
    }
    for pred in [
        "1=1",
        "Id=2 OR 1=1",
        "Missing IS NULL",
        "Tag=Tag",
        "ExternalId > ExternalId",
        "Active < Active",
        "Label<>Label",
        "Label = N'Huế'",
        "Label LIKE N'%e%'",
        "Sku = 2147483648",
        "Sku = -2147483649",
        "Updated=Published",
        "Ratio=Weight",
        "Stock IS UNKNOWN",
        "Stock IN (Id,1)",
        "Price IN (1,2)",
        "Sku IN (SELECT Id FROM dbo.Customers)",
        "Id IN (SELECT value FROM OPENJSON('[]'))",
        "Sku BETWEEN 0 AND Stock",
        "NOT EXISTS (SELECT 1)",
        "Id::bigint = 1",
        "Id = 1; SELECT Id FROM dbo.Products",
    ] {
        let sql = format!("SELECT Id FROM dbo.Products WHERE {pred}");
        assert!(typed(&sql, &[]).is_err(), "{sql}");
    }
}

#[test]
fn text_binary_and_decimal_inputs_must_obey_their_individual_policies() {
    assert!(
        typed(
            R10,
            &[("@guid", Kind::Guid), ("@fallback", Kind::VarBinary(15))]
        )
        .is_err()
    );
    assert!(
        typed(
            R08,
            &[
                ("@flag", Kind::Bit),
                (
                    "@min",
                    Kind::Decimal {
                        precision: 12,
                        scale: 3
                    }
                )
            ]
        )
        .is_err()
    );
    assert!(
        typed(
            R09,
            &[("@before", Kind::DateTime2(4)), ("@from", Kind::Date)]
        )
        .is_err()
    );
    assert!(typed(R14, &[("@max", Kind::Float), ("@lower", Kind::Float)]).is_err());
    let p = typed(R13, &[("@label", Kind::NVarCharN(4000))]).unwrap();
    assert!(p.sql.contains("pg_catalog.rtrim($1::text"));
    assert_eq!(p.columns[1].kind, Kind::NVarCharN(80));
    let p = typed(
        "SELECT COALESCE(Label,@x) AS Display FROM dbo.Products",
        &[("@x", Kind::NVarCharN(80))],
    )
    .unwrap();
    assert!(p.sql.contains(r#"COALESCE(t0."label"::text, $1::text)"#));
    for sql in [
        "SELECT COALESCE(Label,@x) AS Display FROM dbo.Products",
        "SELECT COALESCE(Name,@x) AS Display FROM dbo.Customers",
        "SELECT Id FROM dbo.Regions WHERE Code = @x",
        "SELECT COALESCE(Code,@x) AS Display FROM dbo.Regions",
        "SELECT Label FROM dbo.Products WHERE Label <> @x",
    ] {
        assert!(typed(sql, &[("@x", Kind::NVarCharN(50))]).is_err(), "{sql}");
    }
    assert!(typed(R07, &[("@SKU", Kind::BigInt), ("@sku", Kind::BigInt)]).is_err());
    assert!(typed(R07, &[("@SKU", Kind::BigInt), ("@unused", Kind::Int)]).is_err());
    // Inputs remain nullable in metadata irrespective of the first value.
    let sql = "SELECT COALESCE(Stock,@s) AS N FROM dbo.Products";
    let null = typed(sql, &[("@s", Kind::SmallInt)]).unwrap();
    let filled = compile_catalog_typed(
        &CatalogSnapshot::parse(V3).unwrap(),
        sql,
        &[(
            "@s".to_owned(),
            BindValue::new(Kind::SmallInt, Value::SmallInt(4)).unwrap(),
        )],
    )
    .unwrap();
    assert_eq!(null.columns, filled.columns);
    assert_eq!(null.sql, filled.sql);
    assert_eq!(
        null.catalog.unwrap().outputs,
        filled.catalog.unwrap().outputs
    );
}

#[test]
fn format_three_limits_hold_for_lists_slots_columns_and_unparenthesized_trees() {
    let query = |n| {
        format!(
            "SELECT Id FROM dbo.Products WHERE Id IN ({})",
            vec!["1"; n].join(",")
        )
    };
    assert!(typed(&query(16), &[]).is_ok());
    assert!(typed(&query(17), &[]).is_err());
    let q = format!("{} OR Id IN ({})", query(16), vec!["1"; 16].join(","));
    assert_eq!(typed(&q, &[]).unwrap().catalog.unwrap().params.len(), 32);
    assert!(typed(&format!("{q} OR Id=1"), &[]).is_err());
    let q = |n| {
        format!(
            "SELECT {} FROM dbo.Products",
            (0..n)
                .map(|i| format!("Id AS X{i}"))
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    assert!(typed(&q(32), &[]).is_ok());
    assert!(typed(&q(33), &[]).is_err());
    let q = |col, n| format!("SELECT {} AS N FROM dbo.Products", vec![col; n].join("+"));
    assert!(typed(&q("Id", 16), &[]).is_ok());
    assert!(typed(&q("Id", 17), &[]).is_err());
    // Widening int2 columns to int4 adds a level after normalization.
    assert!(typed(&q("Tier", 15), &[]).is_ok());
    assert!(typed(&q("Tier", 16), &[]).is_err());
    assert!(
        typed(
            &format!("SELECT Id FROM dbo.Products {}", " ".repeat(8192)),
            &[]
        )
        .is_err()
    );
    assert!(
        typed(
            &format!(
                "SELECT Id FROM dbo.Products WHERE {}",
                vec!["Id=1"; 65].join(" OR ")
            ),
            &[]
        )
        .is_err()
    );
}

#[test]
fn formatter_requires_unambiguous_names_and_uses_only_reviewed_mappings() {
    let source = V3
        .replace("public", "Tenant.A")
        .replace("is_active", "bool\\\"Column")
        .replace("Products", "Inventory")
        .replace("products", "Shelf.Blue");
    let catalog = CatalogSnapshot::parse(&source).unwrap();
    let sql =
        "SELECT CASE WHEN p.Active IS NULL THEN 1 ELSE 0 END AS HiddenAlias FROM dbo.Inventory p";
    let plan = compile_catalog_typed(&catalog, sql, &[]).unwrap();
    assert!(!plan.sql.contains("HiddenAlias"));
    assert!(!plan.sql.contains("Inventory"));
    assert!(plan.sql.contains(r#"t0."bool""Column""#));
    assert!(plan.sql.contains(r#"FROM ONLY "Tenant.A"."Shelf.Blue""#));
    assert!(compile_catalog_typed(&catalog, &sql.replace("Inventory", "Products"), &[]).is_err());
    assert!(typed("SELECT Id+1 AS Id FROM dbo.Products ORDER BY Id", &[]).is_err());
    let v2 =
        CatalogSnapshot::parse(include_str!("../../../posql-catalog/src/lab-v2.toml")).unwrap();
    for sql in [
        "SELECT Id+1 AS N FROM dbo.Customers",
        "SELECT Id FROM dbo.Customers WHERE Id=1 OR Id=2",
        "SELECT Id FROM dbo.Customers WHERE Id IN (1,2)",
    ] {
        assert!(compile_catalog_typed(&v2, sql, &[]).is_err(), "{sql}");
        assert!(typed(sql, &[]).is_ok(), "{sql}");
    }
}

#[test]
fn bound_expression_nodes_before_and_after_normalization() {
    // 25 occurrences of Tier+Tier cost 5 nodes each after integer
    // promotion. Two plain outputs and ORDER BY use the remaining 3.
    let cols = (0..25)
        .map(|i| format!("Tier+Tier AS X{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let sql = format!("SELECT {cols}, Id, Sku FROM dbo.Products ORDER BY Id");
    assert!(typed(&sql, &[]).is_ok());
    let over = sql.replace("Id, Sku", "Id, Sku, Active");
    assert!(typed(&over, &[]).is_err());
    assert!(typed(&sql.replace("SELECT ", "SELECT TOP(1) "), &[]).is_err());
    // Each plain 11-term int addition has 21 nodes. No widening is
    // involved and the source expression limit is the one enforced.
    let sum = ["Id"; 11].join("+");
    let cols = (0..6)
        .map(|i| format!("{sum} AS X{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let sql = format!("SELECT {cols}, Id, Sku FROM dbo.Products");
    assert!(typed(&sql, &[]).is_ok());
    assert!(typed(&format!("{sql} ORDER BY Id"), &[]).is_err());
}
