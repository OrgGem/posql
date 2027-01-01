//! Format 9 probes. These assert the proof and PG SQL independently of rows.
use super::*;
use posql_core::{ComputeOp, Value};
use std::sync::LazyLock;

const V9: &str = include_str!("../../../posql-catalog/src/lab-v9.toml");
static LAB: LazyLock<CatalogSnapshot> = LazyLock::new(|| CatalogSnapshot::parse(V9).unwrap());
static OLD: LazyLock<CatalogSnapshot> = LazyLock::new(|| {
    CatalogSnapshot::parse(include_str!("../../../posql-catalog/src/lab-v8.toml")).unwrap()
});

fn query(sql: &str) -> QueryPlan {
    let args = if sql.contains("@n") {
        vec![("@n".to_owned(), Some(1))]
    } else {
        vec![]
    };
    assert!(compile_catalog(&OLD, sql, &args).is_err(), "{sql}");
    let plan = compile_catalog(&LAB, sql, &args).unwrap_or_else(|e| panic!("{e} for {sql}"));
    let catalog = plan.catalog.as_ref().unwrap();
    assert!(catalog.read.is_some() && catalog.relation.is_some());
    assert!(catalog.page.is_none() && catalog.scoped.is_none() && catalog.blocks.is_none());
    assert_eq!(catalog.outputs.len(), plan.columns.len());
    plan
}

fn reject(sql: &str) {
    assert!(
        compile_catalog(&LAB, sql, &[]).is_err(),
        "unexpected success for {sql}"
    );
}

