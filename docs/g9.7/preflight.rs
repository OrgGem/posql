//! Inspect actual EF db commands against the G9.6 typed compiler. No TDS or DB I/O.
use posql_catalog::CatalogSnapshot;
use posql_compiler::compile_catalog_typed;
use posql_core::{BindValue, Kind, Value};
use serde_json::{Value as Json, json};
use sqlparser::dialect::MsSqlDialect;
use sqlparser::tokenizer::{Token, Tokenizer};
use std::collections::BTreeSet;

fn parameter(p: &Json) -> (String, BindValue) {
    let details = (&p["size"], &p["precision"], &p["scale"]);
    let v = &p["value"];
    let (kind, value) = match p["type"].as_str().unwrap() {
        "Int" => {
            assert_eq!(details, (&json!(0), &json!(0), &json!(0)));
            (
                Kind::Int,
                Value::Int(v.as_i64().unwrap().try_into().unwrap()),
            )
        }
        "NVarChar" => {
            assert_eq!(details, (&json!(50), &json!(0), &json!(0)));
            (
                Kind::NVarCharN(50),
                Value::Text(v.as_str().unwrap().to_owned()),
            )
        }
        "Decimal" => {
            assert_eq!(details, (&json!(0), &json!(12), &json!(2)));
            let (whole, fraction) = v.as_str().unwrap().split_once('.').unwrap();
            assert_eq!(fraction.len(), 2);
            assert!(fraction.bytes().all(|b| b.is_ascii_digit()));
            let units: i128 = format!("{whole}{fraction}").parse().unwrap();
            (
                Kind::Decimal {
                    precision: 12,
                    scale: 2,
                },
                Value::Decimal(units),
            )
        }
        _ => panic!("unexpected provider type"),
    };
    (
        p["name"].as_str().unwrap().to_string(),
        BindValue::new(kind, value).unwrap(),
    )
}

// The fixture is in application argument order. Provider transformations
// (LIKE escaping, padding, shared parameters) must be visible to the baseline.
fn check_arguments(code: u32, case: &Json, bindings: &[Json]) {
    let mut values = case["args"].as_array().unwrap().clone();
    match code {
        43 => {
            values = values[0].as_array().unwrap().clone();
            if values.len() == 12 {
                values.resize(20, values.last().unwrap().clone());
            }
        }
        44 | 51 => {
            let mut pattern = String::new();
            for c in values[0].as_str().unwrap().chars() {
                if matches!(c, '%' | '_' | '[' | '\\') {
                    pattern.push('\\');
                }
                pattern.push(c);
            }
            pattern.push('%');
            values[0] = json!(pattern);
        }
        48 => values.swap(0, 1),
        49 if values[1] == values[2] => {
            values.pop();
        }
        _ => {}
    }
    let observed: Vec<_> = bindings.iter().map(|p| p["value"].clone()).collect();
    assert_eq!(values, observed, "{}", case["id"]);
}

// Verify the fixture joins between application calls, not only the isolated SQL.
fn workflows(cases: &[Json]) {
    let spec: Json = serde_json::from_str(include_str!("flows.json")).unwrap();
    let flows = spec["flows"].as_array().unwrap();
    assert_eq!(flows.len(), 4);
    let mut families = BTreeSet::new();
    let mut steps = 0;
    for (i, flow) in flows.iter().enumerate() {
        assert_eq!(flow["id"], format!("F{:02}", i + 1));
        let calls = flow["steps"].as_array().unwrap();
        assert_eq!(calls.len(), [4, 4, 4, 5][i]);
        let mut visited = BTreeSet::new();
        assert!(calls.iter().all(|id| visited.insert(id.as_str().unwrap())));
        steps += calls.len();
        for id in calls {
            assert!(cases.iter().any(|c| c["id"] == *id));
            families.insert(&id.as_str().unwrap()[..3]);
        }
        let step = |key: &Json| calls.iter().position(|id| id == key).unwrap();
        let case = |key: &Json| cases.iter().find(|c| c["id"] == *key).unwrap();
        let links = flow["links"].as_array().unwrap();
        assert_eq!(links.len(), [3, 1, 2, 3][i]);
        let mut targets = BTreeSet::new();
        for link in links {
            let index = |key: &str| link[key].as_u64().unwrap() as usize;
            assert!(step(&link["read"]) < step(&link["call"]));
            assert!(targets.insert((step(&link["call"]), index("arg"))));
            let cell = &case(&link["read"])["rows"][index("row")][index("column")];
            assert!(!cell.is_null());
            assert_eq!(cell, &case(&link["call"])["args"][index("arg")]);
        }
    }
    assert_eq!((families.len(), steps), (12, 17));
    eprintln!("PASS fixture links: 4 workflows, 17 steps, 9 links, 12 families");
}

fn main() {
    let catalog =
        CatalogSnapshot::parse(include_str!("../../crates/posql-catalog/src/lab-v6.toml")).unwrap();
    assert_eq!((catalog.format(), catalog.tables().len()), (6, 7));
    let fixture: Json = serde_json::from_str(include_str!("cases.json")).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    let source = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    assert_eq!(cases.len(), 48);
    workflows(cases);
    assert_eq!(source.lines().count(), cases.len());
    let mut shapes = BTreeSet::new();
    let (mut accepted, mut parameters, mut peak) = (0, 0, 0);
    for (index, (case, line)) in cases.iter().zip(source.lines()).enumerate() {
        let record: Json = serde_json::from_str(line).unwrap();
        let code = 43 + (index / 4) as u32;
        let id = format!("R{code}.{:02}", index % 4 + 1);
        assert_eq!(record["id"], id);
        assert_eq!(case["id"], id);
        let sql = record["sql"].as_str().unwrap();
        let binds = record["binds"].as_array().unwrap();
        check_arguments(code, case, binds);
        let params: Vec<_> = binds.iter().map(parameter).collect();
        assert_eq!(
            params
                .iter()
                .map(|(name, _)| name.to_ascii_lowercase())
                .collect::<BTreeSet<_>>()
                .len(),
            params.len()
        );
        let tokens = Tokenizer::new(&MsSqlDialect {}, sql)
            .tokenize()
            .unwrap()
            .into_iter()
            .filter(|t| !matches!(t, Token::Whitespace(_)))
            .count();
        assert!(sql.len() <= 8192 && tokens <= 256 && params.len() <= 32);
        shapes.insert(sql.to_owned());
        parameters += params.len();
        peak = peak.max(tokens);
        let result = match compile_catalog_typed(&catalog, sql, &params) {
            Ok(plan) => {
                accepted += 1;
                json!({"compiled":true,"columns":plan.columns.len(),
                       "slots":plan.catalog.unwrap().params.len()})
            }
            Err(error) => json!({"compiled":false,"reason":error}),
        };
        println!(
            "{}",
            json!({"id":id,"parameters":params.len(),"tokens":tokens,"v6":result})
        );
    }
    assert_eq!((shapes.len(), parameters), (16, 93));
    eprintln!(
        "48 EF commands, 16 shapes, 93 parameters, peak {peak} tokens, {accepted} compiled with v6"
    );
}
