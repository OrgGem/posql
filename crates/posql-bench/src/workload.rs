//! Deterministic lab schedule. The only executable inputs are the checked-in cases.
use super::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SPEC: &str = include_str!("../../../tests/performance/workloads/g94.toml");

const SPEC95: &str = include_str!("../../../tests/performance/workloads/g95.toml");

pub fn spec(profile: &str) -> &'static str {
    if profile.starts_with("g95:") {
        SPEC95
    } else {
        SPEC
    }
}

#[derive(Deserialize)]
struct Config {
    profiles: BTreeMap<String, Profile>,
    cases: BTreeMap<String, Case>,
    orders: BTreeMap<String, usize>,
    calibration_pairs: usize,
    comparison_order: Vec<String>,
}

#[derive(Deserialize)]
struct Profile {
    #[serde(default)]
    stages: Vec<u8>,
    scale: String,
    sessions: Vec<usize>,
    warm_seconds: u64,
    measure_seconds: u64,
    paired: bool,
    cases_by_client: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
struct Case {
    stage: u8,
    format: u8,
    n: Option<i32>,
    rows: usize,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub group: usize,
    pub code: String,
    pub format: u8,
    pub baseline: String,
    pub client: String,
    pub sessions: usize,
    pub orders: usize,
    pub rows: usize,
    pub n: Option<i32>,
    pub warm: u64,
    pub duration: u64,
    pub side: String,
    pub pair: usize,
    pub calibration: bool,
}

pub fn plan(profile: &str, stage: u8) -> Result<Vec<Step>> {
    let cfg: Config = toml::from_str(spec(profile))?;
    let scoped = profile.starts_with("g95:");
    let profile = profile.strip_prefix("g95:").unwrap_or(profile);
    let p = cfg.profiles.get(profile).ok_or("invalid profile")?;
    if (scoped && !p.stages.contains(&stage)) || stage > 6 || (profile == "full" && stage != 6) {
        return Err("invalid stage for this profile".into());
    }
    let mut steps = Vec::new();
    let mut group = 0;
    for (client, codes) in &p.cases_by_client {
        for &sessions in &p.sessions {
            for format in [3, 4, 5] {
                // G94 calibrates once per format. G95 calibrates separately for
                // each first verified release even if binary hashes coincide.
                for bucket in 0..=if scoped { stage.min(4) } else { 0 } {
                    let mut first = true;
                    for code in codes {
                        let case = &cfg.cases[code];
                        if case.format != format
                            || case.stage > stage
                            || (scoped && case.stage != bucket)
                        {
                            continue;
                        }
                        if first {
                            group += 1;
                        }
                        let mut add = |side: &str, pair, calibration| {
                            steps.push(Step {
                                group,
                                code: code.clone(),
                                format,
                                baseline: if scoped && format == 4 {
                                    "v4".into()
                                } else if format == 3 {
                                    "v3".into()
                                } else {
                                    format!("S{}", case.stage)
                                },
                                client: client.clone(),
                                sessions,
                                orders: cfg.orders[&p.scale],
                                rows: case.rows,
                                n: case.n,
                                warm: p.warm_seconds,
                                duration: p.measure_seconds,
                                side: side.into(),
                                pair,
                                calibration,
                            })
                        };
                        if p.paired {
                            if first {
                                for trial in 1..=cfg.calibration_pairs {
                                    for side in if trial % 2 == 0 {
                                        ["A2", "A1"]
                                    } else {
                                        ["A1", "A2"]
                                    } {
                                        add(side, trial, true);
                                    }
                                }
                            }
                            add("pg", 0, false);
                            for (i, order) in cfg.comparison_order.iter().enumerate() {
                                for side in order.chars() {
                                    add(&side.to_string(), i + 1, false);
                                }
                            }
                        } else {
                            add("B", 0, false);
                        }
                        first = false;
                    }
                }
            }
        }
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_schedule() {
        assert_eq!(SPEC95, include_str!("../../../docs/g9.5/bench.toml"));
        for stage in 0..=6 {
            for (p, n) in [
                ("quick", [9, 12, 15, 17, 20, 20, 20][stage as usize]),
                (
                    "regression",
                    [54, 80, 106, 132, 158, 158, 158][stage as usize],
                ),
                ("control", 27),
                ("full", 476),
            ] {
                let result = plan(&format!("g95:{p}"), stage);
                if (p == "control" && stage != 0 && stage != 6) || (p == "full" && stage != 6) {
                    assert!(result.is_err());
                    continue;
                }
                let steps = result.unwrap();
                assert_eq!(steps.len(), n);
                for (index, group) in steps.chunk_by(|a, b| a.group == b.group).enumerate() {
                    let first = &group[0];
                    assert_eq!(first.group, index + 1);
                    assert!(group.iter().all(|s| s.baseline == first.baseline
                        && s.format == first.format
                        && s.client == first.client
                        && s.sessions == first.sessions));
                    assert_eq!(first.format, if p == "control" { 4 } else { 5 });
                    if p != "quick" {
                        assert_eq!(group.iter().filter(|s| s.calibration).count(), 6);
                        for cell in group[6..].chunks(7) {
                            assert_eq!(
                                cell.iter().map(|s| s.side.as_str()).collect::<String>(),
                                "pgABBAAB"
                            );
                        }
                    }
                }
            }
        }
        assert!(plan("control", 6).is_err());
        assert!(plan("g95:quick", 7).is_err());
    }

    #[test]
    fn frozen_counts_and_order() {
        for (name, stage, n, seconds) in [
            ("quick", 0, 9, 27),
            ("quick", 6, 21, 63),
            ("regression", 0, 66, 660),
            ("regression", 6, 122, 1220),
            ("full", 6, 394, 7880),
        ] {
            let steps = plan(name, stage).unwrap();
            assert_eq!(steps.len(), n);
            assert_eq!(
                steps.iter().map(|s| s.warm + s.duration).sum::<u64>(),
                seconds
            );
            assert!(steps.iter().all(|s| s.rows <= 1000));
            if name != "quick" {
                assert_eq!(
                    steps[7..13]
                        .iter()
                        .map(|s| s.side.as_str())
                        .collect::<String>(),
                    "ABBAAB"
                );
            }
        }
        assert!(plan("full", 0).is_err());
        assert!(plan("perf", 6).is_err());
    }
}
