//! Background TTL reclamation thread.

use std::thread;
use std::time::Duration;

use crate::semaphore::Semaphore;

/// Token to shut down the reclaim thread.
#[allow(dead_code)]
struct ShutdownToken(std::sync::mpsc::Sender<()>);

/// Handle to the reclaim thread.
pub struct ReclaimHandle {
    #[allow(dead_code)]
    token: std::sync::Mutex<Option<ShutdownToken>>,
}

pub struct ReclaimThread {
    semaphore: Semaphore,
    interval: Duration,
}

impl ReclaimThread {
    pub fn new(semaphore: Semaphore, interval: Duration) -> (Self, ReclaimHandle) {
        let (tx, _rx) = std::sync::mpsc::channel();
        let handle = ReclaimHandle {
            token: std::sync::Mutex::new(Some(ShutdownToken(tx))),
        };
        (Self { semaphore, interval }, handle)
    }

    pub fn spawn(self) {
        let interval = self.interval;
        let sem = self.semaphore.clone();

        thread::Builder::new()
            .name("rate-limiter-reclaim".to_string())
            .spawn(move || {
                loop {
                    thread::sleep(interval);
                    let reclaimed = sem.reclaim_expired();
                    if reclaimed > 0 {
                        // Slots were recycled
                    }
                }
            })
            .expect("failed to spawn reclaim thread");
    }
}

impl ReclaimHandle {
    #[allow(dead_code)]
    /// Signal the reclaim thread to shut down.
    pub fn shutdown(self) {
        if let Some(token) = &mut *self.token.lock().unwrap() {
            let _ = token.0.send(());
        }
    }
}
