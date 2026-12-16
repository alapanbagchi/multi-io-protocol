//! Strongly typed JSON-RPC 2.0 and MCP message structures.

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// JSON-RPC request envelope understood by the MCP server.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct JsonRpcRequest {
    /// JSON-RPC protocol version (`"2.0"`).
    #[serde(default = "default_jsonrpc")]
    pub jsonrpc: String,
    /// Request identifier; absent for notifications.
    #[serde(default)]
    pub id: Option<Value>,
    /// RPC method name.
    pub method: String,
    /// Method parameters.
    #[serde(default)]
    pub params: Option<Value>,
}

fn default_jsonrpc() -> String {
    "2.0".to_owned()
}

/// JSON-RPC response envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    /// JSON-RPC protocol version (`"2.0"`).
    pub jsonrpc: String,
    /// Request identifier (or `null` when it could not be parsed).
    pub id: Value,
    /// Successful result payload.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// Error payload.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

/// JSON-RPC error object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonRpcError {
    /// Numeric JSON-RPC error code.
    pub code: i64,
    /// Human-readable error message.
    pub message: String,
    /// Optional structured error details.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl JsonRpcError {
    /// Creates an error with the standard JSON-RPC code and message.
    #[must_use]
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
}

/// MCP tool descriptor returned by `tools/list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDef {
    /// Tool name.
    pub name: String,
    /// Human-readable tool description.
    pub description: String,
    /// JSON Schema for the tool arguments.
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

/// Content item inside a tool call result (text or base64 image).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ContentItem {
    /// Plain text payload.
    Text {
        /// Text payload.
        text: String,
    },
    /// Base64-encoded image payload.
    Image {
        /// Base64-encoded image bytes.
        data: String,
        /// Image MIME type such as `image/png`.
        #[serde(rename = "mimeType")]
        mime_type: String,
    },
}

impl ContentItem {
    /// Builds a `text` content item.
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text { text: text.into() }
    }
}

/// MCP `tools/call` result payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCallResult {
    /// Content items returned to the caller.
    pub content: Vec<ContentItem>,
    /// Whether the tool invocation failed.
    #[serde(rename = "isError")]
    pub is_error: bool,
}

/// Builds a successful JSON-RPC response.
#[must_use]
pub fn ok_response(id: Value, result: Value) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0".to_owned(),
        id,
        result: Some(result),
        error: None,
    }
}

/// Builds an error JSON-RPC response.
#[must_use]
pub fn error_response(id: Value, code: i64, message: impl Into<String>) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0".to_owned(),
        id,
        result: None,
        error: Some(JsonRpcError::new(code, message)),
    }
}

/// Wraps a JSON value as a successful MCP tool result.
#[must_use]
pub fn tool_json_result(value: Value) -> ToolCallResult {
    let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
    ToolCallResult {
        content: vec![ContentItem::text(text)],
        is_error: false,
    }
}

/// Wraps base64-encoded image bytes plus metadata JSON as a tool result.
#[must_use]
pub fn tool_image_result(meta_json: Value, png_bytes: &[u8], mime_type: String) -> ToolCallResult {
    let data = base64::engine::general_purpose::STANDARD.encode(png_bytes);
    let text = serde_json::to_string_pretty(&meta_json).unwrap_or_else(|_| meta_json.to_string());
    ToolCallResult {
        content: vec![
            ContentItem::Image { data, mime_type },
            ContentItem::Text { text },
        ],
        is_error: false,
    }
}

/// Wraps an error message as a failed MCP tool result.
#[must_use]
pub fn tool_error_result(message: impl Into<String>) -> ToolCallResult {
    ToolCallResult {
        content: vec![ContentItem::text(message)],
        is_error: true,
    }
}
