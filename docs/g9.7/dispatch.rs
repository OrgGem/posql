//! Distinguish tableless CASE/EXISTS, correlated WHERE and an outer page on the same catalog.
use posql_catalog::CatalogSnapshot;
use posql_compiler::compile_catalog;
use posql_core::{BindValue, Kind, PageDomain, ReadOp};

fn main() {
    let v7 =
        CatalogSnapshot::parse(include_str!("../../crates/posql-catalog/src/lab-v7.toml")).unwrap();
    let bit = "SELECT CASE WHEN EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId=@cid) \
               THEN CAST(1 AS bit) ELSE CAST(0 AS bit) END";
    let correlated = "o.CustomerId FROM dbo.Orders o WHERE EXISTS \
                      (SELECT 1 FROM dbo.Shipments s WHERE o.Id=s.OrderId) ORDER BY o.Id";
    let args = [("@cid".into(), Some(4))];
    let result = compile_catalog(&v7, bit, &args).unwrap();
    assert_eq!(result.columns.len(), 1);
    assert_eq!(result.columns[0].kind, Kind::Bit);
    let spec = result.catalog.unwrap();
    assert!(spec.scoped.is_none() && spec.page.is_none() && spec.relation.is_some());
    let proof = spec.read.unwrap();
    assert!(matches!(
        proof.nodes[proof.outputs[0]].op,
        ReadOp::Exists { .. }
    ));

    for (top, paged) in [("", false), ("TOP(2) ", true)] {
        let result = compile_catalog(&v7, &format!("SELECT {top}{correlated}"), &[]).unwrap();
        let spec = result.catalog.unwrap();
        assert!(spec.scoped.is_some() && spec.relation.is_none() && spec.read.is_none());
        assert_eq!(
            spec.page.map(|p| p.domain),
            paged.then_some(PageDomain::Exists)
        );
    }
    assert!(compile_catalog(&v7, &format!("{bit} FROM dbo.Customers"), &args).is_err());
    assert!(
        compile_catalog(
            &v7,
            &format!(
                "SELECT TOP(2) {}",
                correlated.split(" ORDER").next().unwrap()
            ),
            &[]
        )
        .is_err()
    );

    // Consume all slots already expanded by the provider. The gateway never
    // pads or removes entries. The last eight have distinct parameter names.
    let ids: Vec<_> = (1..=20)
        .map(|i| (format!("@v{i}"), Some(i.min(12))))
        .collect();
    let names: Vec<_> = ids.iter().map(|(name, _)| name.as_str()).collect();
    let sql = format!(
        "SELECT Id FROM dbo.Customers WHERE Id IN ({}) ORDER BY Id",
        names.join(",")
    );
    let projected = compile_catalog(&v7, &sql, &ids).unwrap().catalog.unwrap();
    let expected: Vec<_> = ids
        .iter()
        .map(|(_, value)| BindValue::Int(*value))
        .collect();
    assert_eq!(projected.params, expected);
    println!("PASS three distinct EXISTS routes, two invalid forms, 20 independent IN slots");
}
