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
    let repeated = vec!["@p"; 33].join(",");
    assert!(
        compile_catalog(
            &LAB,
            &customers(&format!("c.Id IN ({repeated})")),
            &[("@p".into(), Some(1))]
        )
        .is_err()
    );
    let literal = vec!["1"; 32].join(",");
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
