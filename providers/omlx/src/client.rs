//! Client for making HTTP requests to the OMLX server.
//!
//! Minimal HTTP/1.1 client over TcpStream — no external deps, matching the
//! existing omlx-client architecture.

use std::io::{BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};

/// Minimal HTTP response head.
#[derive(Debug)]
pub struct ResponseHead {
    pub status: u16,
    pub headers: Vec<(String, String)>,
}

impl ResponseHead {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// A chat request payload.
#[derive(Debug, serde::Serialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_options: Option<StreamOptions>,
}

#[derive(Debug, serde::Serialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, serde::Serialize)]
pub struct StreamOptions {
    pub include_usage: bool,
}

/// Send a chat request to the OMLX server and return the raw body.
pub fn chat_sync(config: &crate::config::OmlxConfig, request: &ChatRequest) -> Result<Vec<u8>, String> {
    let url = parse_url(&config.base_url);
    let body = serde_json::to_vec(request).map_err(|e| format!("serialize: {e}"))?;

    // Resolve host:port to a socket address
    let addr = format!("{}:{}", url.host, url.port)
        .to_socket_addrs()
        .map_err(|e| format!("resolve: {e}"))?
        .next()
        .ok_or("no address resolved")?;

    let stream = TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(10))
        .map_err(|e| format!("connect: {e}"))?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(600))).ok();

    let mut writer = std::io::BufWriter::new(&stream);
    let headers = format_headers(&url, &config.api_key, &body);
    write!(&mut writer, "{headers}").ok();
    writer.write_all(&body).ok();
    let _ = writer.flush();
    drop(writer);

    let reader = std::io::BufReader::new(stream);
    read_response(reader)
}

struct UrlParts {
    host: String,
    port: u16,
    path: String,
}

fn parse_url(base: &str) -> UrlParts {
    let trimmed = base.trim_end_matches('/');
    let rest = trimmed.strip_prefix("http://").unwrap_or(trimmed);
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().unwrap_or(80)),
        None => (authority.to_string(), 80),
    };
    UrlParts { host, port, path: path.to_string() }
}

fn format_headers(url: &UrlParts, api_key: &Option<String>, body: &[u8]) -> String {
    let mut h = String::new();
    h.push_str("POST ");
    h.push_str(&url.path);
    h.push_str(" HTTP/1.1\r\n");
    h.push_str(&format!("Host: {}:{}\r\n", url.host, url.port));
    h.push_str("User-Agent: omlx-provider/0.1\r\n");
    h.push_str("Accept: application/json\r\n");
    h.push_str("Accept-Encoding: identity\r\n");
    h.push_str("Connection: close\r\n");
    if let Some(key) = api_key {
        h.push_str(&format!("Authorization: Bearer {key}\r\n"));
    }
    h.push_str("Content-Type: application/json\r\n");
    h.push_str(&format!("Content-Length: {}\r\n", body.len()));
    h.push_str("\r\n");
    h
}

fn read_response(reader: BufReader<TcpStream>) -> Result<Vec<u8>, String> {
    let mut response = Vec::new();
    let mut reader = reader;
    let mut buffer = vec![0u8; 8192];
    loop {
        let n = reader.read(&mut buffer).map_err(|e| format!("read: {e}"))?;
        if n == 0 {
            break;
        }
        response.extend_from_slice(&buffer[..n]);
    }
    Ok(response)
}
