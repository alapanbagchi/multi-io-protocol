//! Tool handlers and shared JSON argument utilities.

mod actions;
pub mod batch;
pub mod capture;
pub mod input;
pub mod inspect;
pub mod seat;
pub mod semantic_ops;
pub mod som;
pub mod wait;
use anyhow::{anyhow, bail, Result};
use mio_proto::FrameAck;
use serde_json::{json, Value};

use crate::labels;
use crate::protocol::{tool_json_result, ToolCallResult};
use crate::server::McpServer;

/// Parses `#RRGGBB` or `#RRGGBBAA` into packed `0xRRGGBBAA` RGBA.
pub fn parse_hex_color(input: &str) -> Result<u32> {
    let hex = input
        .strip_prefix('#')
        .ok_or_else(|| anyhow!("color must start with '#'"))?;
    if hex.len() != 6 && hex.len() != 8 {
        bail!("color must be #RRGGBB or #RRGGBBAA");
    }
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("color contains non-hexadecimal digits");
    }
    let raw = u32::from_str_radix(hex, 16)
        .map_err(|_| anyhow!("color could not be parsed as hexadecimal"))?;
    Ok(if hex.len() == 6 {
        (raw << 8) | 0xFF
    } else {
        raw
    })
}

/// Converts a theme preset string or JSON object into `theme_json`.
pub fn theme_to_json(theme: &Value) -> Result<String> {
    match theme {
        Value::String(name) => Ok(name.clone()),
        Value::Object(_) => Ok(serde_json::to_string(theme)?),
        _ => bail!("theme must be a string preset or a JSON object"),
    }
}

/// Dispatches one MCP `tools/call` invocation to its handler.
pub(crate) fn dispatch(server: &mut McpServer, name: &str, args: &Value) -> Result<ToolCallResult> {
    let empty = Value::Object(serde_json::Map::new());
    let args = if args.is_null() { &empty } else { args };
    if !args.is_object() {
        bail!("tool arguments must be a JSON object");
    }
    match name {
        "mio_list_workspaces" => json_result(inspect::list_workspaces(server)),
        "mio_list_windows" => json_result(inspect::list_windows(server, args)),
        "mio_inspect_window" => json_result(inspect::inspect_window(server, args)),
        "mio_create_seat" => json_result(seat::create_seat(server, args)),
        "mio_destroy_seat" => json_result(seat::destroy_seat(server, args)),
        "mio_bind_target" => json_result(seat::bind_target(server, args)),
        "mio_set_cursor_theme" => json_result(seat::set_cursor_theme(server, args)),
        "mio_move_and_click" => json_result(input::move_and_click(server, args)),
        "mio_scroll" => json_result(input::scroll(server, args)),
        "mio_drag" => json_result(input::drag(server, args)),
        "mio_type_text" => json_result(input::type_text(server, args)),
        "mio_press_key" => json_result(input::press_key(server, args)),
        "mio_semantic_action" => json_result(input::semantic_action(server, args)),
        "mio_poll_events" => json_result(inspect::poll_events(server, args)),
        "mio_capture_window" => capture::capture_window(server, args),
        "mio_discover_cdp_targets" => capture::discover_cdp_targets(args),
        "mio_resume_emergency_stop" => json_result(inspect::resume_emergency_stop(server)),
        "mio_capture_annotated" => som::capture_annotated(server, args),
        "mio_act_mark" => json_result(som::act_mark(server, args)),
        "mio_click_element" => json_result(semantic_ops::click_element(server, args)),
        "mio_fill_form" => json_result(semantic_ops::fill_form(server, args)),
        "mio_wait_for_ui" => json_result(wait::wait_for_ui(server, args)),
        "mio_wait_for_visual_change" => wait::wait_for_visual_change(server, args),
        "mio_run_batch" => batch::run_batch(server, args),
        "mio_insert_block" => json_result(input::insert_block(server, args)),
        "mio_transfer_lease" => json_result(seat::transfer_lease(server, args)),
        "mio_acquire_region_lock" => json_result(seat::acquire_region_lock(server, args)),
        _ => bail!("unknown tool: {name}"),
    }
}

fn json_result(result: Result<Value>) -> Result<ToolCallResult> {
    result.map(tool_json_result)
}

fn get_u64(args: &Value, key: &str) -> Result<Option<u64>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .map(Some)
            .ok_or_else(|| anyhow!("argument `{key}` must be a non-negative integer")),
    }
}

/// Reads a required unsigned 32-bit integer argument.
pub(crate) fn required_u32(args: &Value, key: &str) -> Result<u32> {
    let value = get_u64(args, key)?.ok_or_else(|| anyhow!("missing required argument `{key}`"))?;
    u32::try_from(value).map_err(|_| anyhow!("argument `{key}` is out of range for u32"))
}

