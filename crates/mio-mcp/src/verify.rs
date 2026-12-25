//! Zero-turn effect verification: lightweight UIA + pixel snapshots.

mod diff;
mod mode;

use std::time::Duration;

use anyhow::{anyhow, Result};
use mio_proto::{
    UiElementInfo, MAX_INSPECT_DEPTH, MAX_INSPECT_ELEMENTS, SHARED_DESKTOP_WORKSPACE_ID,
};
use serde_json::{json, Value};

use crate::image_ops;
use crate::server::McpServer;
use crate::tools::{optional_bool, optional_str, optional_u32, optional_u64};

pub use diff::diff_ui_elements;
pub use mode::{parse_verify_mode, VerifyMode, VerifyModeInput};

const VERIFY_MAX_DEPTH: u8 = MAX_INSPECT_DEPTH;
const VERIFY_MAX_ELEMENTS: u16 = MAX_INSPECT_ELEMENTS;
const VERIFY_MAX_WIDTH: u32 = 480;
const VERIFY_PIXEL_THRESHOLD: f32 = 0.1;

/// Pre-action snapshot of UIA element signatures and optional downsampled pixels.
#[derive(Debug, Clone)]
pub struct BeforeSnapshot {
    /// Workspace containing the inspected window.
    pub workspace_id: u32,
    /// Window inspected before the action.
    pub window_id: u64,
    /// Verification depth used for this snapshot.
    pub mode: VerifyMode,
    /// Element signatures paired with their captured UI Automation data.
    pub elements: Vec<(String, UiElementInfo)>,
    /// Optional `(width, height, RGB bytes)` pixel snapshot for full mode.
    pub pixels: Option<(u32, u32, Vec<u8>)>,
}

/// Captures a full-mode pre-action snapshot.
pub fn capture_before_snapshot(
    server: &mut McpServer,
    workspace_id: u32,
    window_id: u64,
) -> Result<BeforeSnapshot> {
    capture_before_snapshot_with_mode(server, workspace_id, window_id, VerifyMode::Full)
}

/// Captures a pre-action snapshot for the requested verification mode.
pub fn capture_before_snapshot_with_mode(
    server: &mut McpServer,
    workspace_id: u32,
    window_id: u64,
    mode: VerifyMode,
) -> Result<BeforeSnapshot> {
    let tree = server.client()?.inspect_window(
        workspace_id,
        window_id,
        VERIFY_MAX_DEPTH,
        VERIFY_MAX_ELEMENTS,
    )?;
    let elements = tree
        .elements
        .iter()
        .map(|element| (signature(element), element.clone()))
        .collect();
    let pixels = if mode == VerifyMode::Full {
        let frame =
            server
                .client()?
                .capture_target(workspace_id, window_id, 0, VERIFY_MAX_WIDTH)?;
        Some(image_ops::decode_png_rgb(&frame.data)?)
    } else {
        None
    };
    Ok(BeforeSnapshot {
        workspace_id,
        window_id,
        mode,
        elements,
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
    let after_elements: Vec<(String, UiElementInfo)> = tree
        .elements
        .iter()
        .map(|element| (signature(element), element.clone()))
        .collect();
    let pixel_diff_pct = match before.mode {
        VerifyMode::Full => {
            let frame = server.client()?.capture_target(
                before.workspace_id,
                before.window_id,
                0,
                VERIFY_MAX_WIDTH,
            )?;
            let after_pixels = image_ops::decode_png_rgb(&frame.data)?;
            let before_pixels = before
                .pixels
                .as_ref()
                .ok_or_else(|| anyhow!("full verification snapshot is missing pixel data"))?;
            Some(image_ops::pixel_diff_pct(before_pixels, &after_pixels))
        }
        VerifyMode::Uia => None,
    };
    let diff = diff_ui_elements(&before.elements, &after_elements);
    let ui_changed = ["ui_added", "ui_removed"].iter().any(|key| {
        diff.get(*key)
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty())
    });
    let changed = ui_changed || pixel_diff_pct.is_some_and(|pct| pct > VERIFY_PIXEL_THRESHOLD);
    Ok(json!({
        "mode": before.mode.as_str(),
        "changed": changed,
        "pixel_diff_pct": pixel_diff_pct,
        "ui_added": diff["ui_added"].clone(),
        "ui_removed": diff["ui_removed"].clone(),
        "elements_added": diff["elements_added"].clone(),
        "elements_removed": diff["elements_removed"].clone()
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
    let mode = parse_verify_mode(optional_str(args, "verify_mode")?)?;
    Ok(Some(capture_before_snapshot_with_mode(
        server,
        workspace_id,
        window_id,
        mode,
    )?))
}

/// Reads `verify_effect`/`verify_mode`/`workspace_id`/`window_id` from tool arguments.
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
    let wait_ms = before.mode.default_wait_ms();
    let report = diff_after_action(server, before, wait_ms)?;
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
