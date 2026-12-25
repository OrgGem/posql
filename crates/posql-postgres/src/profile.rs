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
            posql_core::emit_event(format_args!(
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
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Profile;
    use std::cell::RefCell;

    #[test]
    fn profile_events_keep_the_lab_format_and_are_opt_in() {
        thread_local! {
            static EVENTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        }
        posql_core::install_event_sink(|args| {
            EVENTS.with_borrow_mut(|events| events.push(args.to_string()));
        })
        .unwrap();
        Profile::new(false).report(123);
        let mut enabled = Profile::new(true);
        enabled.catalog_hit = true;
        enabled.report(7);
        EVENTS.with_borrow(|events| {
            assert_eq!(events.len(), 1);
            let (total, fields) = events[0]
                .strip_prefix("profile=pg rows=7 total_us=")
                .unwrap()
                .split_once(' ')
                .unwrap();
            assert!(total.parse::<u128>().is_ok());
            assert_eq!(
                fields,
                "begin_us=0 lock_us=0 catalog_us=0 prepare_us=0 first_row_us=0 \
                 stream_wait_us=0 decode_us=0 channel_wait_us=0 read_us=0 commit_us=0 \
                 catalog_hit=1 select_hit=0"
            );
        });
    }
}
