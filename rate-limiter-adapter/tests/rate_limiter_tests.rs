//! Tests para el rate limiter core.

use jai_inference_rate_limiter_adapter::{Config, RateLimiter};
use std::sync::{Arc, Barrier};
use std::time::Duration;

#[test]
fn basic_acquire_and_drop() {
    let config = Config::builder()
        .max_concurrent(2)
        .slot_ttl(Duration::from_secs(30))
        .reclaim_interval(Duration::from_secs(10))
        .build();
    let rl = RateLimiter::new(config);

    let _slot1 = rl.acquire().expect("should acquire first slot");
    let _slot2 = rl.try_acquire().expect("second slot should be available");
    assert!(rl.try_acquire().is_none(), "third should be blocked");

    drop(_slot2);
    assert!(rl.try_acquire().is_some(), "slot freed after drop");
}

#[test]
fn concurrent_acquires() {
    let config = Config::builder()
        .max_concurrent(3)
        .slot_ttl(Duration::from_secs(30))
        .reclaim_interval(Duration::from_secs(10))
        .build();
    let rl = Arc::new(RateLimiter::new(config));
    
    let barrier = Arc::new(Barrier::new(5));
    let mut handles = Vec::new();

    for i in 0..5 {
        let rl = Arc::clone(&rl);
        let barrier = Arc::clone(&barrier);
        let handle = std::thread::spawn(move || {
            barrier.wait();
            let slot = rl.acquire().expect("should acquire");
            if i % 2 == 0 {
                std::thread::sleep(Duration::from_millis(50));
            }
            drop(slot);
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().expect("thread should not panic");
    }
}

#[test]
fn reclaim_and_reuse() {
    let config = Config::builder()
        .max_concurrent(2)
        .slot_ttl(Duration::from_millis(50))
        .reclaim_interval(Duration::from_millis(20))
        .build();
    let rl = RateLimiter::new(config);

    let _s1 = rl.acquire().expect("slot 1");
    let _s2 = rl.acquire().expect("slot 2");
    assert!(rl.try_acquire().is_none());

    std::thread::sleep(Duration::from_millis(100));

    let _ = rl.reclaim();

    assert!(rl.try_acquire().is_some(), "should have free slots after TTL");
    drop(rl);
}

#[test]
fn concurrent_threads_wait_for_slot() {
    let config = Config::builder()
        .max_concurrent(1)
        .slot_ttl(Duration::from_secs(30))
        .reclaim_interval(Duration::from_secs(10))
        .build();
    let rl = Arc::new(RateLimiter::new(config));
    
    let barrier = Arc::new(Barrier::new(3));
    let mut handles = Vec::new();

    for _ in 0..3 {
        let rl = Arc::clone(&rl);
        let barrier = Arc::clone(&barrier);
        let handle = std::thread::spawn(move || {
            barrier.wait();
            let slot = rl.acquire().expect("should acquire");
            drop(slot);
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().expect("thread should not panic");
    }
}

#[test]
fn shared_pool_across_clones() {
    let config = Config::builder().max_concurrent(3).build();
    let rl1 = RateLimiter::new(config);
    let rl2 = rl1.clone();
    
    let _s1 = rl1.acquire().expect("rl1 slot");
    let _s2 = rl2.acquire().expect("rl2 slot");
    
    // Total pool is shared — 3 slots, 2 taken → 1 free
    let _third = rl1.try_acquire().expect("1 slot still free");
    assert!(rl1.try_acquire().is_none(), "pool exhausted after 3 acquires");
}
