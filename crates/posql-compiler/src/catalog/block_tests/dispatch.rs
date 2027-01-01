//! One compatibility table for overlapping AST entry points. Check the
//! selected proof, not just whether some planner happened to succeed.
use super::*;
use posql_core::PageDomain;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    Flat,
    Relation,
    Set,
    JoinPage,
    Distinct,
    Wrapper,
    Scoped,
    ExistsPage,
    Read,
    Lookup,
    Blocks,
    Reject,
}

use Route::*;

fn route(result: &Result<QueryPlan>) -> Route {
    let Ok(plan) = result else {
        assert_ne!(result.as_ref().unwrap_err(), &"Invalid T-SQL");
        return Reject;
    };
    let spec = plan.catalog.as_deref().unwrap();
    if spec.blocks.is_some() {
        assert!(
            spec.read.is_none()
                && spec.scoped.is_none()
                && spec.relation.is_none()
                && spec.page.is_none()
                && spec.join.is_none()
        );
        return Blocks;
    }
    if let Some(page) = &spec.page {
        return match page.domain {
            PageDomain::Join => JoinPage,
            PageDomain::Distinct { wrapper: true } => Wrapper,
            PageDomain::Distinct { wrapper: false } => Distinct,
            PageDomain::Exists => ExistsPage,
            PageDomain::UniqueLookup => Lookup,
            _ => panic!("unexpected page {page:?}"),
        };
    }
    if spec.scoped.is_some() {
        Scoped
    } else if spec.read.is_some() {
        Read
    } else if let Some(relation) = &spec.relation {
        if relation.set.is_some() {
            Set
        } else {
            Relation
        }
    } else {
        Flat
    }
}

