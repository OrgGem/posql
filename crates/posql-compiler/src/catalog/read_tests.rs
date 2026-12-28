use super::{CatalogSnapshot, compile_catalog, compile_catalog_typed};
use posql_core::{BindValue, ComputeOp, Kind, OutputOrigin, ReadOp};

const V7: &str = include_str!("../../../posql-catalog/src/lab-v7.toml");
const V6: &str = include_str!("../../../posql-catalog/src/lab-v6.toml");

#[test]
fn empty_and_padded_collections_retain_all_sources_and_distinct_slots() {
    let lab = CatalogSnapshot::parse(V7).unwrap();
    let old = CatalogSnapshot::parse(V6).unwrap();
    let empty = "SELECT Id,RegionId FROM dbo.Customers WHERE 0 = 1 ORDER BY Id";
    let plan = compile_catalog(&lab, empty, &[]).unwrap();
    let spec = plan.catalog.unwrap();
    assert_eq!(
        spec.params,
        [BindValue::Int(Some(0)), BindValue::Int(Some(1))]
    );
    assert_eq!(spec.dependencies, [(0, 101), (0, 103)]);
    assert!(plan.sql.contains("WHERE ($1::integer = $2::integer)"));
    assert!(compile_catalog(&old, empty, &[]).is_err());
    for n in [16, 17, 20, 21] {
        let args: Vec<_> = (1..=n)
            .map(|i| (format!("@ids{i}"), Some(i.min(12))))
            .collect();
        let list = args
            .iter()
            .map(|(s, _)| s.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!("SELECT Id FROM dbo.Customers WHERE Id IN ({list})");
        assert_eq!(compile_catalog(&old, &sql, &args).is_ok(), n <= 16);
        let plan = compile_catalog(&lab, &sql, &args);
        assert_eq!(plan.is_ok(), n <= 20);
        if let Ok(plan) = plan {
            assert_eq!(plan.catalog.unwrap().params.len(), args.len());
        }
        if n > 16 {
            assert!(compile_catalog(&lab, &sql.replace(" IN", " NOT IN"), &args).is_err());
        }
    }
    for sql in [
        "SELECT Id FROM dbo.Customers WHERE Id IN ()",
        "SELECT Id FROM dbo.Customers WHERE 0 = 1 OR Missing = 0",
        "SELECT Id FROM dbo.Missing WHERE 0 = 1",
        "SELECT Id FROM dbo.Customers WHERE 0 = 1; SELECT 1",
    ] {
        assert!(compile_catalog(&lab, sql, &[]).is_err(), "{sql}");
    }
}

#[test]
fn searched_case_uses_one_typed_plan_for_join_filter_and_projection() {
    let lab = CatalogSnapshot::parse(V7).unwrap();
    let code = "CASE WHEN o.PreviousOrderId IS NULL THEN 0 WHEN o.PreviousOrderId < @pivot THEN 1 ELSE 2 END";
    let sql =
        format!("SELECT o.Id,{code} AS Band FROM dbo.Orders o WHERE o.Id <= @n ORDER BY o.Id");
    let args = [("@n".into(), Some(105)), ("@pivot".into(), Some(102))];
    let plan = compile_catalog(&lab, &sql, &args).unwrap();
    let spec = plan.catalog.unwrap();
    assert_eq!(
        spec.params,
        [0, 102, 1, 2, 105].map(|n| BindValue::Int(Some(n)))
    );
    assert_eq!(
        spec.outputs[1],
        OutputOrigin::Computed {
            op: ComputeOp::Case,
            kind: Kind::Int,
            nullable: false,
            columns: vec![(0, 403)],
            slots: vec![1, 2, 3, 4]
        }
    );
    let read = spec.read.unwrap();
    assert!(matches!(&read.nodes[read.outputs[1]].op,ReadOp::Case{arms,..} if arms.len()==2));
    assert!(compile_catalog(&CatalogSnapshot::parse(V6).unwrap(), &sql, &args).is_err());
    let joined = format!(
        "SELECT c.Id,{code} AS Level FROM dbo.Customers c LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId WHERE c.Id IN (@n,@pivot,@n) ORDER BY c.Id,o.Id"
    );
    let spec = compile_catalog(&lab, &joined, &args)
        .unwrap()
        .catalog
        .unwrap();
    assert_eq!(spec.params.len(), 5);
    assert!(spec.dependencies.contains(&(1, 403)));
    assert!(spec.dependencies.contains(&(1, 402)));
    for bad in [
        joined.replace(" ELSE 2", ""),
        joined.replace(" ELSE 2", " ELSE c.Name"),
        joined.replace(" ELSE 2", " ELSE CASE WHEN c.Id=1 THEN 2 ELSE 3 END"),
        joined.replace("o.CustomerId WHERE", "o.CustomerId AND c.Id>0 WHERE"),
    ] {
        assert!(compile_catalog(&lab, &bad, &args).is_err(), "{bad}");
    }
}

#[test]
fn bounded_read_case_budget_and_kind_checks() {
    let lab = CatalogSnapshot::parse(V7).unwrap();
    for n in [4, 5] {
        let sql = format!(
            "SELECT CASE {} ELSE Id END AS Band FROM dbo.Orders",
            "WHEN Id=1 THEN 1 ".repeat(n)
        );
        assert_eq!(compile_catalog(&lab, &sql, &[]).is_ok(), n == 4);
    }
    let sql = "SELECT CASE WHEN Id=1 THEN 0 WHEN Id=2 THEN @v ELSE 2 END AS Band FROM dbo.Orders";
    let bad = BindValue::NVarChar {
        units: 50,
        value: Some("3".into()),
    };
    assert!(compile_catalog_typed(&lab, sql, &[("@v".into(), bad)]).is_err());
    for n in [20, 21] {
        let sql = format!(
            "SELECT CASE {} ELSE 9 END AS Band FROM dbo.Orders WHERE Id IN ({})",
            "WHEN Id=1 THEN 1 ".repeat(4),
            vec!["3"; n].join(",")
        );
        assert_eq!(compile_catalog(&lab, &sql, &[]).is_ok(), n == 20);
    }
}
