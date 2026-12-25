//! One lock serializes admission, promotion, shutdown and health snapshots.
//! It is never held over I/O. Every admitted socket owns exactly one permit.
use crate::{config::Limits, metrics::Metrics};
use std::{
    collections::HashMap,
    io,
    net::IpAddr,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::watch, time::Instant};

const MAX_PEERS: usize = 1024;
const FAILURE_WINDOW: Duration = Duration::from_secs(60);

#[derive(Clone, Copy)]
enum History {
    Failures { until: Instant, count: u16 },
    Cooldown { until: Instant },
}

struct Peer {
    active: usize,
    order: u64,
    history: Option<History>,
}

impl Peer {
    fn expire(&mut self, now: Instant) {
        if let Some(History::Failures { until, .. } | History::Cooldown { until }) = self.history
            && now >= until
        {
            self.history = None;
        }
    }

    fn failed(&mut self, now: Instant, limits: Limits) {
        self.expire(now);
        let (until, count) = match self.history {
            Some(History::Cooldown { .. }) => return,
            Some(History::Failures { until, count }) => (until, count + 1),
            None => (now + FAILURE_WINDOW, 1),
        };
        self.history = Some(if count >= limits.failure_limit {
            History::Cooldown {
                until: now + limits.cooldown,
            }
        } else {
            History::Failures { until, count }
        });
    }
}

#[derive(Default)]
struct State {
    peers: HashMap<IpAddr, Peer>,
    next: u64,
    preauth: usize,
    sessions: usize,
    draining: bool,
}

impl State {
    fn sweep(&mut self, now: Instant) {
        self.peers.retain(|_, peer| {
            peer.expire(now);
            peer.active != 0 || peer.history.is_some()
        });
    }

    fn peer(&mut self, ip: IpAddr, now: Instant, metrics: &Metrics) -> &mut Peer {
        if self.peers.len() == MAX_PEERS && !self.peers.contains_key(&ip) {
            self.sweep(now);
            if self.peers.len() == MAX_PEERS {
                // P <= 128, so there must be idle entries. Keep live cooldowns
                // in preference to pending failures and break ties by age.
                let (&oldest, _) = self
                    .peers
                    .iter()
                    .filter(|(_, p)| p.active == 0)
                    .min_by_key(|(_, p)| match p.history {
                        Some(History::Failures { until, .. }) => (false, until, p.order),
                        Some(History::Cooldown { until }) => (true, until, p.order),
                        None => unreachable!("expired entries already removed"),
                    })
                    .expect("more peers than active permits");
                self.peers.remove(&oldest);
                metrics.peer_evictions.inc();
            }
        }
        let peer = self.peers.entry(ip).or_insert_with(|| {
            self.next = self.next.wrapping_add(1);
            Peer {
                active: 0,
                order: self.next,
                history: None,
            }
        });
        peer.expire(now);
        peer
    }

    fn release(&mut self, ip: IpAddr) {
        self.preauth -= 1;
        let peer = self.peers.get_mut(&ip).expect("active peer");
        peer.active -= 1;
        peer.expire(Instant::now());
        if peer.active == 0 && peer.history.is_none() {
            self.peers.remove(&ip);
        }
    }

