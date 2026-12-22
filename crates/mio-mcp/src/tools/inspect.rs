//! Workspace, window, inspection, and event polling tools.

use anyhow::Result;
use mio_proto::{
    Message, Rect, Region, UiElementInfo, WindowInfo, WorkspaceInfo, MAX_INSPECT_DEPTH,
    MAX_INSPECT_ELEMENTS, SHARED_DESKTOP_WORKSPACE_ID,
};
use serde_json::{json, Value};

use super::{optional_u16, optional_u32, optional_u8, required_u64};
use crate::labels;
use crate::server::McpServer;

/// `mio_list_workspaces`: enumerate workspaces visible to the session.
pub(crate) fn list_workspaces(server: &mut McpServer) -> Result<Value> {
    let workspaces = server.client()?.list_workspaces()?;
    let items: Vec<Value> = workspaces.iter().map(workspace_json).collect();
    Ok(json!({ "workspaces": items }))
}

/// `mio_list_windows`: enumerate windows in a workspace.
pub(crate) fn list_windows(server: &mut McpServer, args: &Value) -> Result<Value> {
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let windows = server.client()?.list_windows(workspace_id)?;
    let items: Vec<Value> = windows.iter().map(window_json).collect();
    Ok(json!({ "workspace_id": workspace_id, "windows": items }))
}

/// `mio_inspect_window`: inspect a window's accessibility tree.
pub(crate) fn inspect_window(server: &mut McpServer, args: &Value) -> Result<Value> {
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let window_id = required_u64(args, "window_id")?;
    let max_depth = optional_u8(args, "max_depth", MAX_INSPECT_DEPTH)?;
    let max_elements = optional_u16(args, "max_elements", MAX_INSPECT_ELEMENTS)?;
    let tree = server
        .client()?
        .inspect_window(workspace_id, window_id, max_depth, max_elements)?;
    let elements: Vec<Value> = tree.elements.iter().map(element_json).collect();
    Ok(json!({ "window_id": tree.window_id, "elements": elements }))
}

/// `mio_poll_events`: collect asynchronous daemon events.
pub(crate) fn poll_events(server: &mut McpServer, args: &Value) -> Result<Value> {
    let timeout_ms = optional_u32(args, "timeout_ms", 500)?;
    let max_events = optional_u32(args, "max_events", 32)?;
    let mut events = Vec::new();
    if max_events > 0 {
        if let Some(message) = server.client()?.poll_event(timeout_ms)? {
            events.push(event_json(&message));
        }
        while events.len() < max_events as usize {
            match server.client()?.poll_event(0)? {
                Some(message) => events.push(event_json(&message)),
                None => break,
            }
        }
    }
    Ok(json!({ "events": events, "count": events.len() }))
}

/// `mio_resume_emergency_stop`: clear daemon emergency-stop state.
pub(crate) fn resume_emergency_stop(server: &mut McpServer) -> Result<Value> {
    server.client()?.resume_emergency_stop()?;
    Ok(json!({ "ok": true, "emergency_stop": false }))
}

fn workspace_json(workspace: &WorkspaceInfo) -> Value {
    json!({
        "workspace_id": workspace.workspace_id,
        "kind": workspace.kind.as_u8(),
        "capabilities": workspace.capabilities,
        "regions": workspace.regions.iter().map(region_json).collect::<Vec<_>>(),
        "capture_descriptor": workspace.capture_descriptor
    })
}

fn region_json(region: &Region) -> Value {
    json!({
        "region_id": region.region_id,
        "x": region.x,
        "y": region.y,
        "width": region.width,
        "height": region.height,
        "scale_x_fp16": region.scale_x_fp16,
        "scale_y_fp16": region.scale_y_fp16,
        "refresh_mhz": region.refresh_mhz,
        "flags": region.flags,
        "name": region.name
    })
}

fn rect_json(rect: &Rect) -> Value {
    json!({
        "x": rect.x,
        "y": rect.y,
        "width": rect.width,
        "height": rect.height
    })
}

fn window_json(window: &WindowInfo) -> Value {
    json!({
        "window_id": window.window_id,
        "pid": window.pid,
        "title": window.title,
        "app_id": window.app_id,
        "bounds": rect_json(&window.bounds),
        "resolved_tier": window.resolved_tier.as_u8(),
        "resolved_tier_name": labels::delivery_tier_name(window.resolved_tier),
        "policy_flags": window.policy_flags
    })
}

pub(crate) fn element_json(element: &UiElementInfo) -> Value {
    json!({
        "automation_id": element.automation_id,
        "name": element.name,
        "control_type": element.control_type,
        "bounds": rect_json(&element.bounds),
        "patterns": element.patterns,
        "depth": element.depth
    })
}

fn event_json(message: &Message) -> Value {
    match message {
        Message::HumanActivity(activity) => json!({
            "type": "human_activity",
            "workspace_id": activity.workspace_id,
            "kind": activity.kind.as_u8(),
            "kind_name": labels::human_activity_kind_name(activity.kind),
            "region_id": activity.region_id,
            "x": activity.x,
            "y": activity.y
        }),
        Message::SeatYield(yielded) => json!({
            "type": "seat_yield",
            "seat_id": yielded.seat_id,
            "reason": yielded.reason.as_u8(),
            "reason_name": labels::yield_reason_name(yielded.reason),
            "resume_after_ms": yielded.resume_after_ms
        }),
        Message::SeatResume(resumed) => json!({
            "type": "seat_resume",
            "seat_id": resumed.seat_id
        }),
        Message::DeliveryTierChanged(changed) => json!({
            "type": "delivery_tier_changed",
            "seat_id": changed.seat_id,
            "window_id": changed.window_id,
            "new_tier": changed.new_tier.as_u8(),
            "new_tier_name": labels::delivery_tier_name(changed.new_tier),
            "reason": changed.reason.as_u8(),
            "reason_name": labels::tier_change_reason_name(changed.reason)
        }),
        Message::PolicyBlocked(blocked) => json!({
            "type": "policy_blocked",
            "seat_id": blocked.seat_id,
            "window_id": blocked.window_id,
            "policy_reason": blocked.policy_reason.as_u16(),
            "policy_reason_name": labels::policy_reason_name(blocked.policy_reason)
        }),
        Message::EmergencyStop => json!({ "type": "emergency_stop" }),
        Message::WorkspaceTopologyChanged(changed) => json!({
            "type": "workspace_topology_changed",
            "workspace_id": changed.workspace_id,
            "regions": changed.regions.iter().map(region_json).collect::<Vec<_>>()
        }),
        Message::Error(err) => json!({
            "type": "error",
            "error_code": err.error_code.as_u16(),
            "error_name": labels::status_name(err.error_code.as_u16()),
            "seat_id": err.seat_id,
            "message": err.message
        }),
        other => json!({ "type": "message", "opcode": other.opcode() }),
    }
}
