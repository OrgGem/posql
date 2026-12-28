//! Compare typed EF commands to G9.7 before sending anything over TDS.
use posql_catalog::CatalogSnapshot;
use posql_compiler::compile_catalog_typed;
use posql_core::BindValue;
use serde_json::{Value as Json, json};
use sqlparser::{
    dialect::MsSqlDialect,
    tokenizer::{Token, Tokenizer},
};
use std::collections::BTreeSet;

// JSON pointers are relative to the actual list of materialized roots.
fn check_links(cases: &[Json]) {
    let flows: Vec<Json> = serde_json::from_str(include_str!("flows.json")).unwrap();
    assert_eq!(flows.len(), 2);
    let mut families = BTreeSet::new();
    for (n, flow) in flows.iter().enumerate() {
        assert_eq!(flow["id"], format!("F0{}", 5 + n));
        let steps = flow["steps"].as_array().unwrap();
        assert_eq!(steps.len(), 4);
        let find = |key: &Json| cases.iter().find(|c| c["id"] == *key).unwrap();
        let index = |key: &Json| steps.iter().position(|s| s == key).unwrap();
        let mut targets = BTreeSet::new();
        for (i, step) in steps.iter().enumerate() {
            assert!(families.insert(&step.as_str().unwrap()[..3]));
            if i > 0 {
                for arg in 0..find(step)["args"].as_array().unwrap().len() {
                    targets.insert((i, arg));
                }
            }
        }
        let links = flow["links"].as_array().unwrap();
        assert_eq!(links.len(), 4 - n);
        for link in links {
            let (from, to) = (&link["read"], &link["call"]);
            let arg = usize::try_from(link["arg"].as_u64().unwrap()).unwrap();
            assert!(index(from) < index(to) && targets.remove(&(index(to), arg)));
            let value = find(from)["rows"]
                .pointer(link["path"].as_str().unwrap())
                .unwrap();
            assert!(value.is_i64());
            assert_eq!(*value, find(to)["args"][arg]);
        }
        assert!(targets.is_empty());
    }
    eprintln!("F05/F06: 8 steps, 7 linked arguments across 8 families (fixture only)");
}

fn main() {
    let catalog =
        CatalogSnapshot::parse(include_str!("../../crates/posql-catalog/src/lab-v7.toml")).unwrap();
    assert_eq!((catalog.format(), catalog.tables().len()), (7, 7));
    let data: Json = serde_json::from_str(include_str!("cases.json")).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let input = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    assert_eq!(cases.len(), 32);
    check_links(cases);
    assert_eq!(input.lines().count(), cases.len());
    let mut shapes = BTreeSet::new();
    let (mut total, mut accepted, mut peak) = (0, 0, 0);
    for (index, (case, line)) in cases.iter().zip(input.lines()).enumerate() {
        let code = 55 + index / 4;
        let id = format!("R{code}.{:02}", 1 + index % 4);
        let command: Json = serde_json::from_str(line).unwrap();
        assert_eq!(command["id"], id);
        assert_eq!(case["id"], id);
        let sql = command["sql"].as_str().unwrap();
        shapes.insert(sql.to_owned());
        let args = case["args"].as_array().unwrap();
        let expected: &[(&str, usize)] = match code {
            57 => &[("@p", 0)],
            58 => &[("@p", 0), ("@p1", 1)],
            59 => &[("@floor", 1), ("@n", 0)],
            _ => &[("@n", 0)],
        };
        assert_eq!(expected.len(), args.len());
        let observed = command["binds"].as_array().unwrap();
        assert_eq!(observed.len(), expected.len());
        let mut params = Vec::new();
        for (p, &(name, i)) in observed.iter().zip(expected) {
            assert_eq!(
                *p,
                json!({"name":name,"type":"Int","size":0,
                "precision":0,"scale":0,"value":args[i]}),
                "{id}"
            );
            let value = p["value"].as_i64().unwrap().try_into().unwrap();
            params.push((name.to_owned(), BindValue::Int(Some(value))));
        }
        let tokens = Tokenizer::new(&MsSqlDialect {}, sql)
            .tokenize()
            .unwrap()
            .iter()
            .filter(|t| !matches!(t, Token::Whitespace(_)))
            .count();
        assert!(sql.len() <= 8192 && tokens <= 256 && params.len() <= 32);
        total += params.len();
        peak = peak.max(tokens);
        let result = match compile_catalog_typed(&catalog, sql, &params) {
            Ok(plan) => {
                accepted += 1;
                json!({"compiled":true, "columns":plan.columns.len(),
                     "slots":plan.catalog.unwrap().params.len()})
            }
            Err(reason) => json!({"compiled":false,"reason":reason}),
        };
        println!(
            "{}",
            json!({"id":id,"parameters":params.len(),"tokens":tokens,"v7":result})
        );
    }
    assert_eq!((shapes.len(), total), (8, 40));
    eprintln!(
        "32 EF commands, 8 shapes, {total} int parameters, peak {peak} tokens, {accepted} compiled with v7"
    );

    let sql: Vec<Json> = serde_json::from_str(include_str!("tsql.json")).unwrap();
    assert_eq!(sql.len(), 6);
    for (n, item) in sql.iter().enumerate() {
        let id = format!("T98.{:02}", n + 1);
        assert_eq!(item["id"], id);
        let result = compile_catalog_typed(&catalog, item["sql"].as_str().unwrap(), &[])
            .map(|p| p.columns.len());
        let reason = if matches!(n, 2 | 5) {
            "Ambiguous output label"
        } else {
            "Unsupported SELECT feature"
        };
        assert_eq!(result, Err(reason), "{id}");
        eprintln!("{id} v7 {result:?}");
    }
}
