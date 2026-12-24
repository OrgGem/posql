//! Opt-in lab diagnostics. Only timings, row counts and statement reuse flags.
//! No SQL, parameters, object names or connection identifiers.
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Profile {
    started: Option<Instant>,
    pub begin: Duration,
    pub lock: Duration,
    pub catalog: Duration,
    pub prepare: Duration,
    pub first_row: Duration,
    pub stream_wait: Duration,
    pub decode: Duration,
    pub channel_wait: Duration,
    pub read: Duration,
    pub commit: Duration,
    pub catalog_hit: bool,
    pub select_hit: bool,
}

impl Profile {
    pub fn new(enabled: bool) -> Self {
        Self {
            started: enabled.then(Instant::now),
            ..Self::default()
        }
    }

    pub fn enabled(&self) -> bool {
        self.started.is_some()
    }

    pub fn elapsed(&self) -> Duration {
        self.started.map_or(Duration::ZERO, |start| start.elapsed())
    }

    pub fn report(&self, rows: usize) {
        if self.enabled() {
            eprintln!(
                "profile=pg rows={rows} total_us={} begin_us={} lock_us={} catalog_us={} \
                 prepare_us={} first_row_us={} stream_wait_us={} decode_us={} \
                 channel_wait_us={} read_us={} commit_us={} catalog_hit={} select_hit={}",
                self.elapsed().as_micros(),
                self.begin.as_micros(),
                self.lock.as_micros(),
                self.catalog.as_micros(),
                self.prepare.as_micros(),
                self.first_row.as_micros(),
                self.stream_wait.as_micros(),
                self.decode.as_micros(),
                self.channel_wait.as_micros(),
                self.read.as_micros(),
                self.commit.as_micros(),
                u8::from(self.catalog_hit),
                u8::from(self.select_hit),
            );
        }
    }
}
