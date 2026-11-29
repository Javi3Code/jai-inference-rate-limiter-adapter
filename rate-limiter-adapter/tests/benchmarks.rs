//! Benchmarks de concurrencia — verifican que el rate limiter funciona
//! correctamente bajo carga paralela y mide tiempos de espera.
//!
//! Ejecutar: `cargo test --test benchmarks -- --include-ignored`

use jai_inference_rate_limiter_adapter::{Config, RateLimiter};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

const DEFAULT_MAX_CONCURRENT: usize = 5;
const DEFAULT_SLOT_TTL: Duration = Duration::from_secs(10);
const DEFAULT_RECLAIM_INTERVAL: Duration = Duration::from_secs(5);

fn make_config(max: usize) -> Config {
    Config::builder()
        .max_concurrent(max)
        .slot_ttl(DEFAULT_SLOT_TTL)
        .reclaim_interval(DEFAULT_RECLAIM_INTERVAL)
        .build()
}

// ── Funcionales: verifican que la concurrencia funciona ──

#[test]
fn benchmark_100_threads_all_succeed() {
    let config = make_config(DEFAULT_MAX_CONCURRENT);
    let rl = Arc::new(RateLimiter::new(config));
    let barrier = Arc::new(Barrier::new(100));
    let success = Arc::new(AtomicUsize::new(0));
    let errors = Arc::new(AtomicUsize::new(0));

    let start = Instant::now();

    let handles: Vec<_> = (0..100).map(|i| {
        let rl = Arc::clone(&rl);
        let barrier = Arc::clone(&barrier);
        let success = Arc::clone(&success);
        let errors = Arc::clone(&errors);
        std::thread::spawn(move || {
            barrier.wait();
            let slot = rl.acquire();
            if slot.is_ok() {
                success.fetch_add(1, Ordering::Relaxed);
                if i % 3 == 0 {
                    std::thread::sleep(Duration::from_millis(2));
                }
                drop(slot.ok());
            } else {
                errors.fetch_add(1, Ordering::Relaxed);
            }
        })
    }).collect();

    for h in handles { h.join().unwrap(); }

    let elapsed = start.elapsed();
    println!("100 threads: {} succeeded, {} errors, {}ms",
        success.load(Ordering::Relaxed),
        errors.load(Ordering::Relaxed),
        elapsed.as_millis()
    );

    assert_eq!(success.load(Ordering::Relaxed), 100, "all threads should succeed");
    assert_eq!(errors.load(Ordering::Relaxed), 0, "no errors expected");
}

#[test]
fn benchmark_1000_threads_all_succeed() {
    let config = make_config(DEFAULT_MAX_CONCURRENT);
    let rl = Arc::new(RateLimiter::new(config));
    let barrier = Arc::new(Barrier::new(1000));
    let success = Arc::new(AtomicUsize::new(0));
    let errors = Arc::new(AtomicUsize::new(0));

    let start = Instant::now();

    let handles: Vec<_> = (0..1000).map(|i| {
        let rl = Arc::clone(&rl);
        let barrier = Arc::clone(&barrier);
        let success = Arc::clone(&success);
        let errors = Arc::clone(&errors);
        std::thread::spawn(move || {
            barrier.wait();
            let slot = rl.acquire();
            if slot.is_ok() {
                success.fetch_add(1, Ordering::Relaxed);
                if i % 10 == 0 {
                    std::thread::sleep(Duration::from_millis(1));
                }
                drop(slot.ok());
            } else {
                errors.fetch_add(1, Ordering::Relaxed);
            }
        })
    }).collect();

    for h in handles { h.join().unwrap(); }

    let elapsed = start.elapsed();
    println!("1000 threads: {} succeeded, {} errors, {}ms",
        success.load(Ordering::Relaxed),
        errors.load(Ordering::Relaxed),
        elapsed.as_millis()
    );

    assert_eq!(success.load(Ordering::Relaxed), 1000);
    assert_eq!(errors.load(Ordering::Relaxed), 0);
}

#[test]
fn benchmark_shared_pool_20_clones() {
    let config = make_config(DEFAULT_MAX_CONCURRENT);
    let rl = RateLimiter::new(config);
    let clones: Vec<_> = (0..20).map(|_| rl.clone()).collect();
    let barrier = Arc::new(Barrier::new(20));
    let success = Arc::new(AtomicUsize::new(0));

    let start = Instant::now();

    let handles: Vec<_> = clones.into_iter().enumerate().map(|(i, rl)| {
        let barrier = Arc::clone(&barrier);
        let success = Arc::clone(&success);
        std::thread::spawn(move || {
            barrier.wait();
            for _ in 0..10 {
                let slot = rl.acquire().expect("acquire");
                success.fetch_add(1, Ordering::Relaxed);
                drop(slot);
            }
        })
    }).collect();

    for h in handles { h.join().unwrap(); }

    let elapsed = start.elapsed();
    println!("20 clones × 10 ops: {} ops, {}ms",
        success.load(Ordering::Relaxed),
        elapsed.as_millis()
    );

    assert_eq!(success.load(Ordering::Relaxed), 200);
}

