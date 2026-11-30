//! Core semaphore: bounded slot pool with TTL zombie reclamation.
//!
//! A single `Mutex<PoolState>` guards everything. Capacity is the invariant:
//! at any instant, active leases never exceed `max_concurrent`.
//!
//! - A lease's TTL deadline starts when it is **acquired**, so a lease held
//!   longer than `slot_ttl` is a zombie and reclaim frees its capacity.
//! - Every lease carries a generation number; a `Slot` dropped after its
//!   lease was already reclaimed is a no-op, so zombie drops can never
//!   resurrect capacity.
//! - Reclaim runs lazily inside acquire paths and manually via
//!   [`crate::RateLimiter::reclaim`]; no background thread is needed.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// A lease on the pool. Dropping it releases the capacity — unless the lease
/// was already reclaimed, in which case the drop is a no-op.
pub struct Slot {
    id: usize,
    generation: u64,
    pool: Arc<Pool>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.pool.release(self.id, self.generation);
    }
}

/// An active lease: expiry deadline plus its generation.
struct Lease {
    deadline: Instant,
    generation: u64,
}

/// State protected by one mutex.
struct PoolState {
    /// Free slot ids available for reuse.
    free: VecDeque<usize>,
    /// Leases indexed by id; `None` when the id is free or was reclaimed.
    active: Vec<Option<Lease>>,
    /// Number of active leases (invariant: `<= max_concurrent`).
    in_use: usize,
    /// Monotonic lease generation; invalidates stale `Slot` keys.
    next_generation: u64,
}

/// Internal state shared between the semaphore and all slots.
struct Pool {
    state: Mutex<PoolState>,
    cvar: Condvar,
    max_concurrent: usize,
    slot_ttl: Duration,
    rpm: Option<crate::window::SlidingWindow>,
    self_ref: OnceLock<Arc<Pool>>,
}

impl Pool {
    fn new(max_concurrent: usize, slot_ttl: Duration, rpm: Option<crate::window::SlidingWindow>) -> Self {
        Self {
            state: Mutex::new(PoolState {
                free: VecDeque::new(),
                active: Vec::new(),
                in_use: 0,
                next_generation: 0,
            }),
            cvar: Condvar::new(),
            max_concurrent,
            slot_ttl,
            rpm,
            self_ref: OnceLock::new(),
        }
    }

    fn init_self_ref(&self, this: Arc<Pool>) {
        let _ = self.self_ref.set(this);
    }

    fn self_arc(&self) -> Arc<Pool> {
        self.self_ref.get().expect("pool not initialized").clone()
    }

    /// Reclaim zombie leases (held past their deadline), returning their ids
    /// to the free list so the pool stays bounded. Returns the count.
    /// Caller must hold the lock.
    fn reclaim_expired_locked(state: &mut PoolState, now: Instant) -> usize {
        let mut reclaimed = 0;
        for (id, slot) in state.active.iter_mut().enumerate() {
            if let Some(lease) = slot {
                if lease.deadline <= now {
                    *slot = None;
                    state.free.push_back(id);
                    reclaimed += 1;
                }
            }
        }
        state.in_use -= reclaimed;
        reclaimed
    }

    /// Start a new lease. Caller must hold the lock and have capacity checked
    /// AFTER lazy reclaim. Returns the (id, generation) key for the new Slot.
    fn start_lease_locked(state: &mut PoolState, ttl: Duration, now: Instant) -> (usize, u64) {
        let generation = state.next_generation;
        state.next_generation += 1;
        state.in_use += 1;
        let lease = Lease {
            deadline: now + ttl,
            generation,
        };
        match state.free.pop_front() {
            Some(id) => {
                state.active[id] = Some(lease);
                (id, generation)
            }
            None => {
                let id = state.active.len();
                state.active.push(Some(lease));
                (id, generation)
            }
        }
    }

    /// Release a lease. Stale keys (already reclaimed) are no-ops.
    fn release(&self, id: usize, generation: u64) {
        let mut state = self.state.lock().unwrap();
        if let Some(lease) = &state.active[id] {
            if lease.generation == generation {
                state.active[id] = None;
                state.in_use -= 1;
                state.free.push_back(id);
                drop(state);
                self.cvar.notify_one();
            }
        }
    }

    /// Try to acquire without blocking.
    fn try_acquire(&self) -> Option<Slot> {
        let mut state = self.state.lock().unwrap();
        let now = Instant::now();
        Self::reclaim_expired_locked(&mut state, now);
        if state.in_use >= self.max_concurrent {
            return None;
        }
        if let Some(window) = &self.rpm {
            if !window.try_record(now) {
                return None;
            }
        }
        let (id, generation) = Self::start_lease_locked(&mut state, self.slot_ttl, now);
        Some(Slot {
            id,
            generation,
            pool: self.self_arc(),
        })
    }

