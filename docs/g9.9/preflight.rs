//! Exercise the real format 8 compiler. No SQL is sent to either server here.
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
    let mut used = BTreeSet::new();
    for (i, f) in flows.iter().enumerate() {
        assert_eq!(f["id"], format!("F0{}", i + 7));
        let steps = f["steps"].as_array().unwrap();
        let links = f["links"].as_array().unwrap();
        assert_eq!((steps.len(), links.len()), (4, 3));
        for id in steps {
            assert!(used.insert(id.as_str().unwrap()));
        }
        let find = |id: &Json| cases.iter().find(|r| r["id"] == *id).unwrap();
        for (link, pair) in links.iter().zip(steps.windows(2)) {
            assert_eq!(link["read"], pair[0]);
            assert_eq!(link["call"], pair[1]);
            assert_eq!(link["arg"], 0);
            let expected = find(&pair[0])["rows"]
                .pointer(link["path"].as_str().unwrap())
                .unwrap();
            assert!(expected.is_i64());
            assert_eq!(find(&pair[1])["args"], json!([expected]));
        }
    }
    eprintln!("F07–08: 8 steps, 6 links (fixture only)");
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
        json!({"id":id,"tokens":tokens,"parameters":params.len(),"v8":result})
    );
    (result["compiled"] == true, tokens)
}

fn main() {
    let catalog =
        CatalogSnapshot::parse(include_str!("../../crates/posql-catalog/src/lab-v8.toml")).unwrap();
    assert_eq!((catalog.format(), catalog.tables().len()), (8, 7));
    let input = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let data: Json = serde_json::from_str(include_str!("cases.json")).unwrap();
    let cases = data["cases"].as_array().unwrap();
    assert_eq!((input.lines().count(), cases.len()), (40, 40));
    check_links(cases);
    let sizes: Vec<_> = cases
        .iter()
        .map(|case| case["rows"].as_array().unwrap().len())
        .collect();
    assert_eq!(sizes.iter().sum::<usize>(), 115);
    assert_eq!(sizes.iter().filter(|&&n| n == 0).count(), 10);
    let mut shapes = BTreeSet::new();
    let (mut count, mut peak) = (0, 0);
    for (i, (case, line)) in cases.iter().zip(input.lines()).enumerate() {
        let command: Json = serde_json::from_str(line).unwrap();
        let id = format!("R{}.{:02}", 63 + i / 4, 1 + i % 4);
        assert_eq!(case["id"], id);
        assert_eq!(command["id"], id);
        let n: i32 = case["args"][0].as_i64().unwrap().try_into().unwrap();
        assert_eq!(case["args"], json!([n]));
        assert_eq!(
            command["binds"],
            json!([{"name":"@n","type":"Int","size":0,"precision":0,"scale":0,"value":n}])
        );
        let sql = command["sql"].as_str().unwrap();
        shapes.insert(sql.to_owned());
        let (compiled, tokens) = check(
            &catalog,
            &id,
            sql,
            &[("@n".into(), BindValue::Int(Some(n)))],
        );
        peak = peak.max(tokens);
        assert_eq!(compiled, i < 4);
        count += usize::from(compiled);
    }
    assert_eq!(shapes.len(), 10);
    eprintln!(
        "40 EF commands, 10 shapes, 40 int parameters, peak {peak} tokens, {count} compiled with v8"
    );
    let extra: Vec<Json> = serde_json::from_str(include_str!("tsql.json")).unwrap();
    assert_eq!(extra.len(), 8);
    let mut native = 0;
    for (i, row) in extra.iter().enumerate() {
        let id = format!("T99.{:02}", i + 1);
        assert_eq!(row["id"], id);
        native += usize::from(check(&catalog, &id, row["sql"].as_str().unwrap(), &[]).0);
    }
    assert_eq!(native, 0);
    eprintln!("T99: {native}/8 compiled with v8");
}
