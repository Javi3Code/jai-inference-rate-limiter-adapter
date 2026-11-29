//! The OMLX provider — wraps the rate limiter adapter with OMLX-specific logic.

use jai_inference_rate_limiter_adapter::{Config, RateLimiter};

use crate::client;
use crate::config::OmlxConfig;

/// An OMLX inference provider that enforces concurrency limits via the rate limiter.
#[derive(Clone)]
pub struct OmlxProvider {
    config: OmlxConfig,
    rate_limiter: RateLimiter,
}

impl OmlxProvider {
    /// Create a new OMLX provider with the given configuration.
    pub fn new(config: OmlxConfig) -> Self {
        let rl_config = Config::builder()
            .max_concurrent(config.max_concurrent)
            .slot_ttl(config.slot_ttl)
            .reclaim_interval(config.reclaim_interval)
            .build();
        Self {
            config,
            rate_limiter: RateLimiter::new(rl_config),
        }
}

    /// Send a chat request with rate limiting.
    ///
    /// Blocks if the rate limit is reached until a slot becomes available.
    pub fn chat(&self, model: &str, prompt: &str) -> Result<String, String> {
        let _slot = self.rate_limiter.acquire().map_err(|e| format!("rate limited: {e}"))?;
        
        let request = client::ChatRequest {
            model: model.to_string(),
            messages: vec![client::ChatMessage {
                role: "user".to_string(),
                content: prompt.to_string(),
            }],
            stream: false,
            stream_options: Some(client::StreamOptions { include_usage: true }),
        };
        
        let body = client::chat_sync(&self.config, &request)?;
        
        // Parse the response
        let json: serde_json::Value = serde_json::from_slice(&body)
            .map_err(|e| format!("invalid JSON: {e}"))?;
        
        let text = json.pointer("/choices/0/message/content")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string();
        
        Ok(text)
    }

    /// Try to send a chat request without blocking.
    /// Returns `None` if rate limited.
    pub fn try_chat(&self, model: &str, prompt: &str) -> Result<Option<String>, String> {
        let slot = match self.rate_limiter.try_acquire() {
            Some(s) => s,
            None => return Ok(None),
        };
        
        let request = client::ChatRequest {
            model: model.to_string(),
            messages: vec![client::ChatMessage {
                role: "user".to_string(),
                content: prompt.to_string(),
            }],
            stream: false,
            stream_options: Some(client::StreamOptions { include_usage: true }),
        };
        
        let body = client::chat_sync(&self.config, &request)?;
        
        let json: serde_json::Value = serde_json::from_slice(&body)
            .map_err(|e| format!("invalid JSON: {e}"))?;
        
        let text = json.pointer("/choices/0/message/content")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string();
        
        drop(slot);
        Ok(Some(text))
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
