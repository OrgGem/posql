//! Plan-only probe against the locked G9.5 compiler. No network or SQL execution.
use posql_catalog::CatalogSnapshot;
use posql_compiler::compile_catalog;
use serde_json::Value;
use sqlparser::dialect::MsSqlDialect;
use sqlparser::tokenizer::{Token, Tokenizer};
use std::collections::BTreeSet;

fn schedule() {
    let spec: Value = toml::from_str(include_str!("bench.toml")).unwrap();
    let baseline: Value =
        serde_json::from_str(include_str!("../evidence/g9/7aa2d04/g9.5/manifest.json")).unwrap();
    assert_eq!(spec["reference_gateway"], baseline["revision"]);
    assert_eq!(spec["reference_sha256"], baseline["gateway"]);
    assert_eq!(
        spec["comparison_order"],
        serde_json::json!(["AB", "BA", "AB"])
    );
    let mut seconds = [0u64; 7];
    let mut runs = [0u64; 7];
    let mut cells = [0u64; 7];
    let mut profiles = 0;
    for (name, expected) in [
        ("control", [13, 0, 0, 0, 0, 0, 13]),
        ("quick", [3, 12, 21, 27, 30, 30, 30]),
        ("regression", [0, 0, 0, 0, 0, 200, 200]),
        ("full", [0, 0, 0, 0, 0, 0, 358]),
    ] {
        let p = &spec["profiles"][name];
        let mut counts = [0u64; 7];
        for stage in p["stages"].as_array().unwrap() {
            profiles += 1;
            let s = stage.as_u64().unwrap() as usize;
            let mut buckets = BTreeSet::new();
            let mut cases = BTreeSet::new();
            for (client, codes) in p["cases_by_client"].as_object().unwrap() {
                for sessions in p["sessions"].as_array().unwrap() {
                    let users = sessions.as_u64().unwrap();
                    for code in codes.as_array().unwrap() {
                        let key = code.as_str().unwrap();
                        let case = &spec["cases"][key];
                        let base = case["stage"].as_u64().unwrap();
                        if base > s as u64 {
                            continue;
                        }
                        let format = case["format"].as_u64().unwrap();
                        assert_eq!(format, if name == "control" { 5 } else { 6 });
                        assert!(cases.insert((client, users, key)));
                        buckets.insert((client, users, format, base));
                    }
                }
            }
            let n = cases.len() as u64;
            counts[s] = if p["paired"].as_bool().unwrap() {
                cells[s] += n;
                2 * spec["calibration_pairs"].as_u64().unwrap() * buckets.len() as u64 + 7 * n
            } else {
                n
            };
            runs[s] += counts[s];
            seconds[s] += counts[s]
                * (p["warm_seconds"].as_u64().unwrap() + p["measure_seconds"].as_u64().unwrap());
        }
        assert_eq!(counts, expected);
        println!("{name} {counts:?}");
    }
    assert_eq!(profiles, 12);
    assert_eq!(cells[6], 55);
    assert_eq!(runs, [16, 12, 21, 27, 30, 230, 601]);
    assert_eq!(seconds[6], 9705);
    assert_eq!(seconds.iter().sum::<u64>(), 12529);
    println!(
        "BENCH-96 planned: {profiles} profiles, {} steps, {} paired cells at S6",
        runs.iter().sum::<u64>(),
        cells[6]
    );
}

fn main() {
    schedule();
    let catalog =
        CatalogSnapshot::parse(include_str!("../../crates/posql-catalog/src/lab-v5.toml")).unwrap();
    assert_eq!((catalog.format(), catalog.tables().len()), (5, 7));
    let fixture: Value = serde_json::from_str(include_str!("cases.json")).unwrap();
    let inputs = std::fs::read_to_string(
        std::env::args()
            .nth(1)
            .expect("commands.jsonl from linq.cs"),
    )
    .unwrap();
    let mut shapes = BTreeSet::new();
    let mut parameters = 0;
    let mut tokens_max = 0;
    assert_eq!(inputs.lines().count(), 32);
    for (i, line) in inputs.lines().enumerate() {
        let record: Value = serde_json::from_str(line).unwrap();
        let id = record["id"].as_str().unwrap();
        assert_eq!(id, fixture["cases"][i]["id"]);
        let sql = record["Sql"].as_str().unwrap();
        let params: Vec<_> = record["Bindings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                (
                    b["Name"].as_str().unwrap().to_string(),
                    Some(i32::try_from(b["Value"].as_i64().unwrap()).unwrap()),
                )
            })
            .collect();
        let tokens = Tokenizer::new(&MsSqlDialect {}, sql)
            .tokenize()
            .unwrap()
            .into_iter()
            .filter(|t| !matches!(t, Token::Whitespace(_)))
            .count();
        assert!(sql.len() <= 8192 && tokens <= 256);
        tokens_max = tokens_max.max(tokens);
        shapes.insert(sql.to_owned());
        parameters += params.len();
        // Use the actual normalized parser including the FETCH placeholder adapter.
        let error = compile_catalog(&catalog, sql, &params).expect_err("unexpected v5 acceptance");
        assert_eq!(error, "Unsupported SELECT feature", "{id}");
        // Establish that the same catalog supports the underlying unpaged read.
        // R40 also needs the derived SELECT wrapper removed in this control.
        let control = if id.starts_with("R40.") {
            "SELECT DISTINCT o.PreviousOrderId FROM dbo.Orders o ORDER BY o.PreviousOrderId"
                .to_owned()
        } else {
            sql.split("\nOFFSET ")
                .next()
                .unwrap()
                .replacen("TOP(@p) ", "", 1)
        };
        let rest: Vec<_> = params
            .into_iter()
            .filter(|(name, _)| !matches!(name.as_str(), "@p" | "@p1" | "@p2"))
            .collect();
        compile_catalog(&catalog, &control, &rest).unwrap_or_else(|e| panic!("unpaged {id}: {e}"));
    }
    assert_eq!((shapes.len(), parameters), (12, 76));
    println!(
        "PASS v5: 32 unsupported pages, 32 unpaged controls, 12 EF shapes, 76 binds, max {tokens_max} tokens"
    );
}
