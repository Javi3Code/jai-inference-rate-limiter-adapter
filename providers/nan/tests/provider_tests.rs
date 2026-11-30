//! Tests para el provider Nan.

use jai_inference_nan_provider::{NanConfig, NanProvider};
use std::time::Duration;

#[test]
fn provider_creates_with_config() {
    let config = NanConfig::builder()
        .api_key("sk-test")
        .max_concurrent(3)
        .build();
    let provider = NanProvider::new(config);
    assert_eq!(provider.count_expired(), 0);
}

#[test]
fn builder_defaults() {
    let config = NanConfig::builder().api_key("k").build();
    assert_eq!(config.base_url, "https://api.nan.builders/v1");
    assert_eq!(config.max_concurrent, 5);
    assert_eq!(config.max_requests_per_minute, None);
}

#[test]
fn builder_custom_values() {
    let config = NanConfig::builder()
        .base_url("https://example.com/v1")
        .api_key("sk-test")
        .max_concurrent(10)
        .slot_ttl(Duration::from_secs(60))
        .max_requests_per_minute(42)
        .build();
    assert_eq!(config.base_url, "https://example.com/v1");
    assert_eq!(config.max_concurrent, 10);
    assert_eq!(config.max_requests_per_minute, Some(42));
}

#[test]
fn try_chat_rate_limited_returns_none() {
    // RPM budget of 1 with a long window: the second call must not block
    // and must not hit the network.
    let config = NanConfig::builder()
        .api_key("sk-test")
        .base_url("https://127.0.0.1:1/v1") // unroutable; must not be reached
        .max_concurrent(5)
        .max_requests_per_minute(1)
        .build();
    let provider = NanProvider::new(config);

    let first = provider.try_chat("m", "hi");
    assert!(first.is_err(), "first call reaches the unroutable endpoint");
    let second = provider.try_chat("m", "hi").expect("no error");
    assert!(second.is_none(), "second call is RPM limited without a request");
}

#[test]
fn error_path_releases_slot_for_reacquire() {
    let config = NanConfig::builder()
        .api_key("sk-test")
        .base_url("https://127.0.0.1:1/v1") // unroutable; loopback refusal
        .max_concurrent(1)
        .slot_ttl(Duration::from_secs(600))
        .build();
    let provider = NanProvider::new(config);
    assert!(provider.chat("m", "hi").is_err(), "first call must reach the failure path");
    // If the lease leaked, this returns Ok(None) (rate limited) instead of attempting the call.
    assert!(
        provider.try_chat("m", "hi").is_err(),
        "slot must be released by the error path so the next call reacquires it"
    );
    assert_eq!(provider.count_expired(), 0, "no zombie leases left behind");
}
