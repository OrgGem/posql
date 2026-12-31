use super::*;

#[test]
fn limits_on_new_blocks_precede_the_older_statement_ceiling() {
    let chain = |n, repeated| {
        let projection = if repeated {
            "a0.Id,a1.Id,a2.Id"
        } else {
            "a0.Id"
        };
        let mut sql = format!("SELECT {projection} FROM dbo.Orders a0");
        for i in 1..n {
            write!(
                sql,
                " LEFT JOIN dbo.Orders a{i} ON a{i}.Id=a{}.PreviousOrderId",
                i - 1
            )
            .unwrap();
        }
        sql.push_str(" ORDER BY a0.Id");
        sql
    };
    check(&chain(3, true), &[], &[]);
    reject(&chain(4, true));
    let legacy = compile_catalog(&LAB, &chain(6, false), &[]).unwrap();
    assert_eq!(legacy.catalog.unwrap().relation.unwrap().tables.len(), 6);
    reject(&chain(7, false));

    let eight = format!(
        "{},a1.Id,a2.Id,a0.CustomerId,a1.CustomerId,a2.CustomerId,a0.PreviousOrderId,a1.PreviousOrderId",
        chain(3, true)
    );
    check(&eight, &[], &[]);
    reject(&format!("{eight},a2.PreviousOrderId"));
    let width = |n| {
        let mut sql = String::from("SELECT a0.Id,a1.Id");
        for i in 2..n {
            write!(sql, ",a0.CustomerId AS x{i}").unwrap();
        }
        write!(
            sql,
            " FROM {}",
            chain(3, true).split_once(" FROM ").unwrap().1
        )
        .unwrap();
        sql
    };
    assert_eq!(check(&width(32), &[], &[]).columns.len(), 32);
    reject(&width(33));

    check(SCALARS, &[], &[1]);
    reject(&SCALARS.replace(
        "a.Id, (SELECT",
        "a.Id, (SELECT COUNT(*) FROM dbo.Payments p WHERE p.OrderId=a.Id) AS Extra, (SELECT",
    ));
    reject(&LINES.replace(
        "dbo.Orders a",
        "(SELECT TOP 1 z.Id FROM dbo.Orders z ORDER BY z.Id) a",
    ));
    reject(&SCALARS.replace(
        "b.DeliveredDay FROM",
        "(SELECT TOP 1 s.Id FROM dbo.Shipments s WHERE s.OrderId=a.Id ORDER BY s.Id) FROM",
    ));
    let multiple = "SELECT p.Id,a.Id,b.Id FROM dbo.Orders p LEFT JOIN dbo.Shipments a ON a.OrderId=p.Id LEFT JOIN dbo.Payments b ON b.OrderId=p.Id ORDER BY p.Id,a.Id,b.Id";
    reject(multiple);
    check(
        &multiple.replace(
            "dbo.Payments b ON b.OrderId=p.Id",
            "dbo.Customers b ON p.CustomerId=b.Id",
        ),
        &[],
        &[],
    );
}

#[test]
fn budget_spans_child_and_parent_and_charges_connectors_and_join_columns() {
    // Child 3 clauses + 14 comparisons and 13 AND = 58 nodes.
    // Root 6 projections, 3 for ON, 2 sort keys, 15 comparisons and 14 AND = 70.
    let child = ["Id=1"; 14].join(" AND ");
    let outer = ["o.Id=1"; 15].join(" AND ");
    let exact = format!(
        "SELECT p.Id,o.Id,o.CustomerId,o.PreviousOrderId,p.Id AS A,p.Id AS B FROM (SELECT TOP(1) Id FROM dbo.Customers WHERE {child} ORDER BY Id) p LEFT JOIN dbo.Orders o ON o.CustomerId=p.Id WHERE {outer} ORDER BY p.Id,o.Id"
    );
    check(&exact, &[], &[1; 30]);
    let over = exact.replace("AS B FROM", "AS B,p.Id AS C FROM");
    assert!(crate::tokenize(&over).is_ok());
    reject(&over);

    for n in [15, 16] {
        let terms = vec!["cur.Id=1"; n].join(" AND ");
        let sql = SELF_JOIN.replace(" ORDER BY", &format!(" WHERE {terms} ORDER BY"));
        // Left-deep conjunction, then compare and int atom. Depth 16 or 17.
        assert_eq!(compile_catalog(&LAB, &sql, &[]).is_ok(), n == 15);
    }
    let mut budget = Budget::default();
    for _ in 0..128 {
        budget.charge(16).unwrap();
    }
    assert!(budget.charge(16).is_err());
    assert!(Budget::default().charge(17).is_err());
}

#[test]
fn request_and_parser_limits_are_inclusive() {
    let args = (0..32)
        .map(|i| (format!("@p{i}"), Some(1)))
        .collect::<Vec<_>>();
    let padded = format!("{SELF_JOIN:8192}");
    assert!(request_tokens(&padded, &args).is_ok());
    check(&padded, &[], &[]);
    reject(&format!("{padded} "));
    let mut too_many = args;
    too_many.push(("@p32".into(), Some(1)));
    assert!(request_tokens(SELF_JOIN, &too_many).is_err());

    let tokens = "a ".repeat(256);
    assert!(crate::tokenize(&tokens).is_ok());
    assert!(crate::tokenize(&format!("{tokens}a")).is_err());
}

#[test]
fn bounds_are_rechecked_even_if_another_role_accepts_the_same_slot() {
    for (sql, slot, min, max) in [
        (TOP, "@p", 0, 1000),
        (FETCH, "@p", 0, i32::MAX),
        (FETCH, "@p1", 1, 1000),
    ] {
        for value in [
            None,
            Some(-1),
            Some(0),
            Some(1),
            Some(1000),
            Some(1001),
            Some(i32::MAX),
        ] {
            let mut args = vec![(slot.to_owned(), value)];
            if sql == FETCH {
                args.push((if slot == "@p" { "@p1" } else { "@p" }.into(), Some(1)));
            }
            let valid = value.is_some_and(|v| (min..=max).contains(&v));
            assert_eq!(
                compile_catalog(&LAB, sql, &args).is_ok(),
                valid,
                "{sql} {slot} {value:?}"
            );
        }
    }
    let shared = FETCH
        .replace("@p1", "@p")
        .replace("ORDER BY c.Id", "WHERE c.Id>=@p ORDER BY c.Id");
    check(&shared, &[("@p", 1)], &[1]);
    assert!(compile_catalog(&LAB, &shared, &[("@p".into(), Some(0))]).is_err());
    assert!(
        compile_catalog_typed(
            &LAB,
            &shared,
            &[(
                "@p".into(),
                BindValue::new(Kind::SmallInt, posql_core::Value::SmallInt(1)).unwrap()
            )]
        )
        .is_err()
    );
    for invalid in [
        LINES.replace("OFFSET 2 ROWS", "OFFSET 2"),
        LINES.replace("OFFSET 2 ROWS", "OFFSET 2147483648 ROWS"),
        LINES.replace("FETCH NEXT 2", "FETCH NEXT NULL"),
        LINES.replace("FETCH NEXT 2", "FETCH NEXT 1001"),
        LINES.replace("FETCH NEXT 2", "FETCH NEXT (1+1)"),
        LINES.replace("OFFSET 2 ROWS ", ""),
        LINES.replace("OFFSET 2 ROWS FETCH NEXT 2 ROWS ONLY", "LIMIT 2"),
    ] {
        reject(&invalid);
    }
}
