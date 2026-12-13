//! Error types for the CDP bridge.

use thiserror::Error;

/// Errors produced while discovering, connecting to, or driving a CDP target.
#[derive(Debug, Error)]
pub enum CdpError {
    /// Could not establish a transport connection to the CDP endpoint.
    #[error("failed to connect to CDP endpoint: {0}")]
    ConnectFailed(String),
    /// The WebSocket transport reported an error.
    #[error("WebSocket error: {0}")]
    WebSocket(String),
    /// The HTTP discovery response or CDP framing was malformed.
    #[error("CDP protocol error: {0}")]
    Protocol(String),
    /// The remote CDP endpoint answered with a JSON-RPC error object.
    #[error("remote CDP error {code}: {message}")]
    RemoteError {
        /// JSON-RPC error code returned by Chromium.
        code: i64,
        /// Human-readable error message returned by Chromium.
        message: String,
    },
    /// A command did not receive a response before the configured timeout.
    #[error("CDP command timed out")]
    Timeout,
    /// The client or its underlying WebSocket connection is closed.
    #[error("CDP client is closed")]
    Closed,
    /// The supplied debugger URL is not a valid WebSocket URL.
    #[error("invalid CDP WebSocket URL: {0}")]
    InvalidUrl(String),
    /// A JSON payload could not be encoded or decoded.
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
