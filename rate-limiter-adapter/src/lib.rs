//! jai-inference-rate-limiter-adapter — slot-based concurrency control with TTL reclamation.
//!
//! A lightweight, provider-agnostic rate limiter for AI inference endpoints.
//! Acquire a **Slot**, hold it while making a request, and drop it when done.
//! Leases held past their TTL are reclaimed lazily on acquire, so the pool
//! never starves and never exceeds `max_concurrent`.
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

mod semaphore;
mod window;

use std::time::Duration;

pub use semaphore::Slot;

/// Default length of the requests-per-minute window.
const DEFAULT_RATE_WINDOW: Duration = Duration::from_secs(60);

/// Configuration for the rate limiter.
#[derive(Debug, Clone)]
pub struct Config {
    /// Maximum concurrent slots allowed.
    pub max_concurrent: usize,
    /// How long a lease may be held before it's reclaimed (even if not dropped).
    pub slot_ttl: Duration,
    /// Maximum requests admitted per rate window (exact sliding window).
    /// `None` disables request-rate limiting (concurrency only).
    pub max_requests_per_minute: Option<usize>,
    /// Length of the request-rate window. Defaults to one minute.
    pub rate_window: Duration,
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
            slot_ttl: Duration::from_secs(10),
            max_requests_per_minute: None,
            rate_window: DEFAULT_RATE_WINDOW,
        }
    }
}

/// Builder for [`Config`].
#[derive(Debug, Clone)]
pub struct Builder {
    max_concurrent: usize,
    slot_ttl: Duration,
    max_requests_per_minute: Option<usize>,
    rate_window: Duration,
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

    /// TTL per lease before forced reclamation.
    pub fn slot_ttl(mut self, value: Duration) -> Self {
        self.slot_ttl = value;
        self
    }

    /// Maximum requests per rate window (sliding). Disables RPM limiting
    /// when unset.
    pub fn max_requests_per_minute(mut self, value: usize) -> Self {
        self.max_requests_per_minute = Some(value);
        self
    }

    /// Length of the request-rate window (default: one minute).
    pub fn rate_window(mut self, value: Duration) -> Self {
        self.rate_window = value;
        self
    }

    /// Build the config.
    pub fn build(self) -> Config {
        Config {
            max_concurrent: self.max_concurrent,
            slot_ttl: self.slot_ttl,
            max_requests_per_minute: self.max_requests_per_minute,
            rate_window: self.rate_window,
        }
    }
}

impl Default for Builder {
    fn default() -> Self {
        Self {
            max_concurrent: 5,
            slot_ttl: Duration::from_secs(10),
            max_requests_per_minute: None,
            rate_window: DEFAULT_RATE_WINDOW,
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

/// A rate limiter with bounded concurrency and lazy TTL reclamation.
///
/// Thread-safe: it can be cloned (each clone shares the same internal state)
/// and passed across threads.
#[derive(Clone)]
pub struct RateLimiter {
    semaphore: semaphore::Semaphore,
}

impl RateLimiter {
    /// Create a new rate limiter with the given configuration.
    pub fn new(config: Config) -> Self {
        let rpm = config
            .max_requests_per_minute
            .map(|limit| window::SlidingWindow::new(limit, config.rate_window));
        Self {
            semaphore: semaphore::Semaphore::new(config.max_concurrent, config.slot_ttl, rpm),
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

    /// Count expired leases without reclaiming.
    pub fn count_expired(&self) -> usize {
        self.semaphore.count_expired()
    }
}
