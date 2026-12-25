//! Offline PROOF-81 exporter for fixed synthetic requests only. The collector
//! hashes each SQL field byte-for-byte and discards it before writing JSON.
#[path = "../src/workload.rs"]
mod workload;

use posql_compiler::classify;
use posql_core::{Command, MAPPING_VERSION, SALES_MAPPING_VERSION, SqlProfile};

fn main() {
    workload::for_each_sample(|id, profile, sql, inputs| {
        let Ok(Command::Query(plan)) = classify(profile, !inputs.is_empty(), sql, inputs) else {
            panic!("expected a query for {id}");
        };
        let profile = match profile {
            SqlProfile::CustomersV1 => MAPPING_VERSION,
            SqlProfile::SalesV2 => SALES_MAPPING_VERSION,
        };
        // Observe real bind positions without exporting any parameter values.
        let mut names = Vec::new();
        for value in &plan.params {
            let mut matches = inputs.iter().filter(|(_, v)| v == value);
            let (name, _) = matches.next().expect("unknown bind");
            assert!(matches.next().is_none(), "indistinguishable fixture inputs");
            names.push(name.as_str());
        }
        assert!(!plan.sql.contains(['\t', '\r', '\n']));
        println!(
            "{id}\t{profile}\t{}\t{:?}\t{}\t{}",
            plan.mapping_version,
            plan.source,
            names.join(","),
            plan.sql
        );
    });
}
