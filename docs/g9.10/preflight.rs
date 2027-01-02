//! Exercise the real format 9 compiler. No SQL is sent to either server here.
use posql_catalog::CatalogSnapshot;
use posql_compiler::compile_catalog_typed;
use posql_core::BindValue;
use serde_json::{Value as Json, json};
use sqlparser::{
    ast::Statement,
    dialect::MsSqlDialect,
    parser::Parser,
    tokenizer::{Token, Tokenizer},
};
use std::collections::BTreeSet;

fn check_links(cases: &[Json]) {
    let flows: Vec<Json> = serde_json::from_str(include_str!("flows.json")).unwrap();
    assert_eq!(flows.len(), 2);
    let mut count = 0;
    let find = |id: &Json| cases.iter().find(|r| r["id"] == *id).unwrap();
    for (i, flow) in flows.iter().enumerate() {
        assert_eq!(flow["id"], format!("F{:02}", i + 9));
        let steps = flow["steps"].as_array().unwrap();
        let links = flow["links"].as_array().unwrap();
        assert_eq!(steps.len(), 4 - i);
        assert_eq!(links.len() + 1, steps.len());
        for (link, pair) in links.iter().zip(steps.windows(2)) {
            assert_eq!((&link["read"], &link["call"]), (&pair[0], &pair[1]));
            let col = link["column"].as_u64().unwrap() as usize;
            let mut seen = BTreeSet::new();
            let distinct = link["distinct"].as_bool().unwrap();
            let values: Vec<_> = find(&pair[0])["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row[col].as_i64().unwrap())
                .filter(|x| !distinct || seen.insert(*x))
                .collect();
            assert!(!values.is_empty());
            assert_eq!(find(&pair[1])["args"], json!([values]));
            count += 1;
        }
    }
    assert_eq!(count, 5);
    eprintln!("F09-10: 7 steps, 5 links (fixture only)");
}

fn check(
    catalog: &CatalogSnapshot,
    id: &str,
    sql: &str,
    params: &[(String, BindValue)],
) -> (bool, usize) {
    let tokens = Tokenizer::new(&MsSqlDialect {}, sql)
        .tokenize()
        .unwrap()
        .iter()
        .filter(|t| !matches!(t, Token::Whitespace(_)))
        .count();
    assert!(sql.len() <= 8192 && tokens <= 256 && params.len() <= 32);
    // A parser rejection would require a different milestone dependency.
    let parsed = Parser::new(&MsSqlDialect {})
        .with_recursion_limit(16)
        .try_with_sql(sql)
        .unwrap()
        .parse_statements()
        .unwrap();
    assert!(matches!(parsed.as_slice(), [Statement::Query(_)]), "{id}");
    let result = match compile_catalog_typed(catalog, sql, params) {
        Ok(plan) => {
            json!({"compiled":true,"columns":plan.columns.len(),"slots":plan.catalog.unwrap().params.len()})
        }
        Err(reason) => json!({"compiled":false,"reason":reason}),
    };
    println!(
        "{}",
        json!({"id":id,"tokens":tokens,"parameters":params.len(),"v9":result})
    );
    (result["compiled"] == true, tokens)
}

fn main() {
    let catalog =
        CatalogSnapshot::parse(include_str!("../../crates/posql-catalog/src/lab-v9.toml")).unwrap();
    assert_eq!((catalog.format(), catalog.tables().len()), (9, 7));
    let input = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let data: Json = serde_json::from_str(include_str!("cases.json")).unwrap();
    let cases = data["cases"].as_array().unwrap();
    assert_eq!((input.lines().count(), cases.len()), (32, 32));
    check_links(cases);
    let mut shapes = BTreeSet::new();
    let (mut total, mut peak, mut accepted) = (0, 0, 0);
    for (i, (case, line)) in cases.iter().zip(input.lines()).enumerate() {
        let cmd: Json = serde_json::from_str(line).unwrap();
        let id = format!("R{}.{:02}", 73 + i / 4, i % 4 + 1);
        assert_eq!(case["id"], id);
        assert_eq!(cmd["id"], id);
        let raw = &case["args"][0];
        let binds = cmd["binds"].as_array().unwrap();
        let params = if i < 12 {
            let mut vs: Vec<_> = raw
                .as_array()
                .unwrap()
                .iter()
                .filter(|n| !n.is_null())
                .cloned()
                .collect();
            if id == "R75.03" {
                assert_eq!(vs.len(), 21);
                vs.resize(30, json!(27));
            }
            assert_eq!(vs.len(), binds.len());
            let prefix = if i < 8 { "nullable" } else { "ids" };
            binds
                .iter()
                .zip(vs)
                .enumerate()
                .map(|(j, (param, v))| {
                    let name = format!("@{prefix}{}", j + 1);
                    assert_eq!(
                        *param,
                        json!({"name":name,"type":"Int","size":0,"precision":0,"scale":0,"value":v})
                    );
                    (
                        name,
                        BindValue::Int(Some(v.as_i64().unwrap().try_into().unwrap())),
                    )
                })
                .collect::<Vec<_>>()
        } else {
            let name = if (20..28).contains(&i) {
                "@nullable"
            } else {
                "@ids"
            };
            let text = raw.to_string();
            assert_eq!(
                cmd["binds"],
                json!([{"name":name,"type":"NVarChar","size":4000,"precision":0,"scale":0,"value":text}])
            );
            vec![(
                name.to_string(),
                BindValue::NVarChar {
                    units: 4000,
                    value: Some(text),
                },
            )]
        };
        total += params.len();
        let sql = cmd["sql"].as_str().unwrap();
        shapes.insert(sql.to_owned());
        let (ok, tokens) = check(&catalog, &id, sql, &params);
        peak = peak.max(tokens);
        accepted += usize::from(ok);
    }
    assert_eq!((shapes.len(), total), (16, 64));
    eprintln!("EF: {accepted}/32 compiled on v9, 16 shapes, 64 binds, peak {peak} tokens");
    let extra: Vec<Json> = serde_json::from_str(include_str!("tsql.json")).unwrap();
    assert_eq!(extra.len(), 10);
    let mut native = 0;
    for (i, case) in extra.iter().enumerate() {
        let id = format!("T910.{:02}", i + 1);
        assert_eq!(case["id"], id);
        let params = case["binds"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| {
                (
                    format!("@{k}"),
                    BindValue::NVarChar {
                        units: 4000,
                        value: Some(v.to_string()),
                    },
                )
            })
            .collect::<Vec<_>>();
        native += usize::from(check(&catalog, &id, case["sql"].as_str().unwrap(), &params).0);
    }
    eprintln!("T910: {native}/10 compiled on v9");
}
