//! The one writing-session clock of a vault (ADR-035 § 4, ADR-036 § 2): per author, an idle
//! pause reset by each write, shorter after a long run of writes. The vault's snapshotter holds
//! the sessions and their timers; when one ends it commits that author's group and tells the
//! version store.

use std::collections::BTreeMap;
use std::time::Duration;

use tokio::time::Instant;

use crate::snapshot::Author;

/// An author's writing session: over once `delay` passed since `last`.
pub(crate) struct Activity {
    since: Instant,
    last: Instant,
    delay: Duration,
    pub(crate) token: u64,
    /// Its timer fired: the version store was told.
    pub(crate) ended: bool,
}

pub(crate) type Sessions = BTreeMap<Author, Activity>;

impl Activity {
    pub(crate) fn idle(&self, now: Instant) -> bool {
        now - self.last >= self.delay
    }

    /// The time left before it ends.
    pub(crate) fn remaining(&self) -> Duration {
        self.delay.saturating_sub(self.last.elapsed())
    }

    /// As if its author had paused long enough.
    #[cfg(test)]
    pub(crate) fn expire(&mut self) {
        self.delay = Duration::ZERO;
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Timing {
    /// The pause that ends a session.
    pub(crate) idle: Duration,
    /// The writing time after which `long_pause` is enough.
    pub(crate) long_after: Duration,
    pub(crate) long_pause: Duration,
}

impl Timing {
    /// A write by `author`: `(token, delay)` of the timer to arm. The session ends when it
    /// fires and no later write changed the token.
    pub(crate) fn touch(&self, sessions: &mut Sessions, author: Author) -> (u64, Duration) {
        let now = Instant::now();
        let activity = sessions.entry(author).or_insert(Activity {
            since: now,
            last: now,
            delay: self.idle,
            token: 0,
            ended: false,
        });
        // A pause long enough to have ended it starts a new session.
        if activity.ended || now - activity.last >= activity.delay {
            activity.since = now;
        }
        activity.delay = match now - activity.since >= self.long_after {
            true => self.long_pause,
            false => self.idle,
        };
        activity.last = now;
        activity.token += 1;
        activity.ended = false;
        (activity.token, activity.delay)
    }
}
