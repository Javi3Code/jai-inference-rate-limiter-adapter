//! Wait queue abstraction for the rate limiter.

use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// Backend for the wait queue.
pub trait WaitQueue: Send + Sync {
    /// Block until a slot becomes available, or until `timeout` elapses.
    fn wait(&self, timeout: Duration) -> bool;
    /// Signal that a slot has been returned to the pool.
    fn notify(&self);
}

/// Default in-process wait queue using `Condvar`.
pub struct NoWaitQueue {
    lock: Mutex<()>,
    cvar: Condvar,
}

impl NoWaitQueue {
    pub fn new() -> Self {
        Self {
            lock: Mutex::new(()),
            cvar: Condvar::new(),
        }
    }
}

impl Default for NoWaitQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl WaitQueue for NoWaitQueue {
    fn wait(&self, timeout: Duration) -> bool {
        let guard = self.lock.lock().unwrap();
        let (_guard, result) = self.cvar.wait_timeout(guard, timeout).unwrap();
        !result.timed_out()
    }

    fn notify(&self) {
        self.cvar.notify_one();
    }
}
