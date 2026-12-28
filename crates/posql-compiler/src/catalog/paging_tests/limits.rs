use super::*;

// Clauses are complete valid reads in each of the four domains, including
// the second syntax for DISTINCT. A failure must be due to the changed input.
fn domains() -> [(&'static str, String); 5] {
    [
        ("SELECT", format!("{INNER} ORDER BY o.Id,l.LineNo")),
        (
            "SELECT",
            "CustomerId,COUNT(*) AS n FROM dbo.Orders GROUP BY CustomerId ORDER BY CustomerId"
                .into(),
        ),
        (
            "SELECT DISTINCT",
            "PreviousOrderId FROM dbo.Orders ORDER BY PreviousOrderId".into(),
        ),
        (
            "SELECT",
            "d.Id FROM (SELECT DISTINCT x.Id FROM dbo.Orders x) d ORDER BY d.Id".into(),
        ),
        ("SELECT", EXISTS.into()),
    ]
}

#[test]
fn every_domain_checks_limit_roles_for_sql_batch_and_rpc() {
    for (select, body) in domains() {
        let top = format!("{select} TOP (@k) {body}");
        let fetch = format!("{select} {body} OFFSET 0 ROWS FETCH NEXT @k ROWS ONLY");
        let skip = format!("{select} {body} OFFSET @k ROW FETCH FIRST 1 ROW ONLY");
        let shared = fetch.replace("OFFSET 0", "OFFSET @k");
        for (sql, min, max) in [
            (&top, 0, 1000),
            (&fetch, 1, 1000),
            (&skip, 0, i32::MAX),
            (&shared, 1, 1000),
        ] {
            for n in [-1, 0, 1, 1000, 1001, i32::MAX] {
                let ok = (min..=max).contains(&n);
                let args = [("@K".into(), Some(n))];
                assert_eq!(
                    compile_catalog(&LAB, sql, &args).is_ok(),
                    ok,
                    "{sql} @k={n}"
                );
                let batch = sql.replace("@k", &n.to_string());
                assert_eq!(compile_catalog(&LAB, &batch, &[]).is_ok(), ok, "{batch}");
            }
            reject(&sql.replace("@k", "2147483648"));
            reject(&sql.replace("@k", "NULL"));
            reject(sql);
            for invalid in [
                vec![("@k".into(), None)],
                vec![("@k".into(), Some(1)), ("@unused".into(), Some(2))],
                vec![("@k".into(), Some(1)), ("@K".into(), Some(1))],
            ] {
                assert!(compile_catalog(&LAB, sql, &invalid).is_err());
            }
            let wrong = BindValue::new(Kind::SmallInt, posql_core::Value::SmallInt(1)).unwrap();
            assert!(compile_catalog_typed(&LAB, sql, &[("@k".into(), wrong)]).is_err());
        }
    }
}

#[test]
fn partial_or_non_tsql_page_clauses_are_rejected_even_on_an_ordered_result() {
    for (select, body) in domains() {
        for bad in ["1 PERCENT", "1 WITH TIES", "(1+1)", "(1) PERCENT WITH TIES"] {
            reject(&format!("{select} TOP {bad} {body}"));
        }
        for suffix in [
            "OFFSET 1 ROW",
            "FETCH FIRST 2 ROWS ONLY",
            "LIMIT 2",
            "OFFSET 0 FETCH NEXT 1 ROW ONLY",
            "OFFSET 0 ROW FETCH NEXT 1 ONLY",
            "OFFSET 0 ROW FETCH 1 ROW ONLY",
            "OFFSET 0 ROWS FETCH NEXT 1 ROW",
            "OFFSET 0 ROW FETCH FIRST 2 ROWS WITH TIES",
            "OFFSET 1+1 ROW FETCH NEXT 2 ROWS ONLY",
        ] {
            reject(&format!("{select} {body} {suffix}"));
        }
        reject(&format!(
            "{select} TOP 1 {body} OFFSET 0 ROWS FETCH NEXT 2 ROWS ONLY"
        ));
        reject(&format!(
            "{select} TOP 1 {}",
            body.split_once(" ORDER BY ").unwrap().0
        ));
    }
}

#[test]
fn shared_page_slots_still_charge_two_nodes_at_the_statement_ceiling() {
    let predicate = ["Id=@k AND Id=@k AND Id=@k"; 10].join(" OR ");
    // 31 comparisons, 30 connectors, 1 projection, 1 group key,
    // 1 sort and 2 bounds = 128. All comparisons share the page slot.
    let sql = format!(
        "SELECT Id FROM dbo.Orders WHERE {predicate} OR Id=@k GROUP BY Id ORDER BY Id OFFSET @k ROWS FETCH NEXT @k ROWS ONLY"
    );
    let args = [("@k".into(), Some(1))];
    let result = compile_catalog(&LAB, &sql, &args).unwrap();
    assert_eq!(result.catalog.unwrap().params.len(), 1);
    let over = sql.replace("SELECT Id", "SELECT Id,COUNT(*) AS n");
    assert!(compile_catalog(&LAB, &over, &args).is_err());
    let exact_top = over
        .replace("SELECT Id", "SELECT TOP (@k) Id")
        .split_once(" OFFSET")
        .unwrap()
        .0
        .to_owned();
    assert!(compile_catalog(&LAB, &exact_top, &args).is_ok());
    let over_top = exact_top.replace("SELECT TOP (@k) Id", "SELECT TOP (@k) Id,Id AS extra");
    assert!(compile_catalog(&LAB, &over_top, &args).is_err());
    for depth in [15, 16] {
        let terms = vec!["Id=@k"; depth].join(" AND ");
        let sql = format!("SELECT DISTINCT TOP 1 Id FROM dbo.Orders WHERE {terms} ORDER BY Id");
        assert_eq!(compile_catalog(&LAB, &sql, &args).is_ok(), depth == 15);
    }
}

#[test]
fn literals_share_the_statement_slot_limit_but_in_lists_are_bounded_separately() {
    for (left, right, ok) in [(16, 14, true), (16, 15, false), (17, 12, false)] {
        let list = |n| vec!["1"; n].join(",");
        let sql = format!(
            "SELECT DISTINCT Id FROM dbo.Orders WHERE Id IN ({}) OR Id IN ({}) ORDER BY Id OFFSET 0 ROWS FETCH NEXT 1 ROW ONLY",
            list(left),
            list(right)
        );
        let plan = compile_catalog(&LAB, &sql, &[]);
        assert_eq!(plan.is_ok(), ok);
        if let Ok(plan) = plan {
            assert_eq!(
                page(&plan).bounds,
                PageBounds::OffsetFetch { skip: 31, take: 32 }
            );
        }
    }
}

#[test]
fn six_occurrences_eight_keys_and_thirty_two_columns_are_distinct_limits() {
    let chain = |n| {
        let mut from = "dbo.Orders a0".to_string();
        let mut order = vec!["a0.Id".to_string()];
        for i in 1..n {
            write!(
                from,
                " JOIN dbo.Orders a{i} ON a{i}.Id=a{}.PreviousOrderId",
                i - 1
            )
            .unwrap();
            order.push(format!("a{i}.Id"));
        }
        format!(
            "SELECT TOP 1 a0.Id FROM {from} ORDER BY {}",
            order.join(",")
        )
    };
    let six = chain(6);
    let eight = format!("{six},a0.CustomerId,a1.PreviousOrderId");
    check(&eight, &[], &[1], " LIMIT $1");
    reject(&format!("{eight},a2.CustomerId"));
    reject(&chain(7));
    for count in [32, 33] {
        let fields = (0..count)
            .map(|i| format!("o.Id AS k{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!("SELECT TOP 1 {}", EXISTS.replace("o.CustomerId", &fields));
        assert_eq!(compile_catalog(&LAB, &sql, &[]).is_ok(), count == 32);
    }
}

#[test]
fn request_byte_and_token_ceilings_are_inclusive() {
    let fields = (0..32)
        .map(|i| format!("o.Id AS k{i}"))
        .collect::<Vec<_>>()
        .join(",")
        .replacen(" AS ", " ", 1);
    let condition = ["o.Id=1"; 6].join(" OR ");
    let sql = format!(
        "SELECT TOP 1 {fields} FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId WHERE {condition} ORDER BY o.Id,l.LineNo"
    );
    let count = crate::tokenize(&sql)
        .unwrap()
        .iter()
        .filter(|t| !matches!(t.token, Token::Whitespace(_)))
        .count();
    assert_eq!(count, 256);
    let padded = format!("{sql:8192}");
    assert!(compile_catalog(&LAB, &padded, &[]).is_ok());
    reject(&format!("{padded} "));
    reject(&format!("{sql};"));
}
