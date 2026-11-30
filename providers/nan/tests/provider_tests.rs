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

#[test]
fn debug_impl_redacts_the_api_key() {
    let config = NanConfig::builder().api_key("sk-super-secret-value").build();
    let rendered = format!("{config:?}");
    assert!(!rendered.contains("sk-super-secret-value"), "Debug must not leak the key: {rendered}");
    assert!(rendered.contains("redacted"), "Debug should say the key is redacted: {rendered}");
}

#[test]
fn api_key_with_control_characters_is_rejected() {
    // A key containing CR/LF must be refused before any header is built —
    // never smuggled into the Authorization line.
    for bad in ["sk-with\nnewline", "sk-with\rreturn", "sk-with\x00nul"] {
        let config = NanConfig::builder()
            .api_key(bad)
            .base_url("https://127.0.0.1:1/v1") // unroutable: proof we fail before connecting
            .build();
        let provider = NanProvider::new(config);
        let err = provider.chat("m", "hi").expect_err("bad key must be rejected");
        assert!(
            err.to_ascii_lowercase().contains("api key"),
            "error must name the api key, got: {err}"
        );
    }
}

#[test]
fn builder_debug_also_redacts_the_api_key() {
    let b = NanConfig::builder().api_key("sk-super-secret-value");
    let rendered = format!("{b:?}");
    assert!(
        !rendered.contains("sk-super-secret-value"),
        "Builder Debug must not leak the key: {rendered}"
    );
}
