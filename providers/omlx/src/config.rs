//! Configuration for the OMLX provider.

use std::time::Duration;

/// OMLX provider configuration with rate limiting.
#[derive(Debug, Clone)]
pub struct OmlxConfig {
    /// Base URL of the OMLX server (e.g. `http://127.0.0.1:8000/v1`).
    pub base_url: String,
    /// API key for authentication.
    pub api_key: Option<String>,
    /// Maximum concurrent inference requests.
    pub max_concurrent: usize,
    /// TTL for each rate limiter slot (zombie recovery).
    pub slot_ttl: Duration,
    /// How often the reclaim thread runs.
    pub reclaim_interval: Duration,
}

impl OmlxConfig {
    /// Builder for OMLX configuration.
    pub fn builder() -> OmlxConfigBuilder {
        OmlxConfigBuilder::new()
    }
}

/// Builder for [`OmlxConfig`].
#[derive(Debug, Clone)]
pub struct OmlxConfigBuilder {
    base_url: String,
    api_key: Option<String>,
    max_concurrent: usize,
    slot_ttl: Duration,
    reclaim_interval: Duration,
}

impl OmlxConfigBuilder {
    fn new() -> Self {
        Self {
            base_url: "http://127.0.0.1:8000/v1".to_string(),
            api_key: None,
            max_concurrent: 5,
            slot_ttl: Duration::from_secs(300),
            reclaim_interval: Duration::from_secs(60),
        }
    }

    pub fn base_url(mut self, url: &str) -> Self {
        self.base_url = url.to_string();
        self
    }

    pub fn api_key(mut self, key: &str) -> Self {
        self.api_key = Some(key.to_string());
        self
    }

    pub fn max_concurrent(mut self, n: usize) -> Self {
        self.max_concurrent = n;
        self
    }

    pub fn slot_ttl(mut self, d: Duration) -> Self {
        self.slot_ttl = d;
        self
    }

    pub fn reclaim_interval(mut self, d: Duration) -> Self {
        self.reclaim_interval = d;
        self
    }

    pub fn build(self) -> OmlxConfig {
        OmlxConfig {
            base_url: self.base_url,
            api_key: self.api_key,
            max_concurrent: self.max_concurrent,
            slot_ttl: self.slot_ttl,
            reclaim_interval: self.reclaim_interval,
        }
    }
}
