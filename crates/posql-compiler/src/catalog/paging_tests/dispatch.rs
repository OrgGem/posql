//! WRAP-96 and SCOPE-96 share a lexical signal but have disjoint AST roots.
use super::*;
use crate::catalog::scoped_tests::R30;

fn unsupported_on_both(sql: &str, args: &[(String, Option<i32>)]) {
    // This is the compiler error mapped to TDS 50001 by the server. Parser
    // errors or missing RPC parameters must not make these cases pass.
    for catalog in [&OLD, &LAB] {
        assert_eq!(
            compile_catalog(catalog, sql, args).unwrap_err(),
            "Unsupported SELECT feature",
            "format {}: {sql}",
            catalog.format()
        );
    }
}

#[test]
fn derived_dispatch_distinguishes_cte_exists_and_an_invalid_wrapper() {
    let cte = "WITH Picks AS (SELECT s.OrderId FROM dbo.Shipments s) SELECT p.OrderId FROM Picks p ORDER BY p.OrderId";
    let exists = format!("SELECT {EXISTS}");
    let wrapper = "SELECT TOP 1 d.Id FROM (SELECT DISTINCT o.Id FROM dbo.Orders o) d ORDER BY d.Id";
    let incomplete = wrapper.replace("o.Id FROM", "o.Id,o.CustomerId FROM");
    for (sql, derived) in [
        (cte, false),
        (exists.as_str(), false),
        (wrapper, true),
        (incomplete.as_str(), true),
    ] {
        let tokens = request_tokens(sql, &[] as &[(String, i32)]).unwrap();
        assert!(resolve::scoped::nested(&tokens));
        let statements = parse(tokens).unwrap();
        let [Statement::Query(query)] = statements.as_slice() else {
            panic!("{sql}")
        };
        assert_eq!(resolve::relational::derived::applies(query), derived);
    }
    for sql in [cte, exists.as_str()] {
        let old = compile_catalog(&OLD, sql, &[]).unwrap();
        let current = compile_catalog(&LAB, sql, &[]).unwrap();
        assert_eq!(current.sql, old.sql);
        assert_eq!(current.catalog, old.catalog);
        let cat = current.catalog.unwrap();
        assert!(cat.scoped.is_some() && cat.relation.is_none() && cat.page.is_none());
    }
    let result = check(wrapper, &[], &[1], " LIMIT $1");
    assert_eq!(page(&result).domain, PageDomain::Distinct { wrapper: true });
    unsupported_on_both(&incomplete, &[]);
}

#[test]
fn hand_written_r40_is_flat_and_w40_only_checks_identity_passthrough() {
    let args = [("@skip", 2), ("@take", 2)];
    let suffix = " OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY";
    let sql = |body: &str| {
        check(
            &format!("{body}{suffix}"),
            &args,
            &[2, 2],
            " LIMIT $2 OFFSET $1",
        )
    };
    let dapper =
        sql("SELECT DISTINCT o.PreviousOrderId FROM dbo.Orders o ORDER BY o.PreviousOrderId");
    let tedious =
        sql("SELECT DISTINCT t.PreviousOrderId FROM dbo.Orders AS t ORDER BY t.PreviousOrderId");
    let wrapped = "SELECT d.PreviousOrderId FROM (SELECT DISTINCT t.PreviousOrderId FROM dbo.Orders AS t) AS d ORDER BY d.PreviousOrderId";
    let w40 = sql(wrapped);
    for direct in [&dapper, &tedious] {
        assert_eq!(page(direct).domain, PageDomain::Distinct { wrapper: false });
        assert_eq!(direct.sql, w40.sql);
        assert_eq!(direct.columns, w40.columns);
    }
    assert_eq!(page(&w40).domain, PageDomain::Distinct { wrapper: true });
    for bad in [
        wrapped.replace("t.PreviousOrderId FROM", "t.PreviousOrderId,t.Id FROM"),
        wrapped.replace(
            "t.PreviousOrderId FROM",
            "t.PreviousOrderId AS OtherId FROM",
        ),
    ] {
        unsupported_on_both(
            &format!("{bad}{suffix}"),
            &[("@skip".into(), Some(2)), ("@take".into(), Some(2))],
        );
    }
}

#[test]
fn two_correlated_exists_remain_legal_only_without_root_paging() {
    let args = [("@n".into(), Some(2))];
    let old = compile_catalog(&OLD, R30, &args).unwrap();
    let current = compile_catalog(&LAB, R30, &args).unwrap();
    assert_eq!(current.sql, old.sql);
    assert_eq!(current.catalog, old.catalog);
    let cat = current.catalog.unwrap();
    assert!(cat.page.is_none());
    assert_eq!(cat.scoped.unwrap().scopes.len(), 3);
    unsupported_on_both(&R30.replacen("SELECT ", "SELECT TOP (1) ", 1), &args);
    unsupported_on_both(&format!("{R30} OFFSET 0 ROWS FETCH NEXT 1 ROW ONLY"), &args);
}
