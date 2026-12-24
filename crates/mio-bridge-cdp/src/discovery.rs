//! Target discovery over Chromium's HTTP `/json/list` endpoint.
//!
//! Implemented directly on `tokio::net::TcpStream` to avoid an extra HTTP client
//! dependency for a small loopback-only endpoint.

use std::net::SocketAddr;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::error::CdpError;

/// Default timeout for the loopback discovery HTTP request.
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(2);
/// Upper bound on accepted HTTP response headers.
const MAX_HEADER_BYTES: usize = 64 * 1024;
/// Upper bound on accepted HTTP response body bytes.
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;

/// Information about one debuggable target returned by `/json/list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CdpTargetInfo {
    /// Target identifier.
    pub id: String,
    /// Target kind (e.g. `page`, `iframe`, `service_worker`).
    #[serde(rename = "type")]
    pub target_type: String,
    /// Page or target title.
    #[serde(default)]
    pub title: String,
    /// Current target URL.
    #[serde(default)]
    pub url: String,
    /// WebSocket debugger URL, present for targets that accept CDP connections.
    #[serde(
        rename = "webSocketDebuggerUrl",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub web_socket_debugger_url: Option<String>,
}

/// Fetches and parses the target list from `127.0.0.1:<port>/json/list`.
pub async fn fetch_target_list(port: u16) -> Result<Vec<CdpTargetInfo>, CdpError> {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = timeout(DISCOVERY_TIMEOUT, TcpStream::connect(address))
        .await
        .map_err(|_| CdpError::Timeout)?
        .map_err(|err| CdpError::ConnectFailed(err.to_string()))?;

    let request = format!(
        "GET /json/list HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );

    let body = timeout(DISCOVERY_TIMEOUT, async {
        stream
            .write_all(request.as_bytes())
            .await
            .map_err(transport_error)?;
        stream.flush().await.map_err(transport_error)?;
        read_http_body(&mut stream).await
    })
    .await
    .map_err(|_| CdpError::Timeout)??;

    parse_target_list(&body)
}

/// Parses a JSON array of target descriptions into typed [`CdpTargetInfo`] values.
pub fn parse_target_list(json: &str) -> Result<Vec<CdpTargetInfo>, CdpError> {
    Ok(serde_json::from_str(json)?)
}

fn transport_error(err: std::io::Error) -> CdpError {
    CdpError::Protocol(format!("HTTP transport error: {err}"))
}

async fn read_http_body(stream: &mut TcpStream) -> Result<String, CdpError> {
    let mut buffer = Vec::with_capacity(1024);
    let header_end = loop {
        if let Some(position) = find_header_end(&buffer) {
            break position;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err(CdpError::Protocol("HTTP headers too large".into()));
        }
        if read_more(stream, &mut buffer).await? == 0 {
            return Err(CdpError::Protocol(
                "connection closed before HTTP headers".into(),
            ));
        }
    };

    let header_text = String::from_utf8_lossy(&buffer[..header_end]);
    let content_length = parse_headers(&header_text)?;
    let mut body = buffer[header_end..].to_vec();

    match content_length {
        Some(expected_len) => {
            if expected_len > MAX_BODY_BYTES {
                return Err(CdpError::Protocol("HTTP body too large".into()));
            }
            while body.len() < expected_len {
                if read_more(stream, &mut body).await? == 0 {
                    return Err(CdpError::Protocol(
                        "unexpected EOF while reading HTTP body".into(),
                    ));
                }
                if body.len() > MAX_BODY_BYTES && expected_len > MAX_BODY_BYTES {
                    return Err(CdpError::Protocol("HTTP body too large".into()));
                }
            }
            body.truncate(expected_len);
        }
        None => {
            if body.len() > MAX_BODY_BYTES {
                return Err(CdpError::Protocol("HTTP body too large".into()));
            }
            while read_more(stream, &mut body).await? != 0 {
                if body.len() > MAX_BODY_BYTES {
                    return Err(CdpError::Protocol("HTTP body too large".into()));
                }
            }
        }
    }

    String::from_utf8(body)
        .map_err(|err| CdpError::Protocol(format!("HTTP body is not valid UTF-8: {err}")))
}

/// Returns the byte offset immediately after the header terminator, if present.
fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|position| position + 4)
}

/// Appends one read chunk to `buffer` and returns the number of bytes read.
async fn read_more(stream: &mut TcpStream, buffer: &mut Vec<u8>) -> Result<usize, CdpError> {
    let mut chunk = [0u8; 4096];
    let read = stream.read(&mut chunk).await.map_err(transport_error)?;
    buffer.extend_from_slice(&chunk[..read]);
    Ok(read)
}

/// Validates the HTTP status line and extracts an optional `Content-Length`.
fn parse_headers(header_text: &str) -> Result<Option<usize>, CdpError> {
    let mut lines = header_text.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| CdpError::Protocol("missing HTTP status line".into()))?;
    let status_code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| CdpError::Protocol(format!("invalid HTTP status line: {status_line}")))?;
    if status_code != 200 {
        return Err(CdpError::Protocol(format!(
            "unexpected HTTP status {status_code}"
        )));
    }

    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") {
            let length = value.trim().parse::<usize>().map_err(|_| {
                CdpError::Protocol(format!("invalid Content-Length header: {value}"))
            })?;
            return Ok(Some(length));
        }
    }
    Ok(None)
}
