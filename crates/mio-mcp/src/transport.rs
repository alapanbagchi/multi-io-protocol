//! Client configuration, daemon connection setup, and transport recovery helpers.

use anyhow::Result;
use mio_client::{ClientConfig, ClientError, MioClient};
use mio_proto::{ProtoError, DEFAULT_WINDOWS_PIPE};
use serde_json::{json, Value};

/// Default heartbeat interval for synchronous MCP LLM sessions (5 minutes,
/// yielding a 15-minute idle grace while OS pipe-close still triggers instant
/// Dead-Man Release on crash or exit).
pub const DEFAULT_MCP_HEARTBEAT_MS: u32 = 300_000;

/// Configuration for the MIO MCP server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpConfig {
    /// Named-pipe endpoint of `mio-daemon`.
    pub endpoint: String,
    /// Client name sent in the MIO `Hello` handshake.
    pub client_name: String,
    /// Optional authentication token sent in the MIO `Hello` handshake.
    pub auth_token: String,
    /// Heartbeat interval in milliseconds negotiated in `Hello`.
    pub heartbeat_ms: u32,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_WINDOWS_PIPE.to_owned(),
            client_name: "mio-mcp".to_owned(),
            auth_token: String::new(),
            heartbeat_ms: DEFAULT_MCP_HEARTBEAT_MS,
        }
    }
}

/// Builds the MCP `initialize` result payload.
#[must_use]
pub(crate) fn initialize_result() -> Value {
    json!({
        "protocolVersion": "2024-11-05",
        "capabilities": { "tools": {} },
        "serverInfo": {
            "name": "mio-mcp",
            "version": env!("CARGO_PKG_VERSION")
        }
    })
}

/// Returns whether an error chain contains a broken transport condition.
pub(crate) fn is_transport_error(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        matches!(
            cause.downcast_ref::<ClientError>(),
            Some(
                ClientError::Io(_)
                    | ClientError::Disconnected
                    | ClientError::Protocol(ProtoError::UnexpectedEof { .. })
            )
        )
    })
}

/// Returns whether a tool is a read-only discovery call safe to retry once.
pub(crate) fn is_retryable_discovery_tool(name: &str) -> bool {
    matches!(
        name,
        "mio_list_workspaces" | "mio_list_windows" | "mio_inspect_window" | "mio_capture_window"
    )
}

/// Formats a clear reconnectable error message after dropping a stale client.
pub(crate) fn reconnectable_error(tool: &str, error: &anyhow::Error) -> anyhow::Error {
    anyhow::anyhow!(
        "mio-daemon transport failed during `{tool}`: {error}. \
         The stale connection was dropped and local seat bookkeeping was cleared; \
         reconnect is automatic on the next call (re-create and re-bind seats if needed)."
    )
}

#[cfg(windows)]
pub(crate) fn connect_client(config: &McpConfig) -> Result<MioClient> {
    let client_config = ClientConfig {
        endpoint: config.endpoint.clone(),
        client_name: config.client_name.clone(),
        heartbeat_ms: config.heartbeat_ms,
        auth_token: config.auth_token.clone().into_bytes(),
        ..ClientConfig::default()
    };
    Ok(MioClient::connect(client_config)?)
}

#[cfg(not(windows))]
pub(crate) fn connect_client(_config: &McpConfig) -> Result<MioClient> {
    anyhow::bail!("MIO daemon transport is only supported on Windows")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_transport_errors_through_context() {
        let io_error = ClientError::Io(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "pipe closed",
        ));
        let wrapped = anyhow::Error::new(io_error).context("while polling");
        assert!(is_transport_error(&wrapped));
        assert!(is_transport_error(&anyhow::Error::new(
            ClientError::Disconnected
        )));
        let daemon = anyhow::Error::new(ClientError::DaemonError(
            mio_proto::ErrorCode::PolicyBlocked,
            "blocked".to_owned(),
        ));
        assert!(!is_transport_error(&daemon));
    }

    #[test]
    fn discovery_tools_are_retryable_only() {
        assert!(is_retryable_discovery_tool("mio_list_workspaces"));
        assert!(is_retryable_discovery_tool("mio_list_windows"));
        assert!(is_retryable_discovery_tool("mio_inspect_window"));
        assert!(is_retryable_discovery_tool("mio_capture_window"));
        assert!(!is_retryable_discovery_tool("mio_move_and_click"));
    }
}
