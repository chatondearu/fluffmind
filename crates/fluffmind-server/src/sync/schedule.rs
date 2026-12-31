//! When a target runs (ADR-031 § 2.8, PRD-050 B6a): on start, every `interval` minutes, 2 min
//! after the last local write through the app, and on Sync now (at most once per 10 s). One run
//! at a time per target. Failures back off doubling to 6 h; `signed-out` / `forbidden` stop the
//! target until its credentials or settings change (never retried in a loop).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::Instant;

use crate::server::AppState;
use crate::snapshot::backoff;

/// Quiet time after the last local write before a run.
pub const DEBOUNCE: Duration = Duration::from_secs(120);
/// Least time between two Sync now of one target.
pub const MANUAL_GAP: Duration = Duration::from_secs(10);

/// How a run ended, for the schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// Done, or paused waiting for a confirm (nothing failed).
    Ok,
    Failed,
    /// 401 / 403 (or credentials missing): no automatic run until they change.
    Stopped,
}

/// One target's clock: pure, so the rules are tested without waiting.
#[derive(Debug)]
pub struct Timing {
    interval: Duration,
    debounce: Duration,
    /// The next run by interval (or backoff).
    next: Instant,
    /// The next run after local writes.
    debounced: Option<Instant>,
    failures: u32,
    stopped: bool,
    last_manual: Option<Instant>,
    manual_gap: Duration,
    /// When the last run began.
    started: Option<Instant>,
}

impl Timing {
    /// Due at once: a target runs on start.
    pub fn new(now: Instant, interval: Duration, debounce: Duration, manual_gap: Duration) -> Self {
        Self {
            interval,
            debounce,
            next: now,
            debounced: None,
            failures: 0,
            stopped: false,
            last_manual: None,
            manual_gap,
            started: None,
        }
    }

    /// When the next automatic run is due; `None` while stopped.
    pub fn due(&self) -> Option<Instant> {
        if self.stopped {
            return None;
        }
        // A failing target keeps its backoff: local writes do not shorten it.
        match (self.debounced, self.failures) {
            (Some(at), 0) => Some(at.min(self.next)),
            _ => Some(self.next),
        }
    }

    pub fn is_due(&self, now: Instant) -> bool {
        self.due().is_some_and(|at| at <= now)
    }

    /// A local write through the app: run once `debounce` passes without another one.
    pub fn touched(&mut self, now: Instant) {
        self.debounced = Some(now + self.debounce);
    }

    /// Sync now: `Err` is the wait left.
    pub fn manual(&mut self, now: Instant) -> Result<(), Duration> {
        if let Some(wait) = self
            .last_manual
            .and_then(|at| (at + self.manual_gap).checked_duration_since(now))
            .filter(|wait| !wait.is_zero())
        {
            return Err(wait);
        }
        self.last_manual = Some(now);
        Ok(())
    }

    pub fn finished(&mut self, now: Instant, ended: Ended) {
        self.debounced = None;
        match ended {
            Ended::Ok => {
                self.failures = 0;
                self.next = now + self.interval;
            }
            Ended::Failed => {
                self.failures += 1;
                self.next = now + backoff(self.interval, self.failures);
            }
            Ended::Stopped => self.stopped = true,
        }
    }

    /// A run begins.
    pub fn started(&mut self, now: Instant) {
        self.started = Some(now);
    }

    /// Whether a run asked from outside the schedule at `asked` (`Handle::sync_all`) still has
    /// to go: not stopped, and none began since. A failure's backoff does not hold it: the user
    /// opening or leaving the app retries (maintainer, 2026-12-31), and the backoff's clock
    /// stands still while a phone sleeps.
    pub fn wanted(&self, asked: Instant) -> bool {
        !self.stopped && self.started.is_none_or(|at| at < asked)
    }

