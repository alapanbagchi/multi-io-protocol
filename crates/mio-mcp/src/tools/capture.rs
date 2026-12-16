//! Window capture, coordinate metadata, and local CDP target discovery.

use anyhow::{Context, Result};
use mio_bridge_cdp::CdpTargetInfo;
use mio_proto::{Region, WindowInfo, SHARED_DESKTOP_WORKSPACE_ID};
use serde_json::{json, Value};

use super::{optional_u16, optional_u32, optional_u64};
use crate::coords::{self, SourceBounds};
use crate::protocol::{tool_image_result, tool_json_result, ToolCallResult};
use crate::server::McpServer;

/// `mio_capture_window`: capture a window or desktop region as a PNG image.
pub(crate) fn capture_window(server: &mut McpServer, args: &Value) -> Result<ToolCallResult> {
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let window_id = optional_u64(args, "window_id")?.unwrap_or(0);
    let requested_region_id = optional_u32(args, "region_id", 0)?;
    let max_width = optional_u32(args, "max_width", 1280)?;
    let (frame, workspaces, windows) = {
        let client = server.client()?;
        let frame =
            client.capture_target(workspace_id, window_id, requested_region_id, max_width)?;
        let workspaces = client.list_workspaces()?;
        let windows = if window_id != 0 {
            client.list_windows(workspace_id)?
        } else {
            Vec::new()
        };
        (frame, workspaces, windows)
    };
    let regions = coords::workspace_regions(&workspaces, workspace_id);
    let (source_bounds, region_id) = resolve_capture_bounds(
        window_id,
        requested_region_id,
        &windows,
        regions,
        frame.width,
        frame.height,
    );
    let (scale_x, scale_y) = coords::capture_scales(
        source_bounds.width,
        source_bounds.height,
        frame.width,
        frame.height,
    );
    let hint = coordinate_hint(window_id, region_id, frame.width, frame.height);
    let meta = json!({
        "workspace_id": workspace_id,
        "window_id": window_id,
        "region_id": region_id,
        "source_bounds": {
            "x": source_bounds.x,
            "y": source_bounds.y,
            "width": source_bounds.width,
            "height": source_bounds.height
        },
        "width": frame.width,
        "height": frame.height,
        "scale_x": scale_x,
        "scale_y": scale_y,
        "mime_type": &frame.mime_type,
        "byte_len": frame.data.len(),
        "coordinate_hint": hint
    });
    Ok(tool_image_result(meta, &frame.data, frame.mime_type))
}

fn resolve_capture_bounds(
    window_id: u64,
    requested_region_id: u32,
    windows: &[WindowInfo],
    regions: &[Region],
    frame_width: u32,
    frame_height: u32,
) -> (SourceBounds, u32) {
    let fallback = SourceBounds {
        x: 0,
        y: 0,
        width: frame_width,
        height: frame_height,
    };
    if window_id != 0 {
        if let Some(window) = windows.iter().find(|window| window.window_id == window_id) {
            let bounds = coords::window_bounds(window);
            let region_id = coords::containing_region_id(regions, &bounds)
                .or_else(|| coords::select_region(regions, 0).map(|region| region.region_id))
                .unwrap_or(0);
            return (bounds, region_id);
        }
        return (fallback, requested_region_id);
    }
    if let Some(region) = coords::select_region(regions, requested_region_id) {
        return (coords::region_bounds(region), region.region_id);
    }
    (fallback, requested_region_id)
}

fn coordinate_hint(window_id: u64, region_id: u32, width: u32, height: u32) -> String {
    if window_id != 0 {
        format!(
            "Pass image pixels to mio_move_and_click/mio_drag/mio_scroll with coord_space=\"image\", image_width={width}, image_height={height}, window_id={window_id}; or use coord_space=\"window\" with window-relative pixels and the same window_id."
        )
    } else {
        format!(
            "Pass image pixels to mio_move_and_click/mio_drag/mio_scroll with coord_space=\"image\", image_width={width}, image_height={height}, region_id={region_id}; or use coord_space=\"desktop\" with virtual-desktop pixels."
        )
    }
}

/// `mio_discover_cdp_targets`: discover browser CDP targets on the loopback port.
pub(crate) fn discover_cdp_targets(args: &Value) -> Result<ToolCallResult> {
    let port = optional_u16(args, "port", 9222)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("failed to build tokio runtime for CDP discovery")?;
    let targets = runtime
        .block_on(mio_bridge_cdp::fetch_target_list(port))
        .with_context(|| format!("failed to discover CDP targets on port {port}"))?;
    let items: Vec<Value> = targets.iter().map(target_json).collect();
    Ok(tool_json_result(json!({ "port": port, "targets": items })))
}

fn target_json(target: &CdpTargetInfo) -> Value {
    json!({
        "id": &target.id,
        "type": &target.target_type,
        "title": &target.title,
        "url": &target.url,
        "webSocketDebuggerUrl": &target.web_socket_debugger_url
    })
}
