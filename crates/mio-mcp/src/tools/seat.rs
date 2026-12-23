//! Seat lifecycle, target binding, and overlay tools.

use anyhow::{anyhow, bail, Result};
use mio_proto::{
    BindTarget, CreateSeat, LeaseMode, OverlayConfig, Rect, TargetKind, CAP_ALL,
    SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK, SHARED_DESKTOP_WORKSPACE_ID,
};
use serde_json::{json, Value};

use super::{
    optional_bool, optional_bool_value, optional_str, optional_u32, optional_u32_value,
    optional_u64, optional_u8, optional_u8_value, parse_hex_color, required_u32, required_u64,
    theme_to_json,
};
use crate::labels;
use crate::server::McpServer;

/// `mio_create_seat`: create a virtual input seat with overlay configuration.
pub(crate) fn create_seat(server: &mut McpServer, args: &Value) -> Result<Value> {
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let label = optional_str(args, "label")?.unwrap_or("mio-mcp").to_owned();
    let color = match optional_str(args, "color")? {
        Some(hex) => parse_hex_color(hex)?,
        None => 0xFF95_00FF,
    };
    let badge = optional_str(args, "badge")?.unwrap_or("MCP").to_owned();
    let theme_json = theme_arg(args)?.unwrap_or_default();
    let cursor_style = optional_u8(args, "cursor_style", 0)?;
    let allow_fallback = optional_bool(args, "allow_serialized_fallback", true)?;
    let exclude_from_capture = optional_bool(args, "exclude_from_capture", true)?;
    let flags = if allow_fallback {
        SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK
    } else {
        0
    };
    let overlay = OverlayConfig {
        visible: true,
        exclude_from_capture,
        rgba_color: color,
        cursor_style,
        badge_text: badge,
        theme_json,
    };
    let request = CreateSeat {
        workspace_id,
        label,
        requested_caps: CAP_ALL,
        flags,
        overlay: overlay.clone(),
    };
    let created = server.client()?.create_seat(request)?;
    server.register_seat(created.seat_id, overlay);
    Ok(json!({
        "seat_id": created.seat_id,
        "granted_caps": created.granted_caps,
        "default_tier": created.default_tier.as_u8(),
        "default_tier_name": labels::delivery_tier_name(created.default_tier),
        "keymap_format": created.keymap_format.as_u8(),
        "keymap_bytes": created.keymap_fd_or_bytes.len()
    }))
}

/// `mio_destroy_seat`: destroy a seat and remove it from session cleanup.
pub(crate) fn destroy_seat(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    server.client()?.destroy_seat(seat_id)?;
    server.mark_seat_destroyed(seat_id);
    Ok(json!({ "seat_id": seat_id, "destroyed": true }))
}

/// `mio_bind_target`: bind a seat to a window, PID, or CDP endpoint.
pub(crate) fn bind_target(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let _workspace_id = optional_u32_value(args, "workspace_id")?;
    let window_id = optional_u64(args, "window_id")?;
    let pid = optional_u32_value(args, "pid")?;
    let cdp_url = optional_str(args, "cdp_url")?;
    let specified = usize::from(window_id.is_some())
        + usize::from(pid.is_some())
        + usize::from(cdp_url.is_some());
    if specified > 1 {
        bail!("specify at most one of window_id, pid, or cdp_url");
    }
    let (target_kind, target_ref) = if let Some(window_id) = window_id {
        (TargetKind::WindowId, window_id.to_le_bytes().to_vec())
    } else if let Some(pid) = pid {
        (TargetKind::Pid, pid.to_le_bytes().to_vec())
    } else if let Some(url) = cdp_url {
        (TargetKind::CdpEndpoint, url.as_bytes().to_vec())
    } else {
        (TargetKind::None, Vec::new())
    };
    let lease_mode = parse_lease_mode(optional_str(args, "lease_mode")?.unwrap_or("exclusive"))?;
    let bound = server.client()?.bind_target(BindTarget {
        seat_id,
        target_kind,
        target_ref,
        lease_mode,
    })?;
    Ok(json!({
        "seat_id": bound.seat_id,
        "resolved_tier": bound.resolved_tier.as_u8(),
        "resolved_tier_name": labels::delivery_tier_name(bound.resolved_tier),
        "granted_caps": bound.granted_caps,
        "lease_id": bound.lease_id
    }))
}

