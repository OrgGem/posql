use super::*;

fn list(n: usize, term: impl Fn(usize) -> String) -> String {
    (0..n).map(term).collect::<Vec<_>>().join(",")
}

#[test]
fn request_and_token_caps_precede_the_scalar_resolver() {
    let select = list(27, |i| format!("DATEPART(day,Published) AS D{i}"));
    let exact = format!("SELECT {select} FROM dbo.Products AS p WHERE Id=1 ORDER BY Id");
    assert_eq!(
        crate::tokenize(&exact)
            .unwrap()
            .iter()
            .filter(|t| !matches!(t.token, Token::Whitespace(_)))
            .count(),
        256
    );
    query(&exact);
    assert!(crate::tokenize(&format!("{exact} ASC")).is_err());
    reject(&format!("{exact} ASC"));
    let padded = format!("{exact:8192}");
    query(&padded);
    reject(&(padded + " "));
}

#[test]
fn all_constants_and_variables_consume_the_same_slot_budget() {
    let sql = |n, variables| {
        let fields = list(n, |i| {
            if variables {
                format!("Price*@q{i} AS v{i}")
            } else {
                format!("Price*{i} AS v{i}")
            }
        });
        format!("SELECT {fields} FROM dbo.Products ORDER BY Id")
    };
    let exact = sql(32, false);
    let full = query(&exact);
    assert_eq!(full.columns.len(), 32);
    assert_eq!(full.catalog.unwrap().params.len(), 32);
    reject(&sql(33, false));
    reject(&exact.replace("ORDER BY", "WHERE Id=1 ORDER BY"));
    let mut args: Vec<_> = (0..32).rev().map(|i| (format!("@q{i}"), Some(i))).collect();
    let bind = sql(32, true);
    let plan = compile_catalog(&LAB, &bind, &args).unwrap();
    let expected: Vec<_> = (0..32).map(|i| BindValue::Int(Some(i))).collect();
    assert_eq!(plan.catalog.unwrap().params, expected);
    let more = bind.replace("ORDER BY", "WHERE Id=@cap ORDER BY");
    args.push(("@cap".to_owned(), Some(0)));
    assert!(crate::tokenize(&more).is_ok());
    assert!(compile_catalog(&LAB, &more, &args).is_err());
}

#[test]
fn expression_budget_is_global_and_depth_is_bounded_before_descent() {
    let predicate = format!("({})", ["Id=1"; 7].join(" AND "));
    // 28 comparisons, 27 connectors, four explicit groups, one order
    // key, three nodes for addition, and nine direct projections = 128.
    let sql = |n| {
        format!(
            "SELECT Price+Price AS Twice,{} FROM dbo.Products WHERE {} ORDER BY Id",
            list(n, |i| format!("Id AS c{i}")),
            [predicate.as_str(); 4].join(" AND ")
        )
    };
    query(&sql(9));
    assert!(crate::tokenize(&sql(10)).is_ok());
    reject(&sql(10));
    for n in [15, 16] {
        let sql = format!(
            "SELECT Price+Price AS Twice FROM dbo.Products WHERE {} ORDER BY Id",
            vec!["Id=1"; n].join(" AND ")
        );
        assert!(crate::tokenize(&sql).is_ok());
        assert_eq!(compile_catalog(&LAB, &sql, &[]).is_ok(), n == 15);
    }
}

#[test]
fn complete_composite_keys_are_limited_to_eight_order_terms() {
    for n in [8, 9] {
        let mut text = V9.replace(
            "[501, 502]",
            &format!("[{}]", list(n, |i| (800 + i).to_string())),
        );
        for i in 0..n {
            text=text.replace("  { id = 501,", &format!(r#"  {{ id = {}, name = "Key{i}", column = "k{i}", pg = "int4", tds = "int", nullable = false }},
  {{ id = 501,"#,800+i));
        }
        let lab = CatalogSnapshot::parse(&text).unwrap();
        let sql = format!(
            "SELECT LineTotal*Quantity AS Value FROM dbo.OrderLines ORDER BY {}",
            list(n, |i| format!("Key{i}"))
        );
        assert_eq!(compile_catalog(&lab, &sql, &[]).is_ok(), n == 8);
    }
}
