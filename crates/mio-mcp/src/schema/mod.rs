//! JSON Schemas for all twenty-seven MIO agent tools.

mod suite;
mod tools;

use serde_json::{json, Value};

use crate::protocol::ToolDef;

fn tool(name: &str, description: &str, input_schema: Value) -> ToolDef {
    ToolDef {
        name: name.to_owned(),
        description: description.to_owned(),
        input_schema,
    }
}

fn theme_schema() -> Value {
    json!({
        "oneOf": [
            { "type": "string" },
            { "type": "object" }
        ],
        "description": "Cursor theme preset name or theme object"
    })
}

/// Returns the MCP tool definitions advertised by `tools/list`.
#[must_use]
pub fn tool_definitions() -> Vec<ToolDef> {
    let mut definitions = tools::base_tools();
    definitions.extend(extra_tools());
    definitions.extend(suite::suite_tools());
    definitions
}

fn extra_tools() -> Vec<ToolDef> {
    vec![
        tool(
            "mio_capture_window",
            "Capture a window or desktop region as a PNG image with MIO cursors excluded.",
            json!({
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "window_id": { "type": "integer", "minimum": 0 },
                    "region_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "max_width": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 }
                },
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_scroll",
            "Scroll the wheel at the current pointer or after moving to optional target coordinates.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "dx": { "type": "number" },
                    "dy": { "type": "number" },
                    "unit": { "type": "string", "enum": ["lines", "pixels"] },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "workspace_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "region_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "window_id": { "type": "integer", "minimum": 0 },
                    "coord_space": { "type": "string", "enum": ["region", "desktop", "window", "image"] },
                    "image_width": { "type": "integer", "minimum": 0 },
                    "image_height": { "type": "integer", "minimum": 0 }
                },
                "required": ["seat_id"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_drag",
            "Drag the pointer from one coordinate to another with an interpolated multi-step motion.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "from_x": { "type": "number" },
                    "from_y": { "type": "number" },
                    "to_x": { "type": "number" },
                    "to_y": { "type": "number" },
                    "button": { "type": "string", "enum": ["left", "right", "middle"] },
                    "steps": { "type": "integer", "minimum": 1, "maximum": 32 },
                    "workspace_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "region_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "window_id": { "type": "integer", "minimum": 0 },
                    "coord_space": { "type": "string", "enum": ["region", "desktop", "window", "image"] },
                    "image_width": { "type": "integer", "minimum": 0 },
                    "image_height": { "type": "integer", "minimum": 0 }
                },
                "required": ["seat_id", "from_x", "from_y", "to_x", "to_y"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_discover_cdp_targets",
            "Discover local Chromium/browser CDP targets on the loopback /json/list endpoint.",
            json!({
                "type": "object",
                "properties": {
                    "port": { "type": "integer", "minimum": 0, "maximum": 65535 }
                },
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_resume_emergency_stop",
            "Reset daemon emergency-stop state and resume seats.",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_transfer_lease",
            "Atomically hand an exclusive window lease from one seat to another with zero unleased gap.",
            json!({
                "type": "object",
                "properties": {
                    "from_seat_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "to_seat_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "window_id": { "type": "integer", "minimum": 0 }
                },
                "required": ["from_seat_id", "to_seat_id", "window_id"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_acquire_region_lock",
            "Reserve a non-overlapping sub-window rectangle for multi-agent collaboration (width=0 or height=0 releases).",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "window_id": { "type": "integer", "minimum": 0 },
                    "x": { "type": "integer" },
                    "y": { "type": "integer" },
                    "width": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "height": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 }
                },
                "required": ["seat_id", "window_id"],
                "additionalProperties": false
            }),
        ),
    ]
}
