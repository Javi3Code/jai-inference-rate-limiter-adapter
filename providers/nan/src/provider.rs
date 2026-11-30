//! The Nan provider — wraps the rate limiter adapter with Nan-specific logic.
//!
//! Nan (nan.builders) exposes an OpenAI-compatible chat completions API over
//! HTTPS. This provider composes the adapter's concurrency limit with the
//! optional requests-per-minute sliding window, so a deployment can cap both
//! simultaneous in-flight requests and request rate.

use jai_inference_rate_limiter_adapter::{Config, RateLimiter};
use serde_json::{json, Value};

use crate::config::NanConfig;

/// A Nan inference provider enforcing concurrency and RPM limits.
#[derive(Clone)]
pub struct NanProvider {
    config: NanConfig,
    rate_limiter: RateLimiter,
    http: ureq::Agent,
}

impl NanProvider {
    /// Create a new Nan provider with the given configuration.
    pub fn new(config: NanConfig) -> Self {
        let mut builder = Config::builder()
            .max_concurrent(config.max_concurrent)
            .slot_ttl(config.slot_ttl);
        if let Some(rpm) = config.max_requests_per_minute {
            builder = builder.max_requests_per_minute(rpm);
        }
        Self {
            rate_limiter: RateLimiter::new(builder.build()),
            http: ureq::Agent::new_with_config(
                ureq::config::Config::builder()
                    .timeout_connect(Some(std::time::Duration::from_secs(10)))
                    .timeout_global(Some(std::time::Duration::from_secs(600)))
                    .build(),
            ),
            config,
        }
    }

    /// Send a chat request with rate limiting.
    ///
    /// Blocks until both concurrency capacity and RPM budget are available.
    pub fn chat(&self, model: &str, prompt: &str) -> Result<String, String> {
        let _slot = self
            .rate_limiter
            .acquire()
            .map_err(|e| format!("rate limited: {e}"))?;
        self.chat_unlocked(model, prompt)
    }

    /// Try to send a chat request without blocking.
    /// Returns `None` if rate limited (concurrency or RPM).
    pub fn try_chat(&self, model: &str, prompt: &str) -> Result<Option<String>, String> {
        let _slot = match self.rate_limiter.try_acquire() {
            Some(s) => s,
            None => return Ok(None),
        };
        self.chat_unlocked(model, prompt).map(Some)
    }

    /// Issue the HTTP call. The lease is held for the whole call — its TTL
    /// is the zombie recovery bound.
    fn chat_unlocked(&self, model: &str, prompt: &str) -> Result<String, String> {
        validate_api_key(&self.config.api_key)?;

        let body = json!({
            "model": model,
            "messages": [{ "role": "user", "content": prompt }],
            "stream": false,
        });

        let mut response = self
            .http
            .post(format!("{}/chat/completions", self.config.base_url))
            .header("Authorization", format!("Bearer {}", self.config.api_key))
            .header("Content-Type", "application/json")
            .send_json(&body)
            .map_err(|e| format!("request failed: {e}"))?;

        let status = response.status();
        let json: Value = response
            .body_mut()
            .read_json()
            .map_err(|e| format!("invalid JSON: {e}"))?;
        if !status.is_success() {
            let message = json
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("unknown error");
            return Err(format!("nan API error (HTTP {status}): {message}"));
        }

        Ok(json
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string())
    }

    /// Get the number of expired slots without reclaiming.
    pub fn count_expired(&self) -> usize {
        self.rate_limiter.count_expired()
    }

    /// Manually trigger a reclaim cycle.
    pub fn reclaim(&self) -> usize {
        self.rate_limiter.reclaim()
    }
}

/// Reject API keys containing control characters before any header is
/// built: a `\\r` or `\\n` would otherwise risk header injection in the
/// Authorization line, and other control bytes can only be a mistake.
/// An empty key is allowed here (the server decides whether it 401s).
fn validate_api_key(key: &str) -> Result<(), String> {
    if key.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(format!(
            "invalid api key: control characters are not allowed (len {})",
            key.len()
        ));
    }
    Ok(())
}