    /// A run asked by the app being opened or left ended. Its failure does not count: a few
    /// app switches offline would take the backoff to 6 h. The schedule stays as it was.
    pub fn finished_asked(&mut self, now: Instant, ended: Ended) {
        if ended != Ended::Failed {
            self.finished(now, ended);
        }
    }

    /// The target's settings or credentials changed (or its interval): due again at once.
    pub fn reset(&mut self, now: Instant, interval: Duration) {
        self.interval = interval;
        self.stopped = false;
        self.failures = 0;
        self.next = now;
    }
}

/// One target's run lock, clock and wake-up.
pub struct Slot {
    pub(crate) running: tokio::sync::Mutex<()>,
    pub(crate) timing: Mutex<Timing>,
    pub(crate) wake: Notify,
}

impl Slot {
    pub(crate) fn timing(&self) -> std::sync::MutexGuard<'_, Timing> {
        self.timing.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Every target's slot, and the background tasks when the scheduler is on (`serve`; tests run
/// targets by hand).
pub struct Syncs {
    slots: Mutex<HashMap<(String, String), Arc<Slot>>>,
    pub(crate) scheduler: bool,
    pub(crate) debounce: Duration,
    pub(crate) manual_gap: Duration,
    state: OnceLock<Weak<AppState>>,
}

impl Syncs {
    pub fn new(scheduler: bool, debounce: Duration, manual_gap: Duration) -> Self {
        Self {
            slots: Mutex::default(),
            scheduler,
            debounce,
            manual_gap,
            state: OnceLock::new(),
        }
    }

    pub(crate) fn bind(&self, state: Weak<AppState>) {
        let _ = self.state.set(state);
    }

    fn slots(&self) -> std::sync::MutexGuard<'_, HashMap<(String, String), Arc<Slot>>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The target's slot, created (and its task started) on first use.
    pub(crate) fn slot(&self, vault: &str, target: &str, interval: Duration) -> Arc<Slot> {
        let key = (vault.to_string(), target.to_string());
        let mut slots = self.slots();
        if let Some(slot) = slots.get(&key) {
            return slot.clone();
        }
        let slot = Arc::new(Slot {
            running: tokio::sync::Mutex::new(()),
            timing: Mutex::new(Timing::new(
                Instant::now(),
                interval,
                self.debounce,
                self.manual_gap,
            )),
            wake: Notify::new(),
        });
        slots.insert(key.clone(), slot.clone());
        if let (true, Some(state)) = (self.scheduler, self.state.get()) {
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(task(state.clone(), key, Arc::downgrade(&slot)));
            }
        }
        slot
    }

    /// A removed target: its task ends.
    pub(crate) fn remove(&self, vault: &str, target: &str) {
        if let Some(slot) = self
            .slots()
            .remove(&(vault.to_string(), target.to_string()))
        {
            slot.wake.notify_one();
        }
    }

    /// A local write through the app on `vault` (never one of the engine's).
    pub(crate) fn touched(&self, vault: &str) {
        let now = Instant::now();
        for ((v, _), slot) in self.slots().iter() {
            if v == vault {
                slot.timing().touched(now);
                slot.wake.notify_one();
            }
        }
    }

    /// The vault list changed: every configured target has its slot (and task); removed ones
    /// end.
    pub(crate) fn refresh(&self, targets: &[(String, String, Duration)]) {
        if !self.scheduler {
            return;
        }
        let gone: Vec<(String, String)> = self
            .slots()
            .keys()
            .filter(|(v, t)| !targets.iter().any(|(tv, tt, _)| tv == v && tt == t))
            .cloned()
            .collect();
        for (vault, target) in gone {
            self.remove(&vault, &target);
        }
        for (vault, target, interval) in targets {
            self.slot(vault, target, *interval);
        }
    }
}

