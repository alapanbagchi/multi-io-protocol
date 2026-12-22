//! Native daemon-side state waiters (#2): UIA presence and visual change.

use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use mio_proto::{
    CaptureFrame, MAX_INSPECT_DEPTH, MAX_INSPECT_ELEMENTS, SHARED_DESKTOP_WORKSPACE_ID,
};
use serde_json::{json, Value};

use super::inspect::element_json;
use super::semantic_ops::find_element;
use super::{optional_f32, optional_str, optional_u32, optional_u64, required_str, required_u64};
use crate::image_ops;
use crate::protocol::{tool_image_result, ToolCallResult};
use crate::server::McpServer;

const MAX_WAIT_MS: u32 = 30_000;
const MIN_POLL_MS: u32 = 25;
const SETTLE_FRAME_DIFF_PCT: f32 = 0.5;

/// `mio_wait_for_ui`: poll a window's UIA tree until a locator appears/disappears.
pub(crate) fn wait_for_ui(server: &mut McpServer, args: &Value) -> Result<Value> {
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let window_id = required_u64(args, "window_id")?;
    let locator = required_str(args, "locator")?;
    let condition = optional_str(args, "condition")?.unwrap_or("appear");
    if condition != "appear" && condition != "disappear" {
        bail!("invalid condition `{condition}`; expected appear or disappear");
    }
    let timeout_ms = optional_u32(args, "timeout_ms", 5000)?.min(MAX_WAIT_MS);
    let poll_ms = optional_u32(args, "poll_interval_ms", 100)?.max(MIN_POLL_MS);
    let start = Instant::now();
    loop {
        let tree = server.client()?.inspect_window(
            workspace_id,
            window_id,
            MAX_INSPECT_DEPTH,
            MAX_INSPECT_ELEMENTS,
        )?;
        let found = find_element(&tree.elements, locator);
        let matched = if condition == "appear" {
            found.is_some()
        } else {
            found.is_none()
        };
        let elapsed_ms = start.elapsed().as_millis() as u64;
        if matched || elapsed_ms >= u64::from(timeout_ms) {
            return Ok(json!({
                "matched": matched,
                "condition": condition,
                "elapsed_ms": elapsed_ms,
                "element": found.map(element_json)
            }));
        }
        let remaining = u64::from(timeout_ms).saturating_sub(elapsed_ms);
        let sleep_ms = u64::from(poll_ms).min(remaining).max(1);
        std::thread::sleep(Duration::from_millis(sleep_ms));
    }
}

/// `mio_wait_for_visual_change`: poll captures until enough pixels change.
pub(crate) fn wait_for_visual_change(
    server: &mut McpServer,
    args: &Value,
) -> Result<ToolCallResult> {
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let window_id = optional_u64(args, "window_id")?.unwrap_or(0);
    let region_id = optional_u32(args, "region_id", 0)?;
    let max_width = optional_u32(args, "max_width", 640)?;
    let min_diff_pct = optional_f32(args, "min_diff_pct", 1.0)?;
    let settle_ms = optional_u32(args, "settle_ms", 0)?;
    let timeout_ms = optional_u32(args, "timeout_ms", 5000)?.min(MAX_WAIT_MS);
    let poll_ms = optional_u32(args, "poll_interval_ms", 120)?.max(MIN_POLL_MS);
    let start = Instant::now();
    let base_frame = capture(server, workspace_id, window_id, region_id, max_width)?;
    let base_rgb = image_ops::decode_png_rgb(&base_frame.data)?;
    let mut latest_rgb = base_rgb.clone();
    let mut changed = false;
    let mut stable_since: Option<Instant> = None;
    let mut latest_frame;
    let mut last_diff;
    loop {
        let frame = capture(server, workspace_id, window_id, region_id, max_width)?;
        let rgb = image_ops::decode_png_rgb(&frame.data)?;
        let frame_diff = image_ops::pixel_diff_pct(&latest_rgb, &rgb);
        last_diff = image_ops::pixel_diff_pct(&base_rgb, &rgb);
        latest_frame = frame;
        latest_rgb = rgb;
        let elapsed_ms = start.elapsed().as_millis() as u64;
        if last_diff >= min_diff_pct {
            changed = true;
        }
        if changed {
            if settle_ms == 0 {
                break;
            }
            if frame_diff >= SETTLE_FRAME_DIFF_PCT || stable_since.is_none() {
                stable_since = Some(Instant::now());
            } else if stable_since
                .is_some_and(|since| since.elapsed().as_millis() as u64 >= u64::from(settle_ms))
            {
                break;
            }
        }
        if elapsed_ms >= u64::from(timeout_ms) {
            break;
        }
        let remaining = u64::from(timeout_ms).saturating_sub(elapsed_ms);
        let sleep_ms = u64::from(poll_ms).min(remaining).max(1);
        std::thread::sleep(Duration::from_millis(sleep_ms));
    }
    let elapsed_ms = start.elapsed().as_millis() as u64;
    let meta = json!({
        "workspace_id": workspace_id,
        "window_id": window_id,
        "region_id": region_id,
        "width": latest_frame.width,
        "height": latest_frame.height,
        "changed": changed,
        "pixel_diff_pct": last_diff,
        "min_diff_pct": min_diff_pct,
        "settle_ms": settle_ms,
        "elapsed_ms": elapsed_ms
    });
    Ok(tool_image_result(
        meta,
        &latest_frame.data,
        latest_frame.mime_type,
    ))
}

fn capture(
    server: &mut McpServer,
    workspace_id: u32,
    window_id: u64,
    region_id: u32,
    max_width: u32,
) -> Result<CaptureFrame> {
    Ok(server
        .client()?
        .capture_target(workspace_id, window_id, region_id, max_width)?)
}