/// `mio_set_cursor_theme`: update a seat's overlay appearance.
pub(crate) fn set_cursor_theme(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let mut overlay = server.overlay(seat_id);
    if let Some(theme_json) = theme_arg(args)? {
        overlay.theme_json = theme_json;
    }
    if let Some(hex) = optional_str(args, "color")? {
        overlay.rgba_color = parse_hex_color(hex)?;
    }
    if let Some(badge) = optional_str(args, "badge")? {
        overlay.badge_text = badge.to_owned();
    }
    if let Some(visible) = optional_bool_value(args, "visible")? {
        overlay.visible = visible;
    }
    if let Some(exclude) = optional_bool_value(args, "exclude_from_capture")? {
        overlay.exclude_from_capture = exclude;
    }
    if let Some(style) = optional_u8_value(args, "cursor_style")? {
        overlay.cursor_style = style;
    }
    server
        .client()?
        .configure_overlay(seat_id, overlay.clone())?;
    server.set_overlay(seat_id, overlay.clone());
    let rgba = overlay.rgba_color;
    Ok(json!({
        "seat_id": seat_id,
        "visible": overlay.visible,
        "exclude_from_capture": overlay.exclude_from_capture,
        "color": format!("#{rgba:08X}"),
        "badge": overlay.badge_text,
        "theme": overlay.theme_json,
        "cursor_style": overlay.cursor_style
    }))
}

/// `mio_transfer_lease`: atomically hand an exclusive window lease to another seat.
pub(crate) fn transfer_lease(server: &mut McpServer, args: &Value) -> Result<Value> {
    let from_seat_id = required_u32(args, "from_seat_id")?;
    let to_seat_id = required_u32(args, "to_seat_id")?;
    let window_id = required_u64(args, "window_id")?;
    let bound = server
        .client()?
        .transfer_lease(from_seat_id, to_seat_id, window_id)?;
    Ok(json!({
        "from_seat_id": from_seat_id,
        "to_seat_id": bound.seat_id,
        "window_id": window_id,
        "resolved_tier": bound.resolved_tier.as_u8(),
        "resolved_tier_name": labels::delivery_tier_name(bound.resolved_tier),
        "granted_caps": bound.granted_caps,
        "lease_id": bound.lease_id
    }))
}

/// `mio_acquire_region_lock`: reserve or release a sub-window pane lock for swarm work.
pub(crate) fn acquire_region_lock(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let window_id = required_u64(args, "window_id")?;
    let x = optional_i32(args, "x", 0)?;
    let y = optional_i32(args, "y", 0)?;
    let width = optional_u32(args, "width", 0)?;
    let height = optional_u32(args, "height", 0)?;
    let ack = server.client()?.acquire_region_lock(
        seat_id,
        window_id,
        Rect {
            x,
            y,
            width,
            height,
        },
    )?;
    Ok(json!({
        "seat_id": ack.seat_id,
        "window_id": ack.window_id,
        "lock_id": ack.lock_id,
        "released": ack.lock_id == 0
    }))
}

fn optional_i32(args: &Value, key: &str, default: i32) -> Result<i32> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => {
            let raw = value
                .as_i64()
                .ok_or_else(|| anyhow!("argument `{key}` must be an integer"))?;
            i32::try_from(raw).map_err(|_| anyhow!("argument `{key}` is out of range for i32"))
        }
    }
}

fn theme_arg(args: &Value) -> Result<Option<String>> {
    match args.get("theme") {
        None | Some(Value::Null) => Ok(None),
        Some(theme) => Ok(Some(theme_to_json(theme)?)),
    }
}

fn parse_lease_mode(value: &str) -> Result<LeaseMode> {
    match value.to_ascii_lowercase().as_str() {
        "none" => Ok(LeaseMode::None),
        "shared" => Ok(LeaseMode::SharedReadOnly),
        "exclusive" => Ok(LeaseMode::Exclusive),
        "preempt" => Ok(LeaseMode::ExclusivePreempt),
        other => {
            bail!("invalid lease_mode `{other}`; expected none, shared, exclusive, or preempt")
        }
    }
}