    fn check(&self, deadline: Instant) -> io::Result<()> {
        if self.draining {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(())
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub preauth: usize,
    pub max_preauth: usize,
    pub sessions: usize,
    pub max_sessions: usize,
    pub peer_entries: usize,
    pub draining: bool,
}

pub struct Admission {
    limits: Limits,
    state: Mutex<State>,
    shutdown: watch::Sender<bool>,
}

impl Admission {
    pub fn new(limits: Limits) -> Arc<Self> {
        Arc::new(Self {
            limits,
            state: Mutex::default(),
            shutdown: watch::Sender::new(false),
        })
    }

    pub fn accept(
        self: &Arc<Self>,
        ip: IpAddr,
        start: Instant,
        metrics: &Metrics,
    ) -> Option<Permit> {
        let mut state = self.state.lock().unwrap();
        if state.draining {
            return None;
        }
        if state.preauth >= self.limits.preauth {
            metrics.preauth_rejected.inc();
            return None;
        }
        // A final slot for a peer without a pending handshake. Preserve the
        // small, single-peer lab configurations and the existing reject order.
        let reserved = self.limits.preauth >= 3
            && self.limits.per_ip < self.limits.preauth
            && state.preauth + 1 == self.limits.preauth;
        let ip = ip.to_canonical();
        let peer = state.peer(ip, Instant::now(), metrics);
        if matches!(peer.history, Some(History::Cooldown { .. })) {
            metrics.cooldown_rejected.inc();
            return None;
        }
        if peer.active >= self.limits.per_ip {
            metrics.peer_limit_rejected.inc();
            return None;
        }
        if reserved && peer.active != 0 {
            metrics.preauth_reserved_rejected.inc();
            return None;
        }
        peer.active += 1;
        state.preauth += 1;
        Some(Permit {
            owner: self.clone(),
            ip: Some(ip),
            start,
        })
    }

    pub fn sweep(&self) {
        self.state.lock().unwrap().sweep(Instant::now());
    }

    pub fn snapshot(&self) -> Snapshot {
        let state = self.state.lock().unwrap();
        Snapshot {
            preauth: state.preauth,
            max_preauth: self.limits.preauth,
            sessions: state.sessions,
            max_sessions: self.limits.sessions,
            peer_entries: state.peers.len(),
            draining: state.draining,
        }
    }

    pub fn accepting(&self) -> bool {
        let s = self.snapshot();
        !s.draining && s.preauth < s.max_preauth && s.sessions < s.max_sessions
    }

    pub fn drain(&self) {
        self.state.lock().unwrap().draining = true;
        self.shutdown.send_replace(true);
    }
}

pub struct Permit {
    owner: Arc<Admission>,
    // Some while in preauth, None once promoted. No IP retained by the session.
    ip: Option<IpAddr>,
    start: Instant,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Promotion {
    Granted,
    Full,
    Cooldown,
}

impl Permit {
    pub fn shutdown(&self) -> watch::Receiver<bool> {
        self.owner.shutdown.subscribe()
    }

    pub fn first_deadline(&self) -> Instant {
        self.start + self.owner.limits.prelogin
    }

    pub fn deadline(&self) -> Instant {
        self.start + Duration::from_secs(10)
    }

    pub fn failed_login(&self) -> io::Result<()> {
        let mut state = self.owner.state.lock().unwrap();
        state.check(self.deadline())?;
        let peer = state
            .peers
            .get_mut(&self.ip.expect("not promoted"))
            .expect("active peer");
        peer.failed(Instant::now(), self.owner.limits);
        Ok(())
    }

    fn permitted(&self, state: &mut State) -> io::Result<bool> {
        state.check(self.deadline())?;
        let ip = self.ip.expect("not promoted");
        let peer = state.peers.get_mut(&ip).expect("active peer");
        peer.expire(Instant::now());
        Ok(!matches!(peer.history, Some(History::Cooldown { .. })))
    }

    pub fn login_allowed(&self) -> io::Result<bool> {
        self.permitted(&mut self.owner.state.lock().unwrap())
    }

    pub fn promote(&mut self) -> io::Result<Promotion> {
        let mut state = self.owner.state.lock().unwrap();
        // A concurrent login may have changed policy during verification.
        // Keep the fixed failure window independent of successful logins.
        if !self.permitted(&mut state)? {
            return Ok(Promotion::Cooldown);
        }
        if state.sessions >= self.owner.limits.sessions {
            return Ok(Promotion::Full);
        }
        state.release(self.ip.expect("not promoted"));
        state.sessions += 1;
        self.ip = None;
        Ok(Promotion::Granted)
    }

    pub fn check_login(&self) -> io::Result<()> {
        self.owner.state.lock().unwrap().check(self.deadline())
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        let mut state = self.owner.state.lock().unwrap();
        if let Some(ip) = self.ip {
            state.release(ip);
        } else {
            state.sessions -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    use tokio::time::advance;

    const A: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
    const B: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 2));
    const C: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 3));

    fn limits() -> Limits {
        Limits::load(|_| Ok(None)).unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn fair_last_slot_accepts_ten_new_promotions_and_preserves_pending_permits() {
        let metrics = Metrics::default();
        let gate = Admission::new(limits());
        let accept = |ip| gate.accept(ip, Instant::now(), &metrics);
        // History alone does not consume a reservation. The two pending
        // groups account for 16 and 15 permits, respectively.
        accept(C).unwrap().failed_login().unwrap();
        let pending: Vec<_> = (0..31)
            .map(|n| accept(if n < 16 { A } else { B }).unwrap())
            .collect();
        assert!(accept(A).is_none());
        for _ in 0..10 {
            assert!(gate.accepting());
            assert!(accept(B).is_none());
            let mut next = accept(C).unwrap();
            assert!(!gate.accepting());
            assert_eq!(next.promote().unwrap(), Promotion::Granted);
            assert_eq!(gate.snapshot().preauth, 31);
            assert_eq!(gate.snapshot().sessions, 1);
        }
        assert_eq!(metrics.preauth_reserved_rejected.get(), 10);
        assert_eq!(metrics.peer_limit_rejected.get(), 1);
        assert_eq!(metrics.preauth_rejected.get(), 0);
        drop(pending);
        assert_eq!((gate.snapshot().preauth, gate.snapshot().sessions), (0, 0));
    }

    #[test]
    fn fair_last_slot_can_be_claimed_only_once_by_concurrent_new_peers() {
        let metrics = Metrics::default();
        let gate = Admission::new(Limits {
            preauth: 3,
            per_ip: 2,
            ..limits()
        });
        let accept = |ip| gate.accept(ip, Instant::now(), &metrics);
        let pending = [accept(A).unwrap(), accept(B).unwrap()];
        assert!(accept(A).is_none());
        let barrier = std::sync::Barrier::new(2);
        let attempt = |ip| {
            barrier.wait();
            accept(ip)
        };
        let winners = std::thread::scope(|s| {
            let first = s.spawn(|| attempt(C));
            let second = attempt(Ipv4Addr::new(192, 0, 2, 4).into());
            [first.join().unwrap(), second]
        });
        assert_eq!(winners.iter().flatten().count(), 1);
        assert_eq!(gate.snapshot().preauth, 3);
        assert_eq!(metrics.preauth_reserved_rejected.get(), 1);
        assert_eq!(metrics.preauth_rejected.get(), 1);
        drop((winners, pending));
        assert_eq!(gate.snapshot().peer_entries, 0);
    }

    #[test]
    fn fair_reservation_preserves_small_and_single_peer_limits() {
        for (preauth, per_ip) in [(1, 1), (2, 1), (2, 2), (3, 1), (3, 3)] {
            let metrics = Metrics::default();
            let gate = Admission::new(Limits {
                preauth,
                per_ip,
                ..limits()
            });
            let pending: Vec<_> = [A, B, C]
                .into_iter()
                .take(preauth)
                .map(|ip| {
                    gate.accept(
                        if per_ip == preauth { A } else { ip },
                        Instant::now(),
                        &metrics,
                    )
                    .unwrap()
                })
                .collect();
            assert_eq!(gate.snapshot().preauth, preauth);
            assert_eq!(metrics.preauth_reserved_rejected.get(), 0);
            drop(pending);
            assert!(gate.accepting());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn admission_and_promotion_keep_independent_bounds() {
        let metrics = Metrics::default();
        let gate = Admission::new(Limits {
            preauth: 2,
            per_ip: 1,
            sessions: 1,
            ..limits()
        });
        let accept = |ip| gate.accept(ip, Instant::now(), &metrics);
        let mut a = accept(A).unwrap();
        assert!(accept(Ipv4Addr::LOCALHOST.to_ipv6_mapped().into()).is_none());
        assert!(gate.accepting());
        let mut b = accept(B).unwrap();
        assert!(!gate.accepting());
        assert!(accept(B).is_none());
        assert_eq!(a.promote().unwrap(), Promotion::Granted);
        assert_eq!(b.promote().unwrap(), Promotion::Full);
        let state = gate.snapshot();
        assert_eq!(
            state,
            Snapshot {
                sessions: 1,
                max_sessions: 1,
                preauth: 1,
                max_preauth: 2,
                peer_entries: 1,
                draining: false,
            }
        );
        assert!(!gate.accepting());
        let report = metrics.render(state);
        for line in [
            "posql_preauth_active 1",
            "posql_max_preauth 2",
            "posql_peer_entries 1",
            "posql_sessions_active 1",
            "posql_max_sessions 1",
            "posql_draining 0",
            "posql_peer_limit_rejected_total 1",
            "posql_preauth_rejected_total 1",
            "posql_cooldown_rejected_total 0",
        ] {
            assert!(report.lines().any(|x| x == line), "{line}");
        }
        assert!(!report.contains(&A.to_string()));
        drop((a, b));
        assert!(gate.accepting());
        assert_eq!(gate.snapshot().peer_entries, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn shared_address_can_still_promote_with_headroom() {
        let metrics = Metrics::default();
        let gate = Admission::new(Limits {
            per_ip: 17,
            ..limits()
        });
        let accept = || gate.accept(A, Instant::now(), &metrics).unwrap();
        let pending: Vec<_> = (0..16).map(|_| accept()).collect();
        let mut client = accept();
        assert_eq!(client.promote().unwrap(), Promotion::Granted);
        assert_eq!(gate.snapshot().preauth, 16);
        assert_eq!(gate.snapshot().sessions, 1);
        drop(pending);
        assert_eq!(gate.snapshot().peer_entries, 0);
        assert_eq!(gate.snapshot().sessions, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn auth_fixed_window_and_cooldown_apply_to_pending_logins_without_extension() {
        let metrics = Metrics::default();
        let gate = Admission::new(Limits {
            failure_limit: 2,
            ..limits()
        });
        let accept = || gate.accept(A, Instant::now(), &metrics);
        accept().unwrap().failed_login().unwrap();
        advance(FAILURE_WINDOW).await;
        accept().unwrap().failed_login().unwrap(); // boundary starts a fresh window
        advance(Duration::from_secs(1)).await;
        let mut good = accept().unwrap();
        assert!(good.login_allowed().unwrap());
        let late = accept().unwrap();
        accept().unwrap().failed_login().unwrap();
        assert!(accept().is_none());
        advance(Duration::from_secs(1)).await;
        late.failed_login().unwrap();
        assert!(!late.login_allowed().unwrap());
        assert_eq!(good.promote().unwrap(), Promotion::Cooldown);
        drop((late, good));
        assert!(gate.accept(B, Instant::now(), &metrics).is_some());
        advance(Duration::from_millis(28_999)).await;
        assert!(accept().is_none());
        advance(Duration::from_millis(1)).await;
        assert!(accept().is_some());
        assert_eq!(gate.snapshot().peer_entries, 0);
        assert!(
            metrics
                .render(gate.snapshot())
                .contains("posql_cooldown_rejected_total 2\n")
        );
    }

    #[tokio::test(start_paused = true)]
    async fn auth_history_survives_success_and_full_sessions_without_revoking_existing_sessions() {
        let gate = Admission::new(Limits {
            sessions: 1,
            failure_limit: 2,
            ..limits()
        });
        let metrics = Metrics::default();
        let accept = || gate.accept(A, Instant::now(), &metrics);
        accept().unwrap().failed_login().unwrap();
        let mut active = accept().unwrap();
        assert_eq!(active.promote().unwrap(), Promotion::Granted);
        assert_eq!(accept().unwrap().promote().unwrap(), Promotion::Full);
        assert_eq!(gate.snapshot().peer_entries, 1);
        let mut pending = accept().unwrap();
        accept().unwrap().failed_login().unwrap();
        assert!(accept().is_none());
        assert_eq!(pending.promote().unwrap(), Promotion::Cooldown);
        assert_eq!(gate.snapshot().sessions, 1);
        active.check_login().unwrap();
        advance(Duration::from_secs(10)).await;
        assert_eq!(
            pending.promote().unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        drop(pending);
        advance(Duration::from_secs(50)).await;
        gate.sweep();
        assert_eq!(gate.snapshot().peer_entries, 0);
        assert_eq!(gate.snapshot().sessions, 1);
        drop(active);
        assert_eq!(accept().unwrap().promote().unwrap(), Promotion::Granted);
    }

    #[tokio::test(start_paused = true)]
    async fn auth_boundaries_and_shared_ip_use_monotonic_time_without_reset_on_success() {
        for ms in [59_999, 60_000, 60_001] {
            let metrics = Metrics::default();
            let gate = Admission::new(Limits {
                failure_limit: 2,
                ..limits()
            });
            let accept = |ip| gate.accept(ip, Instant::now(), &metrics);
            let same = Ipv4Addr::LOCALHOST.to_ipv6_mapped().into();
            accept(A).unwrap().failed_login().unwrap();
            advance(Duration::from_millis(ms)).await;
            let mut active = accept(same).unwrap();
            assert_eq!(active.promote().unwrap(), Promotion::Granted);
            accept(same).unwrap().failed_login().unwrap();
            assert_eq!(accept(A).is_none(), ms < 60_000);
            assert!(accept(B).is_some());
            assert_eq!(gate.snapshot().sessions, 1);
            if ms < 60_000 {
                advance(Duration::from_millis(29_999)).await;
                assert!(accept(same).is_none());
                advance(Duration::from_millis(1)).await;
                assert!(accept(same).is_some());
                advance(Duration::from_millis(1)).await;
                accept(A).unwrap().failed_login().unwrap();
                assert!(accept(same).is_some());
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn full_history_preserves_live_entries_and_prefers_expired_then_failed() {
        let gate = Admission::new(Limits {
            failure_limit: 2,
            ..limits()
        });
        let metrics = Metrics::default();
        let ip = |n: usize| IpAddr::V4(Ipv4Addr::from(n as u32));
        let accept = |n| gate.accept(ip(n), Instant::now(), &metrics).unwrap();
        let active = accept(0);
        for n in 1..MAX_PEERS {
            accept(n).failed_login().unwrap();
            if n == 1 {
                accept(n).failed_login().unwrap();
            }
        }
        assert_eq!(gate.snapshot().peer_entries, MAX_PEERS);
        accept(MAX_PEERS).failed_login().unwrap();
        {
            let state = gate.state.lock().unwrap();
            assert_eq!(state.peers.len(), MAX_PEERS);
            assert!(state.peers.contains_key(&ip(0)));
            assert!(state.peers.contains_key(&ip(1)));
            assert!(!state.peers.contains_key(&ip(2)));
        }
        advance(Duration::from_secs(30)).await;
        drop(accept(MAX_PEERS + 1));
        assert_eq!(gate.snapshot().peer_entries, MAX_PEERS - 1);
        assert!(
            metrics
                .render(gate.snapshot())
                .contains("posql_peer_evictions_total 1\n")
        );
        drop(active);
        advance(Duration::from_secs(30)).await;
        gate.sweep();
        assert_eq!(gate.snapshot().peer_entries, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn drain_excludes_new_admission_and_promotion_and_abort_drops_permits() {
        let gate = Admission::new(limits());
        let metrics = Metrics::default();
        let accept = || gate.accept(A, Instant::now(), &metrics);
        let mut pending = accept().unwrap();
        let mut session = accept().unwrap();
        assert_eq!(session.promote().unwrap(), Promotion::Granted);
        let task = tokio::spawn(async move {
            let _session = session;
            std::future::pending::<()>().await;
        });
        gate.drain();
        assert!(accept().is_none());
        assert_eq!(
            pending.promote().unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        assert!(*pending.shutdown().borrow());
        assert_eq!(gate.snapshot().sessions, 1);
        drop(pending);
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        let state = gate.snapshot();
        assert_eq!(
            (state.preauth, state.sessions, state.peer_entries),
            (0, 0, 0)
        );
        assert!(state.draining);
    }
}
