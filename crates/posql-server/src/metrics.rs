//! Fixed-cardinality process metrics. No identifiers, query text or client data.
use crate::admission::Snapshot;
use posql_tds::CipherSuite;
use std::{
    fmt::Write,
    io,
    sync::atomic::{AtomicU64, Ordering::Relaxed},
    time::Duration,
};

#[derive(Default)]
pub struct Counter(AtomicU64);

impl Counter {
    pub fn inc(&self) {
        self.add(1);
    }

    pub fn add(&self, n: u64) {
        self.0.fetch_add(n, Relaxed);
    }

    pub fn get(&self) -> u64 {
        self.0.load(Relaxed)
    }
}

// Values are upper bounds, in microseconds, for each non-cumulative bin.
const LIMITS: [u64; 12] = [
    500, 1000, 2000, 5000, 10_000, 25_000, 50_000, 100_000, 250_000, 1_000_000, 5_000_000,
    10_000_000,
];

#[derive(Default)]
struct Histogram {
    bins: [Counter; LIMITS.len() + 1],
    sum_us: Counter,
}

impl Histogram {
    fn record(&self, elapsed: Duration) {
        let us = elapsed.as_micros() as u64;
        self.bins[LIMITS.partition_point(|&limit| limit < us)].inc();
        self.sum_us.add(us);
    }

    fn render(&self, out: &mut String, name: &str) {
        writeln!(out, "# TYPE {name} histogram").unwrap();
        let mut total = 0;
        for (i, bin) in self.bins.iter().enumerate() {
            total += bin.get();
            let le = LIMITS.get(i).map_or_else(
                || "+Inf".into(),
                |&us| Duration::from_micros(us).as_secs_f64().to_string(),
            );
            writeln!(out, "{name}_bucket{{le=\"{le}\"}} {total}").unwrap();
        }
        writeln!(out, "{name}_count {total}").unwrap();
        let sum = Duration::from_micros(self.sum_us.get()).as_secs_f64();
        writeln!(out, "{name}_sum {sum}").unwrap();
    }
}

#[derive(Default)]
pub struct Metrics {
    pub catalog_epoch: Counter,
    pub reload_unchanged: Counter,
    pub reload_published: Counter,
    pub reload_rejected: Counter,
    pub preauth_rejected: Counter,
    pub preauth_reserved_rejected: Counter,
    pub peer_limit_rejected: Counter,
    pub cooldown_rejected: Counter,
    pub login_cooldown_rejected: Counter,
    pub peer_evictions: Counter,
    pub prelogin_timeouts: Counter,
    pub prelogin_errors: Counter,
    pub tls_errors: Counter,
    tls_rsa128: Counter,
    tls_rsa256: Counter,
    tls_ecdsa128: Counter,
    tls_ecdsa256: Counter,
    pub login_read_errors: Counter,
    pub login_timeouts: Counter,
    pub sessions_rejected: Counter,
    session_io_errors: Counter,
    pub login_failures: Counter,
    pub session_commands: Counter,
    pub queries_started: Counter,
    pub queries_rejected: Counter,
    pub queries_failed: Counter,
    pub rows: Counter,
    cancellations: Counter,
    cancel_send_failures: Counter,
    query_duration: Histogram,
    time_to_first_row: Histogram,
}

impl Metrics {
    /// One terminal I/O failure per task, independent of per-stage counters.
    pub fn session_finished(&self, result: io::Result<()>) {
        if result.is_err() {
            self.session_io_errors.inc();
        }
    }

    pub fn tls_accepted(&self, suite: CipherSuite) {
        match suite {
            CipherSuite::RsaAes128Gcm => self.tls_rsa128.inc(),
            CipherSuite::RsaAes256Gcm => self.tls_rsa256.inc(),
            CipherSuite::EcdsaAes128Gcm => self.tls_ecdsa128.inc(),
            CipherSuite::EcdsaAes256Gcm => self.tls_ecdsa256.inc(),
        }
    }

    pub fn first_row(&self, elapsed: Duration) {
        self.time_to_first_row.record(elapsed);
    }

    pub fn finished(&self, elapsed: Duration) {
        self.query_duration.record(elapsed);
    }

    pub fn cancellation(&self, sent: bool) {
        self.cancellations.inc();
        if !sent {
            self.cancel_send_failures.inc();
        }
    }

