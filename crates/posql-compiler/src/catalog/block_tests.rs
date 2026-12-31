//! Independent regression and adversarial cases for the format eight boundary.
use super::*;
use std::sync::LazyLock;

const V8: &str = include_str!("../../../posql-catalog/src/lab-v8.toml");
static LAB: LazyLock<CatalogSnapshot> = LazyLock::new(|| CatalogSnapshot::parse(V8).unwrap());
static OLD: LazyLock<CatalogSnapshot> = LazyLock::new(|| {
    CatalogSnapshot::parse(include_str!("../../../posql-catalog/src/lab-v7.toml")).unwrap()
});

#[test]
fn new_format_preserves_unrelated_planners_and_their_rejections() {
    for sql in [
        "SELECT o.Id AS OrderId, (SELECT COUNT(*) FROM dbo.OrderLines l WHERE l.OrderId=o.Id) AS LineCount FROM dbo.Orders o WHERE o.Id<=105 ORDER BY o.Id",
        "SELECT TOP 2 d.CustomerId FROM (SELECT DISTINCT q.CustomerId FROM dbo.Orders q) d ORDER BY d.CustomerId",
        "SELECT TOP 2 o.CustomerId FROM dbo.Orders o WHERE EXISTS (SELECT 1 FROM dbo.Shipments s WHERE o.Id=s.OrderId) ORDER BY o.Id",
        "SELECT CASE WHEN EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId=2) THEN CAST(1 AS bit) ELSE CAST(0 AS bit) END",
        "SELECT TOP(2) l.OrderId,l.LineNo FROM dbo.OrderLines l WHERE 2=l.LineNo AND (l.OrderId=101)",
        "SELECT TOP(3) o.Id AS OrderId,l.LineNo,l.Quantity FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId WHERE o.Id<=105 ORDER BY l.Quantity DESC,o.Id,l.LineNo",
        "WITH W AS (SELECT Id FROM dbo.Orders o) SELECT Id FROM W t",
        "SELECT Id FROM dbo.Customers UNION ALL SELECT Id FROM dbo.Orders",
    ] {
        let old = compile_catalog(&OLD, sql, &[]).unwrap();
        let new = compile_catalog(&LAB, sql, &[]).unwrap();
        assert_eq!(old.sql, new.sql, "{sql}");
        assert_eq!(old.columns, new.columns);
        assert_eq!(old.catalog, new.catalog);
        assert!(new.catalog.as_ref().unwrap().blocks.is_none());
        assert_ne!(old.source, new.source);
    }
    for sql in [
        "SELECT TOP(2) Id FROM dbo.Orders WHERE CustomerId=1",
        "SELECT Id FROM dbo.Orders ORDER BY Id OFFSET 0 ROWS FETCH NEXT 1 ROW",
        "SELECT Id FROM dbo.Orders WHERE Id IN (SELECT Id FROM dbo.Products)",
        "SELECT Id AS K, CustomerId AS k FROM dbo.Orders",
    ] {
        let err = compile_catalog(&OLD, sql, &[]).unwrap_err();
        assert_eq!(compile_catalog(&LAB, sql, &[]).unwrap_err(), err);
    }
}
