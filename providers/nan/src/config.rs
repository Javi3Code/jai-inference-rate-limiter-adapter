//! Configuration for the Nan provider.

use std::time::Duration;

/// Nan provider configuration with concurrency and RPM rate limiting.
///
/// `Debug` is implemented by hand: the API key is never rendered, only
/// marked as redacted, so logs and error reports stay safe.
#[derive(Clone)]
pub struct NanConfig {
    /// Base URL of the Nan API (default: `https://api.nan.builders/v1`).
    pub base_url: String,
    /// API key for authentication.
    pub api_key: String,
    /// Maximum concurrent inference requests.
    pub max_concurrent: usize,
    /// TTL for each rate limiter slot (zombie recovery).
    pub slot_ttl: Duration,
    /// Maximum requests per minute (sliding window). `None` disables RPM
    /// limiting and keeps concurrency limiting only.
    pub max_requests_per_minute: Option<usize>,
}

impl NanConfig {
    /// Builder for Nan configuration.
    pub fn builder() -> NanConfigBuilder {
        NanConfigBuilder::new()
    }
}

impl std::fmt::Debug for NanConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NanConfig")
            .field("base_url", &self.base_url)
            .field(
                "api_key",
                &if self.api_key.is_empty() {
                    "<unset>"
                } else {
                    "<redacted>"
                },
            )
            .field("max_concurrent", &self.max_concurrent)
            .field("slot_ttl", &self.slot_ttl)
            .field("max_requests_per_minute", &self.max_requests_per_minute)
            .finish()
    }
}

/// Builder for [`NanConfig`].
///
/// `Debug` is implemented by hand, mirroring [`NanConfig`]: the API key is
/// never rendered.
#[derive(Clone)]
pub struct NanConfigBuilder {
    base_url: String,
    api_key: String,
    max_concurrent: usize,
    slot_ttl: Duration,
    max_requests_per_minute: Option<usize>,
}

impl NanConfigBuilder {
    fn new() -> Self {
        Self {
            base_url: "https://api.nan.builders/v1".to_string(),
            api_key: String::new(),
            max_concurrent: 5,
            slot_ttl: Duration::from_secs(300),
            max_requests_per_minute: None,
        }
    }

    pub fn base_url(mut self, url: &str) -> Self {
        self.base_url = url.to_string();
        self
    }

    pub fn api_key(mut self, key: &str) -> Self {
        self.api_key = key.to_string();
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

    pub fn max_requests_per_minute(mut self, n: usize) -> Self {
        self.max_requests_per_minute = Some(n);
        self
    }

    pub fn build(self) -> NanConfig {
        NanConfig {
            base_url: self.base_url,
            api_key: self.api_key,
            max_concurrent: self.max_concurrent,
            slot_ttl: self.slot_ttl,
            max_requests_per_minute: self.max_requests_per_minute,
        }
    }
}

impl std::fmt::Debug for NanConfigBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NanConfigBuilder")
            .field("base_url", &self.base_url)
            .field(
                "api_key",
                &if self.api_key.is_empty() {
                    "<unset>"
                } else {
                    "<redacted>"
                },
            )
            .field("max_concurrent", &self.max_concurrent)
            .field("slot_ttl", &self.slot_ttl)
            .field("max_requests_per_minute", &self.max_requests_per_minute)
            .finish()
    }
}