/// Reads an optional unsigned 32-bit integer argument.
pub(crate) fn optional_u32(args: &Value, key: &str, default: u32) -> Result<u32> {
    match get_u64(args, key)? {
        None => Ok(default),
        Some(value) => {
            u32::try_from(value).map_err(|_| anyhow!("argument `{key}` is out of range for u32"))
        }
    }
}

/// Reads an optional unsigned 32-bit integer argument, preserving absence.
pub(crate) fn optional_u32_value(args: &Value, key: &str) -> Result<Option<u32>> {
    match get_u64(args, key)? {
        None => Ok(None),
        Some(value) => u32::try_from(value)
            .map(Some)
            .map_err(|_| anyhow!("argument `{key}` is out of range for u32")),
    }
}

/// Reads a required unsigned 64-bit integer argument.
pub(crate) fn required_u64(args: &Value, key: &str) -> Result<u64> {
    get_u64(args, key)?.ok_or_else(|| anyhow!("missing required argument `{key}`"))
}

/// Reads an optional unsigned 64-bit integer argument.
pub(crate) fn optional_u64(args: &Value, key: &str) -> Result<Option<u64>> {
    get_u64(args, key)
}

/// Reads an optional 8-bit unsigned integer argument.
pub(crate) fn optional_u8(args: &Value, key: &str, default: u8) -> Result<u8> {
    match get_u64(args, key)? {
        None => Ok(default),
        Some(value) => {
            u8::try_from(value).map_err(|_| anyhow!("argument `{key}` is out of range for u8"))
        }
    }
}

/// Reads an optional 8-bit unsigned integer argument, preserving absence.
pub(crate) fn optional_u8_value(args: &Value, key: &str) -> Result<Option<u8>> {
    match get_u64(args, key)? {
        None => Ok(None),
        Some(value) => u8::try_from(value)
            .map(Some)
            .map_err(|_| anyhow!("argument `{key}` is out of range for u8")),
    }
}

/// Reads an optional 16-bit unsigned integer argument.
pub(crate) fn optional_u16(args: &Value, key: &str, default: u16) -> Result<u16> {
    match get_u64(args, key)? {
        None => Ok(default),
        Some(value) => {
            u16::try_from(value).map_err(|_| anyhow!("argument `{key}` is out of range for u16"))
        }
    }
}

/// Reads a required string argument.
pub(crate) fn required_str<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("missing or invalid string argument `{key}`"))
}

/// Reads an optional string argument.
pub(crate) fn optional_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.as_str())),
        Some(_) => bail!("argument `{key}` must be a string"),
    }
}

/// Reads a required floating-point argument.
pub(crate) fn required_f32(args: &Value, key: &str) -> Result<f32> {
    let value = args
        .get(key)
        .ok_or_else(|| anyhow!("missing required argument `{key}`"))?;
    let number = value
        .as_f64()
        .ok_or_else(|| anyhow!("argument `{key}` must be a number"))?;
    Ok(number as f32)
}

/// Reads an optional floating-point argument, preserving absence.
pub(crate) fn optional_f32_value(args: &Value, key: &str) -> Result<Option<f32>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_f64()
            .map(|number| Some(number as f32))
            .ok_or_else(|| anyhow!("argument `{key}` must be a number")),
    }
}

/// Reads an optional floating-point argument.
pub(crate) fn optional_f32(args: &Value, key: &str, default: f32) -> Result<f32> {
    Ok(optional_f32_value(args, key)?.unwrap_or(default))
}

/// Reads an optional boolean argument.
pub(crate) fn optional_bool(args: &Value, key: &str, default: bool) -> Result<bool> {
    Ok(optional_bool_value(args, key)?.unwrap_or(default))
}

/// Reads an optional boolean argument, preserving absence.
pub(crate) fn optional_bool_value(args: &Value, key: &str) -> Result<Option<bool>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => bail!("argument `{key}` must be a boolean"),
    }
}

/// Converts a frame acknowledgement into the standard tool JSON payload.
pub(crate) fn frame_ack_json(ack: &FrameAck) -> Value {
    json!({
        "seat_id": ack.seat_id,
        "frame_seq": ack.frame_seq,
        "applied_tier": ack.applied_tier.as_u8(),
        "applied_tier_name": labels::delivery_tier_name(ack.applied_tier),
        "latency_us": ack.latency_us,
        "status": ack.status,
        "status_name": labels::status_name(ack.status),
        "ok": ack.status == 0
    })
}
