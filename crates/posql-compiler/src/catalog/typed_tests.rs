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
