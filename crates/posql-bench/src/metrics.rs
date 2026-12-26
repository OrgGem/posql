use super::{Result, workload::Step};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
pub struct Sample {
    pub elapsed_us: u64,
    pub samples_us: Vec<u64>,
    pub workers: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cold_us: Option<Vec<u64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_us: Option<Vec<u64>>,
    setup_ms: u64,
    cleanup_us: u64,
    rss_kib: u64,
    cpu_us: u64,
    sessions_after: u64,
    locks_after: u64,
    verified_rows: usize,
    pub oracle: String,
}

#[derive(Serialize, Deserialize)]
pub struct Record {
    pub step: Step,
    pub sample: Sample,
}

#[derive(Serialize)]
pub struct Stats {
    n: usize,
    p50: u64,
    p95: u64,
    p99: u64,
    p99_diagnostic: bool,
    qps: f64,
    rows_per_second: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_p95_us: Option<u64>,
}

fn percentile(sorted: &[u64], percent: usize) -> u64 {
    sorted[(percent * sorted.len()).div_ceil(100) - 1]
}

impl Record {
    // Early lab runs did not time first reads. The S6 manifest requires
    // both clocks wherever the corresponding client actually exposes them.
    pub fn check_clocks(&self) -> Result<()> {
        let observable = self.step.side != "pg" && self.step.client != "linq";
        if self.sample.cold_us.is_none() || self.sample.first_us.is_some() != observable {
            return Err("missing or spurious first-row/cold measurements".into());
        }
        Ok(())
    }

    pub fn check(&self, step: &Step) -> Result<Stats> {
        let s = &self.sample;
        let n = s.samples_us.len();
        if &self.step != step
            || n == 0
            || s.samples_us.contains(&0)
            || s.elapsed_us < step.duration * 1_000_000
            || s.workers.len() != step.sessions
            || s.workers.contains(&0)
            || s.workers.iter().try_fold(0usize, |a, &b| a.checked_add(b)) != Some(n)
            || s.verified_rows != n * step.rows
            || s.rss_kib == 0
            || s.cleanup_us > 5_000_000
            || s.sessions_after != 0
            || s.locks_after != 0
            || s.oracle.len() != 64
            || !s.oracle.bytes().all(|b| b.is_ascii_hexdigit())
            || s.cold_us
                .as_ref()
                .is_some_and(|v| v.len() != step.sessions || v.contains(&0))
            || s.first_us.as_ref().is_some_and(|v| {
                v.len() != n
                    || v.iter()
                        .zip(&s.samples_us)
                        .any(|(first, last)| *first == 0 || first > last)
            })
        {
            return Err("incomplete or mismatched samples".into());
        }
        let mut sorted = s.samples_us.clone();
        sorted.sort_unstable();
        let qps = n as f64 * 1e6 / s.elapsed_us as f64;
        Ok(Stats {
            n,
            p50: percentile(&sorted, 50),
            p95: percentile(&sorted, 95),
            p99: percentile(&sorted, 99),
            p99_diagnostic: n < 1000,
            qps,
            rows_per_second: qps * step.rows as f64,
            first_p95_us: s.first_us.as_ref().map(|v| {
                let mut times = v.clone();
                times.sort_unstable();
                percentile(&times, 95)
            }),
        })
    }
}

fn ratio(a: &Stats, b: &Stats) -> (f64, f64) {
    (b.p95 as f64 / a.p95 as f64, b.qps / a.qps)
}

