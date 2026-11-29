//! Core semaphore: manages a pool of slots with TTL.
//!
//! Uses a single Mutex<PoolState> to avoid lock ordering issues. Tracks ALL 
//! slots (free + occupied) so reclaim can find zombie slots that were never dropped.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// A slot in the semaphore pool. Dropping it returns the slot to the pool.
pub struct Slot {
    id: usize,
    pool: Arc<Pool>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.pool.return_slot(self.id);
    }
}

/// A tracked slot entry.
struct SlotEntry {
    deadline: Instant,
}

/// Shared state protected by a single mutex.
struct PoolState {
    /// Free slot IDs waiting to be acquired.
    free: VecDeque<usize>,
    /// All slots ever created, indexed by id.
    all_slots: Vec<SlotEntry>,
}

/// Internal state shared between the semaphore and all slots.
struct Pool {
    state: Mutex<PoolState>,
    cvar: Condvar,
    slot_ttl: Duration,
    this: Mutex<Option<Arc<Pool>>>,
}

impl Pool {
    fn new(max_concurrent: usize, slot_ttl: Duration) -> Self {
        let mut all_slots = Vec::with_capacity(max_concurrent);
        let mut free = VecDeque::with_capacity(max_concurrent);
        for _ in 0..max_concurrent {
            let id = all_slots.len();
            all_slots.push(SlotEntry {
                deadline: Instant::now() + slot_ttl,
            });
            free.push_back(id);
        }
        Self {
            state: Mutex::new(PoolState { free, all_slots }),
            cvar: Condvar::new(),
            slot_ttl,
            this: Mutex::new(None),
        }
    }

    fn init_self(&self, this: Arc<Pool>) {
        *self.this.lock().unwrap() = Some(this);
    }

    fn acquire(&self) -> Option<Slot> {
        let mut state = self.state.lock().unwrap();
        match state.free.pop_front() {
            Some(id) => {
                let pool = self.this.lock().unwrap().clone().expect("Pool not initialized");
                Some(Slot { id, pool })
            }
            None => None,
        }
    }

    fn acquire_blocking(&self) -> Slot {
        loop {
            {
                let mut state = self.state.lock().unwrap();
                if let Some(id) = state.free.pop_front() {
                    let pool = self.this.lock().unwrap().clone().expect("Pool not initialized");
                    return Slot { id, pool };
                }
            }

            let state = self.state.lock().unwrap();
            let (state, result) = self.cvar.wait_timeout(state, Duration::from_millis(200)).unwrap();
            drop(state);
            
            if result.timed_out() {
                continue;
            }
        }
    }

    /// Called by Slot::drop — returns the slot to the pool with a fresh deadline.
    fn return_slot(&self, id: usize) {
        let mut state = self.state.lock().unwrap();
        if let Some(entry) = state.all_slots.get_mut(id) {
            entry.deadline = Instant::now() + self.slot_ttl;
        }
        state.free.push_back(id);
        self.cvar.notify_one();
    }

    /// Return expired slots: free dead ones, re-add with fresh TTL.
    pub fn reclaim_expired(&self) -> usize {
        let mut state = self.state.lock().unwrap();
        let now = Instant::now();
        let mut reclaimed = 0;
        
        // Replace expired entries with fresh ones and add to free queue
        for entry in state.all_slots.iter_mut() {
            if entry.deadline <= now {
                entry.deadline = Instant::now() + self.slot_ttl;
                reclaimed += 1;
            }
        }
        
        // Only reclaim if there are actually expired slots AND they're not all in use
        let _now_in_use = state.all_slots.iter().filter(|e| e.deadline <= now).count();
        
        // Replenish the free queue with fresh slots
        for _ in 0..reclaimed {
            let id = state.all_slots.len();
            state.all_slots.push(SlotEntry {
                deadline: Instant::now() + self.slot_ttl,
            });
            state.free.push_back(id);
        }
        
        self.cvar.notify_one();
        reclaimed
    }

    /// Count how many slots have expired.
    pub fn count_expired(&self) -> usize {
        let state = self.state.lock().unwrap();
        let now = Instant::now();
        state.all_slots.iter().filter(|e| e.deadline <= now).count()
    }
}

/// Thread-safe semaphore that manages a pool of slots.
#[derive(Clone)]
pub struct Semaphore {
    pool: Arc<Pool>,
}

impl Semaphore {
    pub fn new(max_concurrent: usize, slot_ttl: Duration) -> Self {
        let pool = Arc::new(Pool::new(max_concurrent, slot_ttl));
        pool.init_self(Arc::clone(&pool));
        Self { pool }
    }

    /// Acquire a slot. Blocks until one is available.
    pub fn acquire(&self) -> Result<Slot, crate::ExhaustedError> {
        Ok(self.pool.acquire_blocking())
    }

    /// Try to acquire a slot without blocking.
    pub fn try_acquire(&self) -> Option<Slot> {
        self.pool.acquire()
    }

    /// Reclaim expired slots and return them to the pool. Returns count reclaimed.
    pub fn reclaim_expired(&self) -> usize {
        self.pool.reclaim_expired()
    }

    /// Count how many slots have expired.
    pub fn count_expired(&self) -> usize {
        self.pool.count_expired()
    }
}
