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
