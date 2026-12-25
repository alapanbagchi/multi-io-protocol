//! Newline-delimited JSON-RPC stdio transport loop.

use std::io::{BufRead, Write};

use anyhow::Result;
use serde_json::Value;

use super::McpServer;
use crate::protocol::{error_response, JsonRpcRequest};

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