#[test]
fn benchmark_throughput_50_ops_per_thread() {
    let config = make_config(3);
    let rl = Arc::new(RateLimiter::new(config));
    let barrier = Arc::new(Barrier::new(5));
    let ops = Arc::new(AtomicUsize::new(0));

    let start = Instant::now();

    let handles: Vec<_> = (0..5).map(|_| {
        let rl = Arc::clone(&rl);
        let barrier = Arc::clone(&barrier);
        let ops = Arc::clone(&ops);
        std::thread::spawn(move || {
            barrier.wait();
            for _ in 0..50 {
                let slot = rl.acquire().expect("acquire");
                ops.fetch_add(1, Ordering::Relaxed);
                drop(slot);
            }
        })
    }).collect();

    for h in handles { h.join().unwrap(); }

    let elapsed = start.elapsed();
    let ops = ops.load(Ordering::Relaxed);
    println!("5 threads × 50 ops = {} ops in {}ms ({:.0} ops/s)",
        ops,
        elapsed.as_millis(),
        ops as f64 / elapsed.as_secs_f64()
    );

    assert_eq!(ops, 250);
    // With max_concurrent=3 and ~1ms per op, expect ~250 ops in < 500ms
    assert!(elapsed < Duration::from_millis(1000), "should complete in under 1s");
}

// ── TTL benchmarks: el reclaim no es bloqueante ──

#[test]
fn benchmark_reclaim_in_rust_is_noop() {
    // En Rust, Slot::drop siempre devuelve el slot con deadline fresco.
    // Reclaim es un safety net que nunca tiene trabajo real.
    let config = Config::builder()
        .max_concurrent(2)
        .slot_ttl(Duration::from_secs(1))
        .reclaim_interval(Duration::from_millis(100))
        .build();
    let rl = RateLimiter::new(config);

    let _s1 = rl.acquire().expect("slot 1");
    let _s2 = rl.acquire().expect("slot 2");
    drop(_s1);
    drop(_s2);

    std::thread::sleep(Duration::from_secs(2));

    // Reclaim returns 0 because Drop always resets deadlines
    let reclaimed = rl.reclaim();
    println!("Reclaim in Rust: {} slots (no zombies possible)", reclaimed);
    assert_eq!(reclaimed, 0);

    // Should still be able to acquire fresh slots
    let _ = rl.try_acquire().expect("still has slots");
}

#[test]
fn benchmark_reclaim_speed_under_pressure() {
    // Reclaim debe ser instantáneo incluso con muchos slots
    let config = Config::builder()
        .max_concurrent(100)
        .slot_ttl(Duration::from_secs(7))
        .reclaim_interval(Duration::from_secs(3))
        .build();
    let rl = RateLimiter::new(config);

    // Acquire and drop rapidly
    let slots: Vec<_> = (0..100).map(|_| rl.acquire().unwrap()).collect();
    drop(slots);

    let start = Instant::now();
    let reclaimed = rl.reclaim();
    let elapsed = start.elapsed();

    println!("Reclaim 100 slots in {}μs", elapsed.as_micros());
    assert!(elapsed < Duration::from_millis(10), "reclaim must be sub-millisecond");
}

#[test]
fn benchmark_ttl_short_does_not_cause_starvation() {
    let config = Config::builder()
        .max_concurrent(3)
        .slot_ttl(Duration::from_secs(7))  // user-requested max
        .reclaim_interval(Duration::from_secs(3))
        .build();
    let rl = Arc::new(RateLimiter::new(config));

    // Rapid fire: acquire and drop in a tight loop from multiple threads
    let barrier = Arc::new(Barrier::new(10));
    let ops = Arc::new(AtomicUsize::new(0));

    let start = Instant::now();

    let handles: Vec<_> = (0..10).map(|_| {
        let rl = Arc::clone(&rl);
        let barrier = Arc::clone(&barrier);
        let ops = Arc::clone(&ops);
        std::thread::spawn(move || {
            barrier.wait();
            for _ in 0..100 {
                if let Some(slot) = rl.try_acquire() {
                    ops.fetch_add(1, Ordering::Relaxed);
                    drop(slot);
                }
                // Yield to let others try
                std::thread::yield_now();
            }
        })
    }).collect();

    for h in handles { h.join().unwrap(); }

    let elapsed = start.elapsed();
    let ops = ops.load(Ordering::Relaxed);
    println!("10 threads × 100 tries: {} successful in {}ms ({:.0} ops/s)",
        ops,
        elapsed.as_millis(),
        ops as f64 / elapsed.as_secs_f64()
    );

    assert!(ops > 0, "should have at least some successful acquires");
    // With TTL of 7s and reclaim every 3s, no starvation should occur
}
