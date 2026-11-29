# jai-inference-rate-limiter-adapter

Concurrency adapter for AI inference providers with TTL-based slot reclamation.

## Architecture

```
rate-limiter-adapter (core)
  ├── semaphore.rs      — slot pool with Condvar + TTL tracking
  ├── reclaim.rs        — background thread that recycles zombie slots
  └── wait_queue.rs     — pluggable wait queue (Condvar, SQLite, etc.)

providers/
  └── omlx/             — OMLX inference provider plugin
```

## Core features

- **Slot-based concurrency control** — bounded number of concurrent requests
- **TTL reclamation** — zombie slots (never dropped) are automatically reclaimed
- **All slots tracked** — reclaim can find expired slots even when they're in circulation
- **Zero external dependencies** — pure `std::sync` + `std::time`
- **Provider-agnostic** — any AI provider can plug in

## Usage

```rust
use jai_inference_rate_limiter_adapter::{Config, RateLimiter};

let config = Config::builder()
    .max_concurrent(5)
    .slot_ttl(Duration::from_secs(300))
    .reclaim_interval(Duration::from_secs(60))
    .build();
let rl = RateLimiter::new(config);

// Blocks until a slot is available
let slot = rl.acquire().expect("rate limited");
// … do inference request …
drop(slot); // returns slot to pool
```

## OMLX Provider Plugin

```rust
use jai_inference_omlx_provider::{OmlxConfig, OmlxProvider};

let config = OmlxConfig::builder()
    .base_url("http://127.0.0.1:8000/v1")
    .max_concurrent(3)
    .build();
let provider = OmlxProvider::new(config);
let response = provider.chat("model-id", "your prompt").expect("chat failed");
```

## Future providers

- `nan` — Jai Nan inference provider
- `pi-extension` — native Gentle-Shell / Pi extension

## License

MIT
