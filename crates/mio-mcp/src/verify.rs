//! Zero-turn effect verification: lightweight UIA + pixel snapshots.

use std::time::Duration;

use anyhow::{anyhow, Result};
use mio_proto::{
    UiElementInfo, MAX_INSPECT_DEPTH, MAX_INSPECT_ELEMENTS, SHARED_DESKTOP_WORKSPACE_ID,
};
use serde_json::{json, Value};

use crate::image_ops;
use crate::server::McpServer;
use crate::tools::{optional_bool, optional_u32, optional_u64};

const VERIFY_MAX_DEPTH: u8 = MAX_INSPECT_DEPTH;
const VERIFY_MAX_ELEMENTS: u16 = MAX_INSPECT_ELEMENTS;
const VERIFY_MAX_WIDTH: u32 = 480;
const VERIFY_PIXEL_THRESHOLD: f32 = 0.1;

/// Pre-action snapshot of UIA element signatures and downsampled pixels.
#[derive(Debug, Clone)]
pub struct BeforeSnapshot {
    workspace_id: u32,
    window_id: u64,
    elements: Vec<String>,
    pixels: (u32, u32, Vec<u8>),
}

/// Captures element signatures and a ~480px RGB buffer before an action.
pub fn capture_before_snapshot(
    server: &mut McpServer,
    workspace_id: u32,
    window_id: u64,
) -> Result<BeforeSnapshot> {
    let tree = server.client()?.inspect_window(
        workspace_id,
        window_id,
        VERIFY_MAX_DEPTH,
        VERIFY_MAX_ELEMENTS,
    )?;
    let frame = server
        .client()?
        .capture_target(workspace_id, window_id, 0, VERIFY_MAX_WIDTH)?;
    let pixels = image_ops::decode_png_rgb(&frame.data)?;
    Ok(BeforeSnapshot {
        workspace_id,
        window_id,
        elements: tree.elements.iter().map(signature).collect(),
        pixels,
    })
}

/// Waits `wait_ms`, re-captures, and returns a JSON effect diff report.
pub fn diff_after_action(
    server: &mut McpServer,
    before: BeforeSnapshot,
    wait_ms: u64,
) -> Result<Value> {
    if wait_ms > 0 {
        std::thread::sleep(Duration::from_millis(wait_ms));
    }
    let tree = server.client()?.inspect_window(
        before.workspace_id,
        before.window_id,
        VERIFY_MAX_DEPTH,
        VERIFY_MAX_ELEMENTS,
    )?;
    let after_elements: Vec<String> = tree.elements.iter().map(signature).collect();
    let frame = server.client()?.capture_target(
        before.workspace_id,
        before.window_id,
        0,
        VERIFY_MAX_WIDTH,
    )?;
    let after_pixels = image_ops::decode_png_rgb(&frame.data)?;
    let pixel_diff_pct = image_ops::pixel_diff_pct(&before.pixels, &after_pixels);
    let ui_added: Vec<&String> = after_elements
        .iter()
        .filter(|sig| !before.elements.contains(sig))
        .collect();
    let ui_removed: Vec<&String> = before
        .elements
        .iter()
        .filter(|sig| !after_elements.contains(sig))
        .collect();
    let changed =
        !ui_added.is_empty() || !ui_removed.is_empty() || pixel_diff_pct > VERIFY_PIXEL_THRESHOLD;
    Ok(json!({
        "changed": changed,
        "pixel_diff_pct": pixel_diff_pct,
        "ui_added": ui_added,
        "ui_removed": ui_removed
    }))
}

/// Captures a pre-action snapshot when `verify_effect` is true and a window is known.
pub(crate) fn before_for(
    server: &mut McpServer,
    args: &Value,
    workspace_id: u32,
    window_id: u64,
) -> Result<Option<BeforeSnapshot>> {
    if !optional_bool(args, "verify_effect", false)? {
        return Ok(None);
    }
    if window_id == 0 {
        return Err(anyhow!("verify_effect requires a non-zero window_id"));
    }
    Ok(Some(capture_before_snapshot(
        server,
        workspace_id,
        window_id,
    )?))
}

/// Reads `verify_effect`/`workspace_id`/`window_id` from tool arguments.
pub(crate) fn before_if_requested(
    server: &mut McpServer,
    args: &Value,
) -> Result<Option<BeforeSnapshot>> {
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let window_id = optional_u64(args, "window_id")?.unwrap_or(0);
    before_for(server, args, workspace_id, window_id)
}

/// Attaches an optional `verification` field to a tool result object.
pub(crate) fn attach(
    server: &mut McpServer,
    before: Option<BeforeSnapshot>,
    mut result: Value,
) -> Result<Value> {
    let Some(before) = before else {
        return Ok(result);
    };
    let report = diff_after_action(server, before, 80)?;
    if let Some(object) = result.as_object_mut() {
        object.insert("verification".to_owned(), report);
    }
    Ok(result)
}

fn signature(element: &UiElementInfo) -> String {
    let b = element.bounds;
    format!(
        "{}|{}|{}|{}|{},{}|{}x{}|{}",
        element.automation_id,
        element.name,
        element.control_type,
        element.depth,
        b.x,
        b.y,
        b.width,
        b.height,
        element.patterns
    )
}
