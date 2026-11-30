//! Exact sliding-window rate limiter (requests per window).
//!
//! Keeps a `VecDeque` of grant timestamps; a timestamp leaves the window
//! `window` after it was recorded. Memory is bounded by `limit` entries.
//! Zero dependencies, one short mutex critical section per call.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Shared sliding window counter.
pub(crate) struct SlidingWindow {
    timestamps: Mutex<VecDeque<Instant>>,
    limit: usize,
    window: Duration,
}

impl SlidingWindow {
    pub(crate) fn new(limit: usize, window: Duration) -> Self {
        Self {
            timestamps: Mutex::new(VecDeque::with_capacity(limit)),
            limit,
            window,
        }
    }

    /// Drop timestamps that have left the window. Caller holds the lock.
    fn prune_locked(timestamps: &mut VecDeque<Instant>, now: Instant, window: Duration) {
        while let Some(&front) = timestamps.front() {
            if now.saturating_duration_since(front) >= window {
                timestamps.pop_front();
            } else {
                break;
            }
        }
    }

    /// Try to record a request at `now`. Returns false when the window is full.
    pub(crate) fn try_record(&self, now: Instant) -> bool {
        let mut timestamps = self.timestamps.lock().unwrap();
        Self::prune_locked(&mut timestamps, now, self.window);
        if timestamps.len() >= self.limit {
            return false;
        }
        timestamps.push_back(now);
        true
    }

    /// Earliest instant at which a new request could be recorded, or `None`
    /// when a request is admissible right now.
    pub(crate) fn next_free_at(&self, now: Instant) -> Option<Instant> {
        let mut timestamps = self.timestamps.lock().unwrap();
        Self::prune_locked(&mut timestamps, now, self.window);
        timestamps.front().map(|&front| front + self.window)
    }
}