/// A target's background task: waits for its next due time (or a wake-up), runs it, and ends
/// once the slot is removed or the server goes.
async fn task(state: Weak<AppState>, (vault, target): (String, String), slot: Weak<Slot>) {
    loop {
        let (due, wake) = {
            let Some(slot) = slot.upgrade() else { return };
            let due = slot.timing().due();
            (due, slot)
        };
        let far = Instant::now() + Duration::from_secs(24 * 3600);
        tokio::select! {
            _ = wake.wake.notified() => {}
            _ = tokio::time::sleep_until(due.unwrap_or(far)) => {}
        }
        drop(wake);
        let (Some(state), Some(slot)) = (state.upgrade(), slot.upgrade()) else {
            return;
        };
        if !slot.timing().is_due(Instant::now()) {
            continue;
        }
        // A run moves the clock itself; a target that could not run (module off) waits an
        // interval.
        if !super::engine::scheduled(&state, &vault, &target).await {
            slot.timing().finished(Instant::now(), Ended::Ok);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    fn timing(now: Instant) -> Timing {
        Timing::new(now, 5 * MIN, 2 * MIN, Duration::from_secs(10))
    }

    #[test]
    fn a_target_runs_on_start_then_every_interval_and_after_writes() {
        let t0 = Instant::now();
        let mut t = timing(t0);
        assert_eq!(t.due(), Some(t0));
        t.finished(t0, Ended::Ok);
        assert_eq!(t.due(), Some(t0 + 5 * MIN));
        // Writes debounce: 2 min after the last one, before the interval.
        t.touched(t0 + MIN);
        t.touched(t0 + MIN + MIN / 2);
        assert_eq!(t.due(), Some(t0 + 3 * MIN + MIN / 2));
        // A write late in the interval does not push the interval run back.
        t.finished(t0 + 4 * MIN, Ended::Ok);
        t.touched(t0 + 8 * MIN);
        assert_eq!(t.due(), Some(t0 + 9 * MIN));
    }

    #[test]
    fn failures_back_off_and_credentials_stop_the_target() {
        let t0 = Instant::now();
        let mut t = timing(t0);
        assert!(t.wanted(t0));
        // A run that began since it was asked for has done the work.
        t.started(t0 + MIN);
        assert!(!t.wanted(t0));
        assert!(t.wanted(t0 + 2 * MIN));
        t.finished(t0, Ended::Failed);
        assert_eq!(t.due(), Some(t0 + 10 * MIN));
        // The app opened or left does not wait for the backoff, and failing then adds nothing
        // to it.
        assert!(t.wanted(t0 + 2 * MIN));
        t.finished_asked(t0 + 2 * MIN, Ended::Failed);
        assert_eq!(t.due(), Some(t0 + 10 * MIN));
        t.finished(t0, Ended::Failed);
        assert_eq!(t.due(), Some(t0 + 20 * MIN));
        // Writes do not shorten a backoff.
        t.touched(t0);
        assert_eq!(t.due(), Some(t0 + 20 * MIN));
        for _ in 0..20 {
            t.finished(t0, Ended::Failed);
        }
        assert_eq!(t.due(), Some(t0 + Duration::from_secs(6 * 3600)));
        t.finished(t0, Ended::Ok);
        assert_eq!(t.due(), Some(t0 + 5 * MIN));
        // 401 / 403: nothing runs by itself, writes included, until the settings change.
        t.finished(t0, Ended::Stopped);
        assert!(!t.wanted(t0 + 24 * 60 * MIN));
        t.touched(t0);
        assert_eq!(t.due(), None);
        t.reset(t0 + MIN, 5 * MIN);
        assert_eq!(t.due(), Some(t0 + MIN));
    }

    #[test]
    fn sync_now_runs_at_most_once_per_ten_seconds() {
        let t0 = Instant::now();
        let mut t = timing(t0);
        assert!(t.manual(t0).is_ok());
        assert_eq!(
            t.manual(t0 + Duration::from_secs(4)),
            Err(Duration::from_secs(6))
        );
        assert!(t.manual(t0 + Duration::from_secs(10)).is_ok());
    }
}