#[test]
fn dispatch_across_versions_preserves_the_proof_or_explicitly_opens_one_new_path() {
    let cases: &[(&str, Route, Route)] = &[
        (
            "SELECT Id FROM dbo.Orders ORDER BY Id OFFSET 1 ROW FETCH FIRST 1 ROW ONLY",
            Flat,
            Flat,
        ),
        (
            "SELECT o.Id AS OrderId,c.Id AS OwnerId FROM dbo.Orders o JOIN dbo.Customers c ON o.CustomerId=c.Id ORDER BY o.Id",
            Relation,
            Relation,
        ),
        (
            "SELECT Id FROM dbo.Customers UNION ALL SELECT Id FROM dbo.Orders",
            Set,
            Set,
        ),
        (
            "SELECT DISTINCT TOP 2 CustomerId FROM dbo.Orders ORDER BY CustomerId",
            Distinct,
            Distinct,
        ),
        (
            "SELECT TOP 2 d.CustomerId FROM (SELECT DISTINCT q.CustomerId FROM dbo.Orders q) d ORDER BY d.CustomerId",
            Wrapper,
            Wrapper,
        ),
        (
            "SELECT TOP 2 o.CustomerId FROM dbo.Orders o WHERE EXISTS (SELECT 1 FROM dbo.Shipments s WHERE o.Id=s.OrderId) ORDER BY o.Id",
            ExistsPage,
            ExistsPage,
        ),
        (
            "SELECT CASE WHEN EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId=2) THEN CAST(1 AS bit) ELSE CAST(0 AS bit) END",
            Read,
            Read,
        ),
        (
            "SELECT TOP(2) l.OrderId,l.LineNo FROM dbo.OrderLines l WHERE 2=l.LineNo AND (l.OrderId=101)",
            Lookup,
            Lookup,
        ),
        ("SELECT TOP(2) Id FROM dbo.Orders ORDER BY Id", Flat, Flat),
        (
            "WITH W AS (SELECT Id FROM dbo.Orders o) SELECT Id FROM W t",
            Scoped,
            Scoped,
        ),
        (
            "SELECT o.Id FROM dbo.Orders o WHERE EXISTS (SELECT 1 FROM dbo.Shipments s WHERE o.Id=s.OrderId) ORDER BY o.Id",
            Scoped,
            Scoped,
        ),
        (
            "SELECT o.Id AS OrderId, (SELECT COUNT(*) FROM dbo.OrderLines l WHERE l.OrderId=o.Id) AS LineCount FROM dbo.Orders o WHERE o.Id<=105 ORDER BY o.Id",
            Scoped,
            Scoped,
        ),
        (
            "SELECT c.Id,(SELECT COUNT(*) FROM dbo.Orders o WHERE c.Id=o.CustomerId) AS OrderCount FROM dbo.Customers c WHERE c.Id<=4 ORDER BY c.Id",
            Scoped,
            Scoped,
        ),
        // R35–38 intentionally page a joined result, even when a child sorts first.
        (
            "SELECT TOP(3) o.Id AS OrderId,l.LineNo,l.Quantity FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId WHERE o.Id<=105 ORDER BY l.Quantity DESC,o.Id,l.LineNo",
            JoinPage,
            JoinPage,
        ),
        (
            "SELECT c.Id AS CustomerId,o.Id AS OrderId FROM dbo.Customers c LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId WHERE c.Id<=6 ORDER BY o.Id,c.Id OFFSET 1 ROW FETCH NEXT 2 ROWS ONLY",
            JoinPage,
            JoinPage,
        ),
        (
            "SELECT o.Id AS OrderId,p.Id AS PriorId FROM dbo.Orders o LEFT JOIN dbo.Orders p ON o.PreviousOrderId=p.Id ORDER BY p.Id DESC,o.Id OFFSET 1 ROW FETCH NEXT 2 ROWS ONLY",
            JoinPage,
            JoinPage,
        ),
        (
            "SELECT o.Id AS OrderId,l.LineNo,p.Id AS PaymentId FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId LEFT JOIN dbo.Payments p ON o.Id=p.OrderId ORDER BY o.Id,l.LineNo,p.Id OFFSET 1 ROW FETCH NEXT 2 ROWS ONLY",
            JoinPage,
            JoinPage,
        ),
        (SELF_JOIN, Reject, Blocks),
        (OPTIONAL, Reject, Blocks),
        (&TOP.replace("@p", "2"), Reject, Blocks),
        (LINES, Reject, Blocks),
        (
            &FILTERED.replace("@floor", "102").replace("@n", "4"),
            Reject,
            Blocks,
        ),
        (SIBLINGS, Reject, Blocks),
        (&FIRST.replace("@n", "4"), Reject, Blocks),
        (SCALARS, Reject, Blocks),
        (LINE_QTY, Reject, Blocks),
        (
            "SELECT TOP(2) Id FROM dbo.Orders WHERE CustomerId=1",
            Reject,
            Reject,
        ),
        (
            "SELECT Id FROM dbo.Orders ORDER BY Id OFFSET 0 ROWS FETCH NEXT 1 ROW",
            Reject,
            Reject,
        ),
        (
            "SELECT Id FROM dbo.Orders WHERE Id IN (SELECT Id FROM dbo.Products)",
            Reject,
            Reject,
        ),
        (
            "SELECT Id AS K, CustomerId AS k FROM dbo.Orders",
            Reject,
            Reject,
        ),
        (
            "SELECT TOP 1 d.Id FROM (SELECT DISTINCT o.Id,o.CustomerId FROM dbo.Orders o) d ORDER BY d.Id",
            Reject,
            Reject,
        ),
        (
            &SELF_JOIN.replace("ORDER BY cur.Id", "ORDER BY Id"),
            Reject,
            Reject,
        ),
        (&LINE_QTY.replace("TOP(1)", "TOP(2)"), Reject, Reject),
        (
            &LINES.replace("a.Id AS K", "DISTINCT a.Id AS K"),
            Reject,
            Reject,
        ),
        (
            &SCALARS.replace("b.Id DESC", "b.DeliveredDay DESC"),
            Reject,
            Reject,
        ),
    ];
    let v9 =
        CatalogSnapshot::parse(include_str!("../../../../posql-catalog/src/lab-v9.toml")).unwrap();
    for &(sql, v7, v8) in cases {
        let old = compile_catalog(&OLD, sql, &[]);
        let new = compile_catalog(&LAB, sql, &[]);
        assert_eq!(route(&old), v7, "v7 {sql}: {old:?}");
        assert_eq!(route(&new), v8, "v8 {sql}: {new:?}");
        let inherited = compile_catalog(&v9, sql, &[]);
        assert_eq!(route(&inherited), v8, "v9 {sql}: {inherited:?}");
        if let (Ok(a), Ok(b)) = (&new, &inherited) {
            assert_eq!(a.sql, b.sql, "{sql}");
            assert_eq!(a.columns, b.columns);
            assert_eq!(a.catalog, b.catalog);
            assert_ne!(a.source, b.source);
        }
        if let (Ok(a), Ok(b)) = (&old, &new) {
            assert_eq!(a.sql, b.sql, "{sql}");
            assert_eq!(a.columns, b.columns);
            assert_eq!(a.catalog, b.catalog);
            assert_ne!(a.source, b.source);
        }
    }
}
