# jai-inference-rate-limiter-adapter

Concurrency + requests-per-minute (RPM) adapter for AI inference providers,
with TTL-based slot reclamation.

## Architecture

```
rate-limiter-adapter (core)
  ├── semaphore.rs      — bounded slot pool (Condvar) with lease TTL
  └── window.rs         — exact sliding-window RPM limiter

consumers/
  ├── omlx-client       — the real OMLX CLI + proxy (local_llm/scripts/omlx_provider);
  │                       its `serve` proxy enforces these limits via a path dependency
  └── nan/              — Nan (nan.builders) provider plugin (HTTPS, RPM-aware), in-tree
```

## Core features

- **Slot-based concurrency control** — bounded number of concurrent requests;
  the pool never grows beyond `max_concurrent`
- **TTL reclamation** — leases held past their TTL are zombies, reclaimed
  lazily on acquire (no background thread); a late `drop` of a reclaimed
  zombie is a no-op
- **RPM limiting** — optional exact sliding window (`max_requests_per_minute`)
  composed with concurrency: a request needs both free capacity and rate budget
- **Zero external dependencies** — pure `std::sync` + `std::time`
- **Provider-agnostic** — any AI provider can plug in

## Usage

```rust
use jai_inference_rate_limiter_adapter::{Config, RateLimiter};

let config = Config::builder()
    .max_concurrent(5)
    .slot_ttl(Duration::from_secs(300))
    .max_requests_per_minute(60)   // optional; omit to disable RPM
    .build();
let rl = RateLimiter::new(config);

// Blocks until capacity AND rate budget are available
let slot = rl.acquire().expect("rate limited");
// … do inference request …
drop(slot); // returns the slot to the pool
```

## OMLX consumer

The OMLX side is `omlx-client` (in `local_llm/scripts/omlx_provider`): its
`serve` proxy wires this adapter in front of the OMLX server — concurrency
and RPM are enforced per forwarded request. Limits resolve from
`OMLX_LIMITS_JSON`, the config file's `limits` object, or defaults.

## Nan Provider Plugin

```rust
use jai_inference_nan_provider::{NanConfig, NanProvider};

let config = NanConfig::builder()
    .api_key(&api_key)
    .max_concurrent(3)
    .max_requests_per_minute(60)
    .build();
let provider = NanProvider::new(config);
let response = provider.chat("model-id", "your prompt").expect("chat failed");
```

## Future providers

- `pi-extension` — native Gentle-Shell / Pi extension

## License

MIT
