//! MCP server state, request dispatch, and stdio JSON-RPC transport loop.

use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, Write};

use anyhow::{Context, Result};
use mio_client::MioClient;
use mio_proto::OverlayConfig;
use serde_json::{json, Value};

use crate::protocol::{
    error_response, ok_response, tool_error_result, JsonRpcRequest, JsonRpcResponse, ToolCallResult,
};
use crate::schema::tool_definitions;
use crate::som::CachedMark;
use crate::tools;
use crate::transport::{self, connect_client, initialize_result};

pub use crate::transport::McpConfig;

/// Stateful MCP server handling one stdio JSON-RPC session.
#[derive(Debug)]
pub struct McpServer {
    config: McpConfig,
    client: Option<MioClient>,
    seats: BTreeSet<u32>,
    overlays: HashMap<u32, OverlayConfig>,
    frame_seqs: HashMap<u32, u32>,
    marks: HashMap<u64, Vec<CachedMark>>,
    last_marked_window: Option<u64>,
}

impl McpServer {
    /// Creates a server with a lazy daemon client connection.
    pub fn new(config: McpConfig) -> Self {
        Self {
            config,
            client: None,
            seats: BTreeSet::new(),
            overlays: HashMap::new(),
            frame_seqs: HashMap::new(),
            marks: HashMap::new(),
            last_marked_window: None,
        }
    }

    /// Connects the MIO client on first use and returns a mutable reference.
    pub(crate) fn client(&mut self) -> Result<&mut MioClient> {
        if self.client.is_none() {
            let client = connect_client(&self.config)
                .with_context(|| format!("failed to connect to {}", self.config.endpoint))?;
            tracing::info!(session_id = client.session_id(), "connected to mio-daemon");
            self.client = Some(client);
        }
        Ok(self.client.as_mut().expect("client was just connected"))
    }

    /// Drops a stale daemon connection and clears local seat bookkeeping.
    fn reset_connection(&mut self) {
        self.client = None;
        self.seats.clear();
        self.overlays.clear();
        self.frame_seqs.clear();
        self.marks.clear();
        self.last_marked_window = None;
    }

    /// Caches Set-of-Mark metadata for a window and remembers it as latest.
    pub(crate) fn cache_marks(&mut self, window_id: u64, marks: Vec<CachedMark>) {
        self.marks.insert(window_id, marks);
        self.last_marked_window = Some(window_id);
    }

    /// Returns cached Set-of-Mark metadata for a window.
    pub(crate) fn marks(&self, window_id: u64) -> Option<&[CachedMark]> {
        self.marks.get(&window_id).map(Vec::as_slice)
    }

    pub(crate) fn last_marked_window(&self) -> Option<u64> {
        self.last_marked_window
    }

    /// Registers a newly created seat and its initial overlay configuration.
    pub(crate) fn register_seat(&mut self, seat_id: u32, overlay: OverlayConfig) {
        self.seats.insert(seat_id);
        self.overlays.insert(seat_id, overlay);
    }

    /// Removes a destroyed seat from local cleanup bookkeeping.
    pub(crate) fn mark_seat_destroyed(&mut self, seat_id: u32) {
        self.seats.remove(&seat_id);
        self.overlays.remove(&seat_id);
        self.frame_seqs.remove(&seat_id);
    }

    /// Returns the last known overlay configuration for a seat.
    pub(crate) fn overlay(&self, seat_id: u32) -> OverlayConfig {
        self.overlays.get(&seat_id).cloned().unwrap_or_default()
    }

    /// Records the latest overlay configuration for a seat.
    pub(crate) fn set_overlay(&mut self, seat_id: u32, overlay: OverlayConfig) {
        self.overlays.insert(seat_id, overlay);
    }

    /// Allocates the next monotonic per-seat `frame_seq` (starting at 1).
    pub(crate) fn next_frame_seq(&mut self, seat_id: u32) -> u32 {
        let seq = self.frame_seqs.entry(seat_id).or_insert(0);
        *seq = seq.wrapping_add(1).max(1);
        *seq
    }

