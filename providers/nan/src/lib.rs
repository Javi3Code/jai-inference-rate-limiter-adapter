//! jai-inference-nan-provider — Nan (nan.builders) inference provider plugin
//! for the jai rate limiter adapter.

mod config;
mod provider;

pub use config::{NanConfig, NanConfigBuilder};
pub use provider::NanProvider;
