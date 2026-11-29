//! jai-inference-rate-limiter-adapter — slot-based concurrency control with TTL reclamation.
//!
//! A lightweight, provider-agnostic rate limiter for AI inference endpoints.
//! Acquire a **Slot**, hold it while making a request, and drop it when done.
//! Slots that are never dropped are reclaimed after a configurable TTL so the
//! pool never starves.
//!
//! # Architecture
//!
//! The adapter is **agnostic** — any provider can use it. Concrete providers
//! (OMLX, Nan, etc.) are separate crates that depend on this one.
//!
//! ```text
//! rate-limiter-adapter (core)
//!   ├── omlx-provider     (plugin)
//!   ├── nan-provider      (plugin)
//!   └── pi-extension      (plugin)
//! ```
//!
//! # Example
//!
//! ```no_run
//! use jai_inference_rate_limiter_adapter::{Config, RateLimiter};
//!
//! let config = Config::builder()
//!     .max_concurrent(5)
//!     .slot_ttl(std::time::Duration::from_secs(300))
//!     .build();
//! let rl = RateLimiter::new(config);
//! let slot = rl.acquire().expect("rate limited");
//! // … make the inference request …
//! drop(slot); // returns the slot to the pool
//! ```

mod reclaim;
mod semaphore;
mod wait_queue;

use std::sync::Arc;
use std::time::Duration;

pub use semaphore::Slot;
pub use wait_queue::{NoWaitQueue, WaitQueue};

/// Configuration for the rate limiter.
#[derive(Debug, Clone)]
pub struct Config {
    /// Maximum concurrent slots allowed.
    pub max_concurrent: usize,
    /// How long a slot lives before it's reclaimed (even if not dropped).
    pub slot_ttl: Duration,
    /// How often the reclaim thread runs.
    pub reclaim_interval: Duration,
}

impl Config {
    /// Returns a builder with sane defaults.
    pub fn builder() -> Builder {
        Builder::new()
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_concurrent: 5,
            slot_ttl: Duration::from_secs(10),    // max 10s — zombie slots recover fast
            reclaim_interval: Duration::from_secs(3), // reclaim every 3s
        }
    }
}

/// Builder for [`Config`].
#[derive(Debug, Clone)]
pub struct Builder {
    max_concurrent: usize,
    slot_ttl: Duration,
    reclaim_interval: Duration,
}

impl Builder {
    fn new() -> Self {
        Self::default()
    }

    /// Maximum concurrent slots.
    pub fn max_concurrent(mut self, value: usize) -> Self {
        self.max_concurrent = value;
        self
    }

    /// TTL per slot before forced reclamation.
    pub fn slot_ttl(mut self, value: Duration) -> Self {
        self.slot_ttl = value;
        self
    }

    /// Reclaim thread interval.
    pub fn reclaim_interval(mut self, value: Duration) -> Self {
        self.reclaim_interval = value;
        self
    }

    /// Build the config.
    pub fn build(self) -> Config {
        Config {
            max_concurrent: self.max_concurrent,
            slot_ttl: self.slot_ttl,
            reclaim_interval: self.reclaim_interval,
        }
    }
}

impl Default for Builder {
    fn default() -> Self {
        Self {
            max_concurrent: 5,
            slot_ttl: Duration::from_secs(10),
            reclaim_interval: Duration::from_secs(3),
        }
    }
}

/// Error returned when the rate limiter is exhausted.
#[derive(Debug)]
pub struct ExhaustedError;

impl std::fmt::Display for ExhaustedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "rate limit exhausted")
    }
}

impl std::error::Error for ExhaustedError {}

/// A rate limiter with bounded concurrency and TTL reclamation.
///
/// Thread-safe: it can be cloned (each clone shares the same internal state)
/// and passed across threads.
#[derive(Clone)]
pub struct RateLimiter {
    semaphore: semaphore::Semaphore,
    _handle: Arc<reclaim::ReclaimHandle>,
}

impl RateLimiter {
    /// Create a new rate limiter with the given configuration.
    pub fn new(config: Config) -> Self {
        let semaphore = semaphore::Semaphore::new(config.max_concurrent, config.slot_ttl);
        let (_thread, handle) = reclaim::ReclaimThread::new(semaphore.clone(), config.reclaim_interval);
        _thread.spawn();
        Self {
            semaphore,
            _handle: Arc::new(handle),
        }
    }

    /// Acquire a slot. Blocks until one is available.
    pub fn acquire(&self) -> Result<Slot, ExhaustedError> {
        self.semaphore.acquire()
    }

    /// Try to acquire a slot without blocking.
    pub fn try_acquire(&self) -> Option<Slot> {
        self.semaphore.try_acquire()
    }

    /// Manually trigger a reclaim cycle.
    pub fn reclaim(&self) -> usize {
        self.semaphore.reclaim_expired()
    }

    /// Count expired slots without reclaiming.
    pub fn count_expired(&self) -> usize {
        self.semaphore.count_expired()
    }
}
