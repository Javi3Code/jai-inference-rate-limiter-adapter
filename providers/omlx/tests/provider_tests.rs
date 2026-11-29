//! Tests para el provider OMLX.

use jai_inference_omlx_provider::{OmlxConfig, OmlxProvider};
use std::time::Duration;

#[test]
fn provider_creates_with_config() {
    let config = OmlxConfig::builder()
        .base_url("http://127.0.0.1:8000/v1")
        .max_concurrent(3)
        .build();
    let provider = OmlxProvider::new(config);
    // No panics = basic construction works
    assert!(provider.count_expired() == 0);
}

#[test]
fn builder_defaults() {
    let config = OmlxConfig::builder().build();
    assert_eq!(config.base_url, "http://127.0.0.1:8000/v1");
    assert_eq!(config.max_concurrent, 5);
}

#[test]
fn builder_custom_values() {
    let config = OmlxConfig::builder()
        .base_url("http://localhost:9000/v1")
        .api_key("sk-test")
        .max_concurrent(10)
        .slot_ttl(Duration::from_secs(60))
        .reclaim_interval(Duration::from_secs(15))
        .build();
    assert_eq!(config.base_url, "http://localhost:9000/v1");
    assert_eq!(config.api_key, Some("sk-test".to_string()));
    assert_eq!(config.max_concurrent, 10);
}