#[test]
fn date_select_and_filter_use_identical_typed_nodes() {
    let r64 = query(
        "SELECT p.Id, DATEPART(year,p.Published) AS Y, DATEPART(month,p.Published) AS M, DATEPART(day,p.Published) AS D FROM dbo.Products p WHERE p.Id<=@n ORDER BY p.Id",
    );
    assert!(
        r64.columns[1..]
            .iter()
            .all(|c| c.kind == Kind::Int && c.nullable)
    );
    for unit in ["YEAR", "MONTH", "DAY"] {
        assert!(r64.sql.contains(&format!(
            r#"EXTRACT({unit} FROM t0."published_on")::integer"#
        )));
    }
    let r65 = query(
        "SELECT p.Id, CONVERT(date,p.Updated) AS DayValue FROM dbo.Products p WHERE DATEPART(year,p.Updated)=@n ORDER BY p.Id",
    );
    assert_eq!(r65.columns[1].kind, Kind::Date);
    assert!(!r65.columns[1].nullable);
    assert!(
        r65.sql
            .contains(r#"WHERE (EXTRACT(YEAR FROM t0."updated_at")::integer = $1::integer)"#)
    );
    let r66 = query(
        "SELECT Id, DATEDIFF(day,Published,CAST(Updated AS date)) AS Days FROM dbo.Products WHERE Id<=@n ORDER BY Id",
    );
    assert!(
        r66.sql
            .contains(r#"(t0."updated_at"::date::date - t0."published_on"::date)"#)
    );
    assert_eq!(
        r66.catalog.unwrap().outputs[1],
        OutputOrigin::Computed {
            op: ComputeOp::DateDiffDay,
            kind: Kind::Int,
            nullable: true,
            columns: vec![(0, 307), (0, 308)],
            slots: vec![]
        }
    );
}

#[test]
fn date_difference_does_not_reverse_rpc_provenance() {
    let sql = "SELECT DATEDIFF(day,@begin,@end) AS Days FROM dbo.Products WHERE DATEPART(day,@begin)=Id ORDER BY Id";
    let a = BindValue::new(Kind::Date, Value::Null).unwrap();
    let b = BindValue::new(Kind::Date, Value::Date(1)).unwrap();
    let plan = compile_catalog_typed(
        &LAB,
        sql,
        &[("@end".into(), b.clone()), ("@begin".into(), a.clone())],
    )
    .unwrap();
    let spec = plan.catalog.unwrap();
    assert_eq!(spec.params, vec![a, b]);
    assert!(plan.sql.contains("($2::date::date - $1::date::date)"));
    assert!(
        matches!(&spec.outputs[0],OutputOrigin::Computed{slots,nullable:true,..} if slots==&[1,2])
    );
}

#[test]
fn date_grammar_is_closed_and_order_is_required() {
    for expr in [
        "DATEPART(quarter,Updated)",
        "DATEPART([year],Updated)",
        "DATEPART('year',Updated)",
        "DATEPART(year,Price)",
        "DATEPART(year,Published,Updated)",
        "DATEPART(year,Updated) OVER()",
        "dbo.DATEPART(year,Updated)",
        "DATEDIFF(month,Published,Updated)",
        "DATEDIFF(day,Id,Updated)",
        "TRY_CAST(Updated AS date)",
        "CONVERT(date,Updated,101)",
        "CAST(Price AS date)",
        "CAST(Published AS date)",
    ] {
        reject(&format!("SELECT {expr} AS x FROM dbo.Products ORDER BY Id"));
    }
    for tail in [
        "",
        "ORDER BY Stock",
        "ORDER BY Id,Id",
        "ORDER BY Id,Price",
        "ORDER BY x",
        "ORDER BY Id OFFSET 0 ROWS",
        "WHERE Id=1 OR Id=2 ORDER BY Id",
    ] {
        reject(&format!(
            "SELECT DATEPART(year,Updated) AS x FROM dbo.Products {tail}"
        ));
    }
    assert!(
        compile_catalog(
            &LAB,
            "SELECT DATEPART(@unit,Updated) AS y FROM dbo.Products ORDER BY Id",
            &[("@unit".into(), Some(1))]
        )
        .is_err()
    );
}

const fn decimal(precision: u8, scale: u8) -> Kind {
    Kind::Decimal { precision, scale }
}

#[test]
fn exact_decimal_types_and_roles_come_from_operands() {
    let r67 = query("SELECT Id, Price+Price AS Twice FROM dbo.Products WHERE Id<=@n ORDER BY Id");
    assert_eq!(r67.columns[1].kind, decimal(13, 2));
    assert!(!r67.columns[1].nullable);
    assert!(
        r67.sql
            .contains(r#"(t0."price" + t0."price")::numeric(13,2)"#)
    );
    let r68 = query(
        "SELECT Id, Price*Price AS Squared FROM dbo.Products WHERE Id<=@n AND Id<>5 ORDER BY Id",
    );
    assert_eq!(r68.columns[1].kind, decimal(25, 4));
    assert_eq!(
        r68.catalog.unwrap().params,
        [BindValue::Int(Some(1)), BindValue::Int(Some(5))]
    );
    let r70 =
        query("SELECT Id, COALESCE(Amount,0.0) AS Net FROM dbo.Payments WHERE Id<=@n ORDER BY Id");
    assert_eq!(r70.columns[1].kind, decimal(12, 2));
    assert!(!r70.columns[1].nullable);
    assert!(
        r70.sql
            .contains(r#"COALESCE(t0."amount", $1::numeric(1,1))::numeric(12,2)"#)
    );
    assert_eq!(
        r70.catalog.unwrap().params,
        [
            BindValue::new(decimal(1, 1), Value::Decimal(0)).unwrap(),
            BindValue::Int(Some(1))
        ]
    );
}

#[test]
fn arithmetic_composes_but_does_not_infer_from_values() {
    let p = query(
        "SELECT Id,Amount+Amount AS Twice, COALESCE(Amount, CAST(Id AS decimal(12,2))) AS Net, Id*Amount AS A, Amount*Id AS B, COALESCE(Amount,Amount)*Amount AS C FROM dbo.Payments WHERE (Amount+Amount) IS NULL ORDER BY Id",
    );
    assert_eq!(p.columns[1].kind, decimal(13, 2));
    assert!(p.columns[1].nullable);
    assert_eq!(p.columns[2].kind, decimal(12, 2));
    assert!(!p.columns[2].nullable);
    for c in &p.columns[3..5] {
        assert_eq!(c.kind, decimal(23, 2));
        assert!(c.nullable);
    }
    assert_eq!(p.columns[5].kind, decimal(25, 4));
    assert!(p.columns[5].nullable);
    let p = query(
        "SELECT CAST(Id AS decimal(12,2))*Price AS Total FROM dbo.Products WHERE Price+Price<=Price ORDER BY Id",
    );
    assert_eq!(p.columns[0].kind, decimal(25, 4));
    assert!(
        p.sql
            .contains(r#"(t0."product_id"::numeric(12,2) * t0."price")::numeric(25,4)"#)
    );
    assert!(
        p.sql
            .contains(r#"(t0."price" + t0."price")::numeric(13,2) <= t0."price""#)
    );
}

#[test]
fn disallow_lossy_or_unproved_decimal_shapes() {
    for expr in [
        "Price / Price",
        "Price + 1",
        "Price * 1.0",
        "Price + Weight",
        "Price * Ratio",
        "Price * Sku",
        "CAST(Id AS decimal(11,2))",
        "CAST(Id AS decimal(12,3))",
        "CAST(Id AS decimal(18,2))",
        "CAST(Price+Price AS decimal(12,2))",
        "COALESCE(Price,1.0)",
        "COALESCE(Price,0.00)",
        "COALESCE(Price,0.0,0.0)",
        "(Price+Price)*Price",
        "Price*Price+Price*Price",
        "CAST(Id AS decimal(12,2))/Price",
    ] {
        reject(&format!(
            "SELECT {expr} AS Total FROM dbo.Products ORDER BY Id"
        ));
    }
    reject("SELECT Id FROM dbo.Products WHERE Price*Price>Price ORDER BY Id");
    reject("SELECT Id FROM dbo.Products WHERE Price+Price>Id ORDER BY Id");
    reject("SELECT DISTINCT Price+Price AS Amount FROM dbo.Products ORDER BY Id");
    reject("SELECT TOP(1) Price+Price AS Amount FROM dbo.Products ORDER BY Id");
    reject("SELECT Price+Price AS Amount FROM dbo.Products GROUP BY Price ORDER BY Id");
}

const R69: &str = "SELECT l.OrderId,l.LineNo,CAST(l.Quantity AS decimal(12,2))*p.Price AS Total FROM dbo.OrderLines l JOIN dbo.Products p ON l.ProductId=p.Id WHERE l.OrderId<=@n ORDER BY l.OrderId,l.LineNo";
const R71: &str = "SELECT o.Id,p.Id AS PaymentId,COALESCE(p.Amount,0.0) AS Net FROM dbo.Orders o LEFT JOIN dbo.Payments p ON o.Id=p.OrderId WHERE o.Id<=@n ORDER BY o.Id,p.Id";
const R72: &str = "SELECT l.OrderId,l.LineNo,l.LineTotal-p.Price AS Difference FROM dbo.OrderLines l JOIN dbo.Products p ON l.ProductId=p.Id WHERE l.OrderId<=@n AND p.Price+p.Price<=l.LineTotal ORDER BY l.OrderId,l.LineNo";

#[test]
fn fk_projection_filter_and_order_prove_all_dependencies() {
    let p = query(R69);
    assert_eq!(p.columns[2].kind, decimal(25, 4));
    assert!(!p.columns[2].nullable);
    let spec = p.catalog.unwrap();
    assert_eq!(
        spec.dependencies,
        [(0, 501), (0, 502), (0, 504), (1, 306), (0, 503), (1, 301)]
    );
    assert!(
        p.sql
            .contains(r#"(t0."quantity"::numeric(12,2) * t1."price")::numeric(25,4)"#)
    );
    assert_eq!(
        p.sql,
        query(&R69.replace("l.ProductId=p.Id", "p.Id=l.ProductId")).sql
    );
    let p = query(R71);
    assert!(p.columns[1].nullable);
    assert!(!p.columns[2].nullable);
    assert!(p.sql.contains(" LEFT JOIN ONLY "));
    assert!(p.sql.contains(r#"t1."payment_id" ASC NULLS FIRST"#));
    let p = query(R72);
    assert_eq!(p.columns[2].kind, decimal(13, 2));
    assert!(
        p.sql
            .contains(r#"(t0."line_total" - t1."price")::numeric(13,2)"#)
    );
    assert!(
        p.sql
            .contains(r#"(t1."price" + t1."price")::numeric(13,2) <= t0."line_total""#)
    );
}

#[test]
fn scalar_joins_require_unchanged_edges_and_all_multiplying_keys() {
    for sql in [
        R69.replace("ORDER BY l.OrderId,l.LineNo", "ORDER BY l.OrderId"),
        R69.replace("l.ProductId=p.Id", "l.ProductId=p.Id AND l.Quantity=1"),
        R69.replace("l.ProductId=p.Id", "l.OrderId=p.Id"),
        R69.replace("JOIN dbo", "RIGHT JOIN dbo"),
        R71.replace("ORDER BY o.Id,p.Id", "ORDER BY o.Id"),
        R71.replace("SELECT o.Id", "SELECT Id"),
        R71.replace("AS PaymentId", "AS id"),
        R71.replace("LEFT JOIN", "FULL JOIN"),
        R71.replace("WHERE", "JOIN dbo.Orders q ON q.Id=p.OrderId WHERE"),
    ] {
        reject(&sql.replace("@n", "101"));
    }
}

mod composition;
mod limits;

#[test]
fn dispatch_preserves_flat_integer_and_decimal_aggregates() {
    for sql in [
        "SELECT Id,Price FROM dbo.Products WHERE Id<=1 ORDER BY Id",
        "SELECT Id,COALESCE(Amount,Amount) AS Paid FROM dbo.Payments",
        "SELECT Id,Id+Id AS Twice FROM dbo.Products",
        "SELECT CAST(Price AS decimal(8,1)) AS Cost FROM dbo.Products",
        "SELECT COALESCE(SUM(LineTotal),0.0) AS Total FROM dbo.OrderLines",
        "SELECT Id,Id-COALESCE(Stock,0) AS Diff FROM dbo.Products",
    ] {
        let old = compile_catalog(&OLD, sql, &[]).unwrap_or_else(|e| panic!("{e} for {sql}"));
        let new = compile_catalog(&LAB, sql, &[]).unwrap_or_else(|e| panic!("{e} for {sql}"));
        assert_eq!(old.sql, new.sql);
        assert_eq!(old.columns, new.columns);
        assert_eq!(old.catalog, new.catalog);
        assert_ne!(old.source, new.source);
    }
}

#[test]
fn where_only_scalar_selects_the_entire_plan_and_cannot_bypass_validation() {
    use posql_core::ReadOp;
    let sql = "SELECT Id FROM dbo.Products WHERE DATEDIFF(day,Published,Updated)=1 ORDER BY Id";
    let p = query(sql);
    let proof = p.catalog.unwrap().read.unwrap();
    assert!(matches!(proof.nodes[proof.outputs[0]].op, ReadOp::Field(_)));
    assert!(
        proof
            .nodes
            .iter()
            .any(|n| matches!(n.op, ReadOp::DateDiffDay(..)))
    );
    reject(&sql.replace(" ORDER BY Id", ""));
    reject(&sql.replace("day", "month"));
    reject(&sql.replace("SELECT Id", "SELECT TOP(1) Id"));
    let p = query(R72);
    let proof = p.catalog.unwrap().read.unwrap();
    assert!(matches!(
        proof.nodes[proof.outputs[2]].op,
        ReadOp::DecimalSub(..)
    ));
    assert!(
        proof
            .nodes
            .iter()
            .any(|n| matches!(n.op, ReadOp::DecimalAdd(..)))
    );
    reject(
        &R72.replace("@n", "101")
            .replace("l.LineTotal-p.Price", "(p.Price+p.Price)-l.LineTotal"),
    );
}

#[test]
fn nullable_decimal_fallback_in_predicates_preserves_legacy_comparisons() {
    let base = "SELECT Id FROM dbo.Payments WHERE COALESCE(Amount,Amount)";
    for condition in [
        "IS NULL",
        "IS NOT NULL",
        "IS NOT NULL AND Amount = COALESCE(Amount,Amount)",
        "IS NULL AND COALESCE(Amount,Amount) = Amount",
    ] {
        let p = query(&format!("{base} {condition} ORDER BY Id"));
        assert!(p.sql.contains("::numeric(12,2) IS"));
    }
    query("SELECT Id FROM dbo.Payments WHERE (COALESCE(Amount,Amount)) IS NULL ORDER BY Id");
    query(&format!("{base} > Amount+Amount ORDER BY Id"));
    reject(&format!("{base} IS NULL"));
    for suffix in [
        "=Amount",
        "<Amount ORDER BY Id",
        "=COALESCE(Amount,Amount) ORDER BY Id",
    ] {
        let sql = format!("{base}{suffix}");
        let old = compile_catalog(&OLD, &sql, &[]).unwrap();
        let new = compile_catalog(&LAB, &sql, &[]).unwrap();
        assert_eq!(old.sql, new.sql);
        assert_eq!(old.catalog, new.catalog);
    }
    let sql = "SELECT Id FROM dbo.Payments WHERE COALESCE(@a,@b) = @a ORDER BY Id";
    let d = decimal(12, 2);
    let args = [
        ("@a".to_owned(), BindValue::new(d, Value::Null).unwrap()),
        (
            "@b".to_owned(),
            BindValue::new(d, Value::Decimal(1)).unwrap(),
        ),
    ];
    assert!(compile_catalog_typed(&OLD, sql, &args).is_err());
    let plan = compile_catalog_typed(&LAB, sql, &args).unwrap();
    assert!(plan.catalog.unwrap().read.is_some());
}

#[test]
fn parenthesized_fields_keep_their_original_mapping_and_label() {
    let p = query(
        "SELECT (p.Price) AS Cost, ((p.Id)), (p.Label) AS L, DATEPART(year,p.Updated) AS Y FROM dbo.Products p ORDER BY p.Id",
    );
    assert_eq!(p.columns[0].name, "Cost");
    assert_eq!(p.columns[1].name, "Id");
    assert_eq!(p.columns[2].name, "L");
    assert!(matches!(
        p.catalog.unwrap().outputs[0],
        OutputOrigin::Mapped {
            occurrence: 0,
            column_id: 306
        }
    ));
}