    pub fn render(&self, state: Snapshot) -> String {
        let mut out = String::new();
        for (name, value) in [
            ("sessions_active", state.sessions),
            ("max_sessions", state.max_sessions),
            ("draining", usize::from(state.draining)),
            ("preauth_active", state.preauth),
            ("max_preauth", state.max_preauth),
            ("peer_entries", state.peer_entries),
        ] {
            writeln!(out, "posql_{name} {value}").unwrap();
        }
        let epoch = self.catalog_epoch.get();
        if epoch > 0 {
            writeln!(out, "# TYPE posql_catalog_epoch gauge").unwrap();
            writeln!(out, "posql_catalog_epoch {epoch}").unwrap();
            for (key, counter) in [
                ("unchanged", &self.reload_unchanged),
                ("published", &self.reload_published),
                ("rejected", &self.reload_rejected),
            ] {
                writeln!(out, "# TYPE posql_catalog_reload_{key}_total counter").unwrap();
                writeln!(out, "posql_catalog_reload_{key}_total {}", counter.get()).unwrap();
            }
        }
        if let Some(log) = crate::logging::active() {
            writeln!(out, "posql_log_queue_depth {}", log.depth()).unwrap();
            writeln!(out, "posql_log_queue_peak {}", log.peak()).unwrap();
            for (key, counter) in [
                ("attempted", &log.attempted),
                ("written", &log.written),
                ("dropped", &log.dropped),
                ("errors", &log.errors),
            ] {
                writeln!(out, "# TYPE posql_log_{key}_total counter").unwrap();
                writeln!(out, "posql_log_{key}_total {}", counter.get()).unwrap();
            }
        }
        for (key, counter) in [
            ("preauth_rejected", &self.preauth_rejected),
            ("preauth_reserved_rejected", &self.preauth_reserved_rejected),
            ("peer_limit_rejected", &self.peer_limit_rejected),
            ("cooldown_rejected", &self.cooldown_rejected),
            ("login_cooldown_rejected", &self.login_cooldown_rejected),
            ("peer_evictions", &self.peer_evictions),
            ("prelogin_timeouts", &self.prelogin_timeouts),
            ("prelogin_errors", &self.prelogin_errors),
            ("tls_errors", &self.tls_errors),
            ("tls_ecdhe_rsa_aes128_gcm", &self.tls_rsa128),
            ("tls_ecdhe_rsa_aes256_gcm", &self.tls_rsa256),
            ("tls_ecdhe_ecdsa_aes128_gcm", &self.tls_ecdsa128),
            ("tls_ecdhe_ecdsa_aes256_gcm", &self.tls_ecdsa256),
            ("login_read_errors", &self.login_read_errors),
            ("login_timeouts", &self.login_timeouts),
            ("sessions_rejected", &self.sessions_rejected),
            ("session_io_errors", &self.session_io_errors),
            ("login_failures", &self.login_failures),
            ("session_commands", &self.session_commands),
            ("queries_started", &self.queries_started),
            ("queries_rejected", &self.queries_rejected),
            ("queries_failed", &self.queries_failed),
            ("rows", &self.rows),
            ("cancellations", &self.cancellations),
            ("cancel_send_failures", &self.cancel_send_failures),
        ] {
            writeln!(out, "# TYPE posql_{key}_total counter").unwrap();
            writeln!(out, "posql_{key}_total {}", counter.get()).unwrap();
        }
        self.query_duration
            .render(&mut out, "posql_query_duration_seconds");
        self.time_to_first_row
            .render(&mut out, "posql_time_to_first_row_seconds");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histograms_include_boundaries_and_infinity() {
        let metrics = Metrics::default();
        metrics.session_commands.inc();
        metrics.finished(Duration::from_micros(500));
        metrics.finished(Duration::from_micros(501));
        metrics.finished(Duration::from_secs(11));
        metrics.cancellation(false);
        metrics.cancellation(true);
        let text = metrics.render(Snapshot {
            sessions: 1,
            max_sessions: 2,
            draining: true,
            ..Snapshot::default()
        });
        for line in [
            "posql_query_duration_seconds_bucket{le=\"0.0005\"} 1",
            "posql_query_duration_seconds_bucket{le=\"0.001\"} 2",
            "posql_query_duration_seconds_bucket{le=\"+Inf\"} 3",
            "posql_query_duration_seconds_count 3",
            "posql_time_to_first_row_seconds_count 0",
            "posql_cancellations_total 2",
            "posql_session_commands_total 1",
            "posql_queries_started_total 0",
            "posql_cancel_send_failures_total 1",
            "posql_draining 1",
        ] {
            assert!(text.lines().any(|v| v == line), "{line}");
        }
    }
}
