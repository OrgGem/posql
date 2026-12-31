//! These variants change logical names, physical names, quoting, IDs, bind
//! values, order, edge direction in the SQL and projection order together.
use super::*;

#[test]
fn all_six_queries_and_counterexamples_follow_the_declared_graph() {
    let text = V8
        .replace(r#""dbo""#, r#""store""#)
        .replace("Orders", "Tickets")
        .replace("OrderLines", "Positions")
        .replace("Customers", "Accounts")
        .replace("Regions", "Zones")
        .replace("Shipments", "Packages")
        .replace("Id", "Key")
        .replace("LineNo", "SequenceNo")
        .replace("Quantity", "Units")
        .replace("DeliveredDay", "Completed")
        .replace(
            r#"physical = ["public", ""#,
            r#"physical = ["My\"shop", "Lab."#,
        )
        .replace(r#"column = ""#, r#"column = "PG \""#);
    let lab = crate::catalog::tests::renumber(&LAB, text);
    let queries: &[(&str, &str, &str, &[i32])] = &[
        (
            "SELECT n.Units,p.K,n.SequenceNo FROM (SELECT t.Key AS K FROM store.Tickets t ORDER BY K DESC OFFSET 3 ROWS FETCH FIRST 1 ROW ONLY) p LEFT JOIN store.Positions n ON p.K=n.OrderKey ORDER BY p.K DESC,n.SequenceNo DESC",
            "n.SequenceNo DESC",
            "n.OrderKey DESC",
            &[3, 1],
        ),
        (
            "SELECT (SELECT TOP (1) x.Completed FROM store.Packages x WHERE x.OrderKey=t.Key ORDER BY x.Completed, x.Key) AS Picked,t.Key,(SELECT COUNT(*) FROM store.Packages x WHERE t.Key=x.OrderKey) AS Size FROM store.Tickets t ORDER BY t.Key DESC",
            "x.OrderKey=t.Key",
            "x.OrderKey=t.Key OR x.Key=1",
            &[1],
        ),
        (
            "SELECT prior.Key,curr.PreviousOrderKey,curr.Key FROM store.Tickets curr LEFT JOIN store.Tickets prior ON curr.PreviousOrderKey=prior.Key ORDER BY curr.Key DESC",
            "prior.Key,curr",
            "Key,curr",
            &[],
        ),
        (
            "SELECT boxes.Done,page.Code,boxes.SortNo FROM (SELECT t.Key AS Code FROM store.Tickets t WHERE t.Key>90 ORDER BY t.Key DESC OFFSET 0 ROWS FETCH FIRST 4 ROWS ONLY) page LEFT JOIN (SELECT t.Completed AS Done,t.Key AS SortNo,t.OrderKey AS Owner FROM store.Packages t WHERE t.Completed<7) boxes ON boxes.Owner=page.Code ORDER BY page.Code DESC,boxes.SortNo",
            "boxes.Done",
            "boxes.Completed",
            &[90, 0, 4, 7],
        ),
        (
            "SELECT (SELECT TOP 1 n.Units FROM store.Positions n WHERE p.Key=n.OrderKey ORDER BY n.SequenceNo DESC) AS Qty,p.Key FROM store.Tickets p ORDER BY p.Key DESC",
            "n.SequenceNo DESC",
            "n.Units DESC",
            &[1],
        ),
        (
            "SELECT z.Active,acct.Key,z.Key,acct.Name FROM store.Accounts acct LEFT JOIN store.Zones z ON acct.RegionKey=z.Key WHERE 7>=acct.Key ORDER BY acct.Key DESC",
            "acct.Key,z.Key",
            "acct.Key AS X,z.Key AS x",
            &[7],
        ),
    ];
    for &(sql, from, to, slots) in queries {
        assert!(compile_catalog(&LAB, sql, &[]).is_err());
        let plan = compile_catalog(&lab, sql, &[]).unwrap_or_else(|e| panic!("{e}: {sql}"));
        assert!(plan.sql.contains(r#""My""shop"."Lab."#));
        assert!(plan.sql.contains(r#"."PG """#));
        assert!(
            !plan.sql.contains("store.")
                && !plan.sql.contains("page.")
                && !plan.sql.contains("boxes.")
        );
        assert!(blocks(&plan).tables.iter().all(|id| *id > 1000));
        let spec = plan.catalog.unwrap();
        assert!(spec.dependencies.iter().all(|&(_, id)| id > 1000));
        assert_eq!(
            spec.params,
            slots
                .iter()
                .map(|&n| BindValue::Int(Some(n)))
                .collect::<Vec<_>>()
        );
        let invalid = sql.replace(from, to);
        assert_ne!(invalid, sql);
        assert!(compile_catalog(&lab, &invalid, &[]).is_err(), "{invalid}");
    }
}

#[test]
fn missing_edges_or_changed_pk_components_are_never_inferred_from_names() {
    let missing = CatalogSnapshot::parse(V8.rsplit_once("[[joins]]").unwrap().0).unwrap();
    assert!(compile_catalog(&missing, SCALARS, &[]).is_err());
    let extra = CatalogSnapshot::parse(&V8.replace("[501, 502]", "[501, 502, 503]")).unwrap();
    for sql in [LINES, LINE_QTY] {
        assert!(compile_catalog(&extra, sql, &[]).is_err());
        let complete = sql
            .replace("ORDER BY d.LineNo", "ORDER BY d.LineNo,d.ProductId")
            .replace(
                "ORDER BY p.K, d.LineNo",
                "ORDER BY p.K, d.LineNo,d.ProductId",
            );
        let plan = compile_catalog(&extra, &complete, &[]).unwrap();
        assert!(plan.catalog.unwrap().dependencies.contains(&(1, 503)));
    }
}
