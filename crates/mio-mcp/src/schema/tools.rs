//! Base MIO tool definitions (workspaces, inspection, seats, input).

use serde_json::json;

use super::{theme_schema, tool};
use crate::protocol::ToolDef;

pub(super) fn base_tools() -> Vec<ToolDef> {
    vec![
        tool(
            "mio_list_workspaces",
            "List MIO workspaces and their regions.",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_list_windows",
            "List windows visible in a workspace.",
            json!({
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 }
                },
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_inspect_window",
            "Inspect a window's semantic accessibility tree.",
            json!({
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "window_id": { "type": "integer", "minimum": 0 },
                    "max_depth": { "type": "integer", "minimum": 0, "maximum": 255 },
                    "max_elements": { "type": "integer", "minimum": 0, "maximum": 65535 }
                },
                "required": ["window_id"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_create_seat",
            "Create a virtual input seat with overlay settings.",
            json!({
                "type": "object",
                "properties": {
                    "workspace_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "label": { "type": "string" },
                    "color": { "type": "string", "pattern": "^#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?$" },
                    "badge": { "type": "string" },
                    "theme": theme_schema(),
                    "cursor_style": { "type": "integer", "minimum": 0, "maximum": 255 },
                    "allow_serialized_fallback": { "type": "boolean" },
                    "exclude_from_capture": { "type": "boolean" }
                },
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_destroy_seat",
            "Destroy a virtual input seat.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 }
                },
                "required": ["seat_id"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_bind_target",
            "Bind a seat to a window, process, or CDP endpoint.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "workspace_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "window_id": { "type": "integer", "minimum": 0 },
                    "pid": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "cdp_url": { "type": "string" },
                    "lease_mode": { "type": "string", "enum": ["none", "shared", "exclusive", "preempt"] }
                },
                "required": ["seat_id"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_set_cursor_theme",
            "Update a seat's cursor overlay appearance.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "theme": theme_schema(),
                    "color": { "type": "string", "pattern": "^#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?$" },
                    "badge": { "type": "string" },
                    "visible": { "type": "boolean" },
                    "exclude_from_capture": { "type": "boolean" },
                    "cursor_style": { "type": "integer", "minimum": 0, "maximum": 255 }
                },
                "required": ["seat_id"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_move_and_click",
            "Move the seat pointer and optionally click or highlight. Coordinates default to region-local logical pixels; coord_space selects region, desktop, window, or capture-image pixels.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "workspace_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "region_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "window_id": { "type": "integer", "minimum": 0 },
                    "coord_space": { "type": "string", "enum": ["region", "desktop", "window", "image"] },
                    "image_width": { "type": "integer", "minimum": 0 },
                    "image_height": { "type": "integer", "minimum": 0 },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "button": { "type": "string", "enum": ["left", "right", "middle"] },
                    "click": { "type": "boolean" },
                    "double_click": { "type": "boolean" },
                    "highlight": { "type": "boolean" },
                    "verify_effect": { "type": "boolean" },
                    "verify_mode": { "type": "string", "enum": ["full", "uia"] }
                },
                "required": ["seat_id", "x", "y"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_type_text",
            "Commit UTF-8 text into the focused field.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "text": { "type": "string" },
                    "replace": { "type": "boolean" },
                    "workspace_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "window_id": { "type": "integer", "minimum": 0 },
                    "verify_effect": { "type": "boolean" },
                    "verify_mode": { "type": "string", "enum": ["full", "uia"] }
                },
                "required": ["seat_id", "text"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_press_key",
            "Press and release a physical HID key. Accepts human key names/chords such as \"Enter\", \"Ctrl+S\", \"Ctrl+Shift+Z\", \"Alt+F4\", or legacy hid_usage.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "key": {
                        "type": "string",
                        "description": "Key name or shortcut, e.g. Enter, Esc, F5, a, Ctrl+S, Ctrl+Shift+Z"
                    },
                    "hid_usage": {
                        "type": "integer",
                        "minimum": 0,
                        "maximum": 4294967295u64,
                        "description": "Legacy USB HID usage code; alternative to key"
                    },
                    "modifiers": {
                        "oneOf": [
                            { "type": "array", "items": { "type": "string" } },
                            { "type": "integer", "minimum": 0, "maximum": 65535 }
                        ],
                        "description": "Modifier names (ctrl, shift, alt, win) or legacy bitmask"
                    },
                    "workspace_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "window_id": { "type": "integer", "minimum": 0 },
                    "verify_effect": { "type": "boolean" },
                    "verify_mode": { "type": "string", "enum": ["full", "uia"] }
                },
                "required": ["seat_id"],
                "anyOf": [
                    { "required": ["key"] },
                    { "required": ["hid_usage"] }
                ],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_semantic_action",
            "Invoke an accessibility or bridge semantic action.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "action": {
                        "type": "string",
                        "enum": ["invoke", "focus", "scroll_into_view", "toggle", "select"]
                    },
                    "locator": { "type": "string" },
                    "workspace_id": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "window_id": { "type": "integer", "minimum": 0 },
                    "verify_effect": { "type": "boolean" },
                    "verify_mode": { "type": "string", "enum": ["full", "uia"] }
                },
                "required": ["seat_id", "action"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_poll_events",
            "Poll arbitration and telemetry events from MIO.",
            json!({
                "type": "object",
                "properties": {
                    "timeout_ms": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 },
                    "max_events": { "type": "integer", "minimum": 0, "maximum": 4294967295u64 }
                },
                "additionalProperties": false
            }),
        ),
    ]
}