pub fn summarize(plan: &[Step], records: &[Record], hashes: &Value) -> Result<Value> {
    if plan.len() != records.len() {
        return Err("missing or extra result".into());
    }
    let mut observations = Vec::new();
    let mut oracles = BTreeMap::new();
    for (step, row) in plan.iter().zip(records) {
        if oracles
            .insert(&step.code, &row.sample.oracle)
            .is_some_and(|v| v != &row.sample.oracle)
        {
            return Err("reference result changed".into());
        }
        observations.push(row.check(step)?);
    }
    let mut cells = Vec::new();
    let mut i = 0;
    let mut calibrated = None;
    while i < plan.len() {
        let step = &plan[i];
        let mut pairs = Vec::new();
        let mut status = "diagnostic";
        if step.pair == 0 && step.side != "pg" {
            i += 1;
        } else {
            let calibration = step.calibration;
            if !calibration {
                i += 1;
            }
            let mut enough = true;
            for _ in 0..3 {
                let flip = matches!(plan[i].side.as_str(), "B" | "A2");
                let a = &observations[i + usize::from(flip)];
                let b = &observations[i + usize::from(!flip)];
                enough &= a.n >= 100 && b.n >= 100;
                pairs.push(ratio(a, b));
                i += 2;
            }
            if calibration {
                let ok = enough
                    && pairs.iter().all(|p| (0.90..=1.10).contains(&p.0))
                    && pairs
                        .iter()
                        .filter(|p| (0.95..=1.05).contains(&p.0))
                        .count()
                        >= 2;
                calibrated = Some((step.group, ok));
                status = if ok { "calibrated" } else { "inconclusive" };
            } else if hashes[&step.baseline] == hashes["B"] {
                status = "initial";
            } else if !enough || calibrated != Some((step.group, true)) {
                status = "inconclusive";
            } else if pairs.iter().filter(|p| p.0 > 1.10).count() >= 2
                || pairs.iter().filter(|p| p.1 < 0.90).count() >= 2
            {
                status = "warning";
            } else {
                status = "stable";
            }
        }
        let median = if pairs.len() == 3 {
            let mut r = [pairs[0].0, pairs[1].0, pairs[2].0];
            let mut t = [pairs[0].1, pairs[1].1, pairs[2].1];
            r.sort_by(f64::total_cmp);
            t.sort_by(f64::total_cmp);
            Some([r[1], t[1]])
        } else {
            None
        };
        cells.push(json!({"group":step.group,"code":step.code,"client":step.client,"sessions":step.sessions,
           "calibration":step.calibration,"status":status,"pairs_r_t":pairs,"median_r_t":median}));
    }
    Ok(json!({"observations":observations,"cells":cells}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearest_rank_and_direction() {
        assert_eq!(percentile(&(1..=101).collect::<Vec<_>>(), 95), 96);
        let stat = |p95, qps| Stats {
            n: 100,
            p50: 1,
            p95,
            p99: 20,
            p99_diagnostic: true,
            qps,
            rows_per_second: qps,
            first_p95_us: None,
        };
        assert_eq!(ratio(&stat(100, 20.), &stat(120, 10.)), (1.2, 0.5));
    }

    fn records() -> (Vec<Step>, Vec<Record>, Value) {
        let steps = crate::workload::plan("regression", 0).unwrap();
        let rows = steps
            .iter()
            .map(|step| Record {
                step: step.clone(),
                sample: Sample {
                    samples_us: vec![if step.side == "B" { 150 } else { 100 }; 100],
                    workers: vec![100 / step.sessions; step.sessions],
                    verified_rows: 100 * step.rows,
                    setup_ms: 1,
                    cleanup_us: 1,
                    rss_kib: 1,
                    cpu_us: 1,
                    elapsed_us: step.duration * 1_000_000,
                    sessions_after: 0,
                    locks_after: 0,
                    oracle: "1".repeat(64),
                    cold_us: Some(vec![1; step.sessions]),
                    first_us: (step.side != "pg").then(|| vec![1; 100]),
                },
            })
            .collect();
        (steps, rows, json!({"B":"b","v3":"a","S0":"b"}))
    }

    #[test]
    fn ba_is_not_inverted_and_initial_is_not_stable() {
        let (steps, rows, hashes) = records();
        let cells = &summarize(&steps, &rows, &hashes).unwrap()["cells"];
        assert_eq!(cells[0]["status"], "calibrated");
        assert_eq!(cells[1]["status"], "warning");
        assert_eq!(
            cells[1]["pairs_r_t"],
            json!([[1.5, 1.0], [1.5, 1.0], [1.5, 1.0]])
        );
        assert_eq!(cells[4]["status"], "initial");
    }
    #[test]
    fn incomplete_samples_are_not_measurements() {
        let (steps, mut rows, hashes) = records();
        assert!(summarize(&steps, &rows[1..], &hashes).is_err());
        rows[0].sample.verified_rows -= 1;
        assert!(summarize(&steps, &rows, &hashes).is_err());
        rows[0].sample.verified_rows += 1;
        rows[1].sample.oracle = "a".repeat(64);
        assert!(summarize(&steps, &rows, &hashes).is_err());
        rows[0].sample.first_us.as_mut().unwrap()[1] = 101;
        assert!(rows[0].check(&steps[0]).is_err());
        rows[0].sample.first_us = None;
        assert!(rows[0].check_clocks().is_err());
        rows[1].sample.samples_us.pop();
        assert!(rows[1].check(&steps[1]).is_err());
    }
    #[test]
    fn low_n_or_unstable_aa_invalidate_comparisons() {
        let (steps, mut rows, hashes) = records();
        let r = &mut rows[7].sample;
        r.samples_us.pop();
        r.first_us.as_mut().unwrap().pop();
        r.workers[0] -= 1;
        r.verified_rows -= steps[7].rows;
        assert_eq!(
            summarize(&steps, &rows, &hashes).unwrap()["cells"][1]["status"],
            "inconclusive"
        );
        rows[0].sample.samples_us.fill(500);
        let cells = &summarize(&steps, &rows, &hashes).unwrap()["cells"];
        assert_eq!(cells[0]["status"], "inconclusive");
        assert_eq!(cells[2]["status"], "inconclusive");
    }
}
