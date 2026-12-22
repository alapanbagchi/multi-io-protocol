#![forbid(unsafe_code)]
//! Native Rust Model Context Protocol (MCP `2024-11-05`) stdio server for MIO.

pub mod coords;
pub mod image_ops;
pub mod keys;
pub mod labels;
pub mod protocol;
pub mod schema;
pub mod server;
pub mod som;
pub mod tools;
pub mod transport;
pub mod verify;

pub use protocol::{
    error_response, ok_response, tool_error_result, tool_image_result, tool_json_result,
    ContentItem, JsonRpcError, JsonRpcRequest, JsonRpcResponse, ToolCallResult, ToolDef,
};
pub use schema::tool_definitions;
pub use server::{run_stdio, McpConfig, McpServer};
