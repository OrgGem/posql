use super::{Result, workload::Step};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
pub struct Sample {
    pub elapsed_us: u64,
    pub samples_us: Vec<u64>,
    pub workers: Vec<usize>,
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
}

fn percentile(sorted: &[u64], percent: usize) -> u64 {
    sorted[(percent * sorted.len()).div_ceil(100) - 1]
}

impl Record {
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
        };
        assert_eq!(ratio(&stat(100, 20.), &stat(120, 10.)), (1.2, 0.5));
    }
}
