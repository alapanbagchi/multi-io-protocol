//! Schemas for the Agent-Native MCP Superpower Suite tools (#1-#6).

use serde_json::{json, Value};

use super::tool;
use crate::protocol::ToolDef;

fn u32_prop() -> Value {
    json!({ "type": "integer", "minimum": 0, "maximum": 4294967295u64 })
}

fn u64_prop() -> Value {
    json!({ "type": "integer", "minimum": 0 })
}

fn bool_prop() -> Value {
    json!({ "type": "boolean" })
}

fn verify_mode_prop() -> Value {
    json!({ "type": "string", "enum": ["full", "uia"] })
}

pub(super) fn suite_tools() -> Vec<ToolDef> {
    vec![
        tool(
            "mio_capture_annotated",
            "Capture a window as a PNG with numbered Set-of-Mark overlays and a mark legend.",
            json!({
                "type": "object",
                "properties": {
                    "window_id": u64_prop(),
                    "workspace_id": u32_prop(),
                    "max_width": u32_prop(),
                    "max_depth": { "type": "integer", "minimum": 0, "maximum": 255 },
                    "max_elements": { "type": "integer", "minimum": 0, "maximum": 65535 }
                },
                "required": ["window_id"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_act_mark",
            "Act on a cached Set-of-Mark element by mark_id with a direct cursor teleport.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": u32_prop(),
                    "mark_id": u32_prop(),
                    "window_id": u64_prop(),
                    "workspace_id": u32_prop(),
                    "action": {
                        "type": "string",
                        "enum": ["click", "double_click", "right_click", "click_and_type", "focus", "invoke"]
                    },
                    "text": { "type": "string" },
                    "replace": bool_prop(),
                    "highlight": bool_prop(),
                    "verify_effect": bool_prop(),
                    "verify_mode": verify_mode_prop()
                },
                "required": ["seat_id", "mark_id"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_click_element",
            "Inspect a window's live UIA tree, resolve a locator, teleport, and click or invoke.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": u32_prop(),
                    "window_id": u64_prop(),
                    "locator": { "type": "string" },
                    "workspace_id": u32_prop(),
                    "button": { "type": "string", "enum": ["left", "right", "middle"] },
                    "double_click": bool_prop(),
                    "prefer_invoke": bool_prop(),
                    "highlight": bool_prop(),
                    "verify_effect": bool_prop(),
                    "verify_mode": verify_mode_prop()
                },
                "required": ["seat_id", "window_id", "locator"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_fill_form",
            "Inspect once, then teleport, click, and type each form field, optionally submitting.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": u32_prop(),
                    "window_id": u64_prop(),
                    "workspace_id": u32_prop(),
                    "fields": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 32,
                        "items": {
                            "type": "object",
                            "properties": {
                                "locator": { "type": "string" },
                                "value": { "type": "string" },
                                "replace": bool_prop()
                            },
                            "required": ["locator", "value"],
                            "additionalProperties": false
                        }
                    },
                    "submit_locator": { "type": "string" },
                    "verify_effect": bool_prop(),
                    "verify_mode": verify_mode_prop()
                },
                "required": ["seat_id", "window_id", "fields"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_wait_for_ui",
            "Poll a window's UIA tree until a locator appears or disappears.",
            json!({
                "type": "object",
                "properties": {
                    "window_id": u64_prop(),
                    "locator": { "type": "string" },
                    "condition": { "type": "string", "enum": ["appear", "disappear"] },
                    "timeout_ms": { "type": "integer", "minimum": 0, "maximum": 30000 },
                    "poll_interval_ms": { "type": "integer", "minimum": 25, "maximum": 30000 },
                    "workspace_id": u32_prop()
                },
                "required": ["window_id", "locator"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_wait_for_visual_change",
            "Poll captures until a region changes by pixel difference, optionally settling.",
            json!({
                "type": "object",
                "properties": {
                    "window_id": u64_prop(),
                    "region_id": u32_prop(),
                    "workspace_id": u32_prop(),
                    "max_width": u32_prop(),
                    "min_diff_pct": { "type": "number" },
                    "settle_ms": u32_prop(),
                    "timeout_ms": { "type": "integer", "minimum": 0, "maximum": 30000 },
                    "poll_interval_ms": { "type": "integer", "minimum": 25, "maximum": 30000 }
                },
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_run_batch",
            "Run an ordered batch of input/semantic steps atomically with optional final capture.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": u32_prop(),
                    "window_id": u64_prop(),
                    "workspace_id": u32_prop(),
                    "steps": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 32,
                        "items": {
                            "type": "object",
                            "properties": { "op": { "type": "string" } },
                            "required": ["op"],
                            "additionalProperties": true
                        }
                    },
                    "stop_on_error": bool_prop(),
                    "capture_after": bool_prop(),
                    "annotated_after": bool_prop(),
                    "verify_effect": bool_prop(),
                    "verify_mode": verify_mode_prop()
                },
                "required": ["seat_id", "steps"],
                "additionalProperties": false
            }),
        ),
        tool(
            "mio_insert_block",
            "Commit up to 64 KiB of text in <=4096-byte chunks via the bulk-paste fast path.",
            json!({
                "type": "object",
                "properties": {
                    "seat_id": u32_prop(),
                    "text": { "type": "string" },
                    "replace": bool_prop()
                },
                "required": ["seat_id", "text"],
                "additionalProperties": false
            }),
        ),
    ]
}