    /// Handles one JSON-RPC request, returning `None` for notifications.
    pub fn handle_request(&mut self, request: JsonRpcRequest) -> Option<JsonRpcResponse> {
        let Some(id) = request.id.clone() else {
            tracing::debug!(method = %request.method, "received notification");
            return None;
        };
        let params = request.params.unwrap_or(Value::Null);
        match request.method.as_str() {
            "initialize" => Some(ok_response(id, initialize_result())),
            "ping" => Some(ok_response(id, json!({}))),
            "tools/list" => Some(ok_response(id, json!({ "tools": tool_definitions() }))),
            "tools/call" => Some(self.handle_tools_call(id, &params)),
            "notifications/initialized" => None,
            method => Some(error_response(
                id,
                -32601,
                format!("Method not found: {method}"),
            )),
        }
    }

    fn handle_tools_call(&mut self, id: Value, params: &Value) -> JsonRpcResponse {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return error_response(id, -32602, "Invalid params: missing tool name");
        };
        let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
        let result = match self.dispatch_tool(name, &arguments) {
            Ok(result) => result,
            Err(error) => {
                tracing::warn!(tool = name, %error, "tool call failed");
                tool_error_result(error.to_string())
            }
        };
        match serde_json::to_value(result) {
            Ok(value) => ok_response(id, value),
            Err(error) => error_response(id, -32603, format!("Internal error: {error}")),
        }
    }

    fn dispatch_tool(&mut self, name: &str, arguments: &Value) -> Result<ToolCallResult> {
        match tools::dispatch(self, name, arguments) {
            Ok(result) => Ok(result),
            Err(error) if transport::is_transport_error(&error) => {
                tracing::warn!(tool = name, %error, "transport error; resetting connection");
                self.reset_connection();
                if transport::is_retryable_discovery_tool(name) {
                    return self.retry_discovery_tool(name, arguments);
                }
                Err(transport::reconnectable_error(name, &error))
            }
            Err(error) => Err(error),
        }
    }

    fn retry_discovery_tool(&mut self, name: &str, arguments: &Value) -> Result<ToolCallResult> {
        match tools::dispatch(self, name, arguments) {
            Ok(result) => Ok(result),
            Err(retry_error) => {
                if transport::is_transport_error(&retry_error) {
                    self.reset_connection();
                }
                Err(transport::reconnectable_error(name, &retry_error))
            }
        }
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        let Some(client) = self.client.as_mut() else {
            return;
        };
        for seat_id in std::mem::take(&mut self.seats) {
            if let Err(error) = client.destroy_seat(seat_id) {
                tracing::warn!(seat_id, %error, "failed to destroy seat during shutdown");
            }
        }
        if let Err(error) = client.goodbye(0) {
            tracing::warn!(%error, "failed to send Goodbye during shutdown");
        }
    }
}

/// Runs the newline-delimited JSON-RPC stdio loop over generic streams.
pub fn run_stdio<R: BufRead, W: Write>(
    server: &mut McpServer,
    mut reader: R,
    mut writer: W,
) -> Result<()> {
    let mut line = String::new();
    loop {
        line.clear();
        let bytes_read = reader.read_line(&mut line)?;
        if bytes_read == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(trimmed) {
            Err(error) => Some(error_response(
                Value::Null,
                -32700,
                format!("Parse error: {error}"),
            )),
            Ok(value) => match serde_json::from_value::<JsonRpcRequest>(value) {
                Err(error) => Some(error_response(
                    Value::Null,
                    -32600,
                    format!("Invalid Request: {error}"),
                )),
                Ok(request) => server.handle_request(request),
            },
        };
        if let Some(response) = response {
            let encoded = serde_json::to_string(&response)?;
            writeln!(writer, "{encoded}")?;
            writer.flush()?;
        }
    }
    Ok(())
}