    /// Acquire, blocking until a lease is available. The condvar wait is
    /// deadline-aware: even without any notification, a lease expiring on its
    /// own wakes us up within `slot_ttl` (at worst), so there is no busy
    /// polling and no starvation. Returns `Err` only for permanently
    /// exhausted configurations (zero concurrency or zero RPM limit).
    fn acquire_blocking(&self) -> Result<Slot, crate::ExhaustedError> {
        let mut state = self.state.lock().unwrap();
        loop {
            let now = Instant::now();
            Self::reclaim_expired_locked(&mut state, now);
            if state.in_use < self.max_concurrent {
                let admissible = match &self.rpm {
                    Some(window) => window.try_record(now),
                    None => true,
                };
                if admissible {
                    let (id, generation) = Self::start_lease_locked(&mut state, self.slot_ttl, now);
                    return Ok(Slot {
                        id,
                        generation,
                        pool: self.self_arc(),
                    });
                }
            }
            // Wait until a slot is returned, a lease expires, or the RPM
            // window slides — whichever comes first.
            let lease_wait = state
                .active
                .iter()
                .flatten()
                .map(|lease| lease.deadline)
                .min();
            let rpm_wait = self.rpm.as_ref().and_then(|window| window.next_free_at(now));
            let wait_until = [lease_wait, rpm_wait].into_iter().flatten().min();
            let timeout = match wait_until {
                Some(deadline) => deadline.saturating_duration_since(now),
                // No wake source exists only when the configuration can
                // never admit a request (zero limits): surface exhaustion
                // instead of parking forever.
                None => return Err(crate::ExhaustedError),
            };
            let (guard, _) = self
                .cvar
                .wait_timeout(
                    state,
                    if timeout.is_zero() {
                        Duration::from_millis(1)
                    } else {
                        timeout
                    },
                )
                .unwrap();
            state = guard;
        }
    }

    /// Reclaim zombie leases. Returns the count reclaimed.
    fn reclaim_expired(&self) -> usize {
        let mut state = self.state.lock().unwrap();
        Self::reclaim_expired_locked(&mut state, Instant::now())
    }

    /// Count zombie leases without reclaiming them.
    fn count_expired(&self) -> usize {
        let state = self.state.lock().unwrap();
        let now = Instant::now();
        state
            .active
            .iter()
            .flatten()
            .filter(|lease| lease.deadline <= now)
            .count()
    }
}

/// Thread-safe semaphore that manages the bounded slot pool.
#[derive(Clone)]
pub struct Semaphore {
    pool: Arc<Pool>,
}

impl Semaphore {
    pub fn new(
        max_concurrent: usize,
        slot_ttl: Duration,
        rpm: Option<crate::window::SlidingWindow>,
    ) -> Self {
        let pool = Arc::new(Pool::new(max_concurrent, slot_ttl, rpm));
        pool.init_self_ref(Arc::clone(&pool));
        Self { pool }
    }

    /// Acquire a lease. Blocks until one is available. Returns `Err` only
    /// for permanently exhausted configurations (zero concurrency or zero
    /// RPM limit).
    pub fn acquire(&self) -> Result<Slot, crate::ExhaustedError> {
        self.pool.acquire_blocking()
    }

    /// Try to acquire a lease without blocking.
    pub fn try_acquire(&self) -> Option<Slot> {
        self.pool.try_acquire()
    }

    /// Reclaim expired leases. Returns the count reclaimed.
    pub fn reclaim_expired(&self) -> usize {
        self.pool.reclaim_expired()
    }

    /// Count expired leases without reclaiming.
    pub fn count_expired(&self) -> usize {
        self.pool.count_expired()
    }
}

#[cfg(test)]
mod regression_specs {
    use super::*;

    /// Reclaimed lease ids must return to the free list so `active` stays
    /// bounded by max_concurrent across zombie cycles (verifier blocker).
    #[test]
    fn reclaim_returns_ids_to_free_list() {
        let sem = Semaphore::new(2, Duration::from_millis(20), None);
        let _s1 = sem.try_acquire().unwrap();
        let _s2 = sem.try_acquire().unwrap();
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(sem.reclaim_expired(), 2);
        {
            let state = sem.pool.state.lock().unwrap();
            assert_eq!(state.free.len(), 2, "reclaimed ids must be reusable");
        }
        let _a = sem.try_acquire().expect("capacity after reclaim");
        let _b = sem.try_acquire().expect("capacity after reclaim");
        assert!(sem.try_acquire().is_none(), "capacity stays bounded at max");
        let state = sem.pool.state.lock().unwrap();
        assert!(
            state.active.len() <= 2,
            "active leaked {} ids; free={:?}",
            state.active.len(),
            state.free
        );
        assert_eq!(
            state.in_use,
            state.active.iter().flatten().count(),
            "in_use must equal live lease count"
        );
    }

    /// Zero limits must surface exhaustion instead of parking forever.
    #[test]
    fn degenerate_zero_limits_surface_exhausted() {
        let sem = Semaphore::new(0, Duration::from_secs(30), None);
        assert!(sem.try_acquire().is_none());
        assert!(sem.acquire().is_err(), "zero concurrency must not hang");

        let window = crate::window::SlidingWindow::new(0, Duration::from_secs(60));
        let sem = Semaphore::new(5, Duration::from_secs(30), Some(window));
        assert!(sem.try_acquire().is_none());
        assert!(sem.acquire().is_err(), "zero RPM must not hang");
    }
}
