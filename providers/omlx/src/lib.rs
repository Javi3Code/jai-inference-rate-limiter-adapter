//! OMLX inference provider plugin.
//!
//! Wraps the rate limiter adapter to provide concurrency-bound requests to the
//! local OMLX server. Any HTTP client can be plugged in; default is a simple
//! std::net::TcpStream client (matching the existing omlx-client architecture).

mod config;
mod provider;
mod client;

pub use config::OmlxConfig;
pub use provider::OmlxProvider;
