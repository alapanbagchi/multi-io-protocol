//! Input-frame tools: pointer, scrolling, dragging, text, keyboard, and semantics.

use anyhow::{bail, Result};
use mio_proto::{InputOp, KeyState, ScrollUnit, TextCommitMode, MAX_TEXT_COMMIT_BYTES};
use serde_json::{json, Value};

use super::actions;
use super::{
    optional_bool, optional_f32, optional_f32_value, optional_str, optional_u32,
    optional_u32_value, required_f32, required_str, required_u32,
};
use crate::coords;
use crate::keys;
use crate::server::McpServer;
use crate::verify;

const MAX_BLOCK_BYTES: usize = 64 * 1024;

/// `mio_move_and_click`: move the pointer, optionally click, and highlight.
pub(crate) fn move_and_click(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let x = required_f32(args, "x")?;
    let y = required_f32(args, "y")?;
    let point = coords::resolve_pointer(server, args, x, y)?;
    let button = actions::parse_button(optional_str(args, "button")?.unwrap_or("left"))?;
    let single_click = optional_bool(args, "click", true)?;
    let double_click = optional_bool(args, "double_click", false)?;
    let highlight = optional_bool(args, "highlight", false)?;
    let mut ops = vec![actions::pointer_move(point)];
    if highlight {
        ops.push(actions::pulse_op(point, 400));
    }
    let clicks = if double_click {
        2
    } else if single_click {
        1
    } else {
        0
    };
    actions::push_clicks(&mut ops, button, clicks);
    let before = verify::before_if_requested(server, args)?;
    let result = actions::submit_ops(server, seat_id, ops)?;
    verify::attach(server, before, result)
}

/// `mio_scroll`: optionally move the pointer, then scroll lines or pixels.
pub(crate) fn scroll(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let dx = optional_f32(args, "dx", 0.0)?;
    let dy = optional_f32(args, "dy", 0.0)?;
    let unit = parse_scroll_unit(optional_str(args, "unit")?.unwrap_or("lines"))?;
    let mut ops = Vec::new();
    match (
        optional_f32_value(args, "x")?,
        optional_f32_value(args, "y")?,
    ) {
        (Some(x), Some(y)) => {
            let point = coords::resolve_pointer(server, args, x, y)?;
            ops.push(actions::pointer_move(point));
        }
        (None, None) => {}
        _ => bail!("x and y must be provided together"),
    }
    ops.push(InputOp::PointerScroll { dx, dy, unit });
    actions::submit_ops(server, seat_id, ops)
}

/// `mio_drag`: press a button at `from`, interpolate to `to`, then release.
pub(crate) fn drag(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let from_x = required_f32(args, "from_x")?;
    let from_y = required_f32(args, "from_y")?;
    let to_x = required_f32(args, "to_x")?;
    let to_y = required_f32(args, "to_y")?;
    let from = coords::resolve_pointer(server, args, from_x, from_y)?;
    let to = coords::resolve_pointer(server, args, to_x, to_y)?;
    let button = actions::parse_button(optional_str(args, "button")?.unwrap_or("left"))?;
    let steps = optional_u32(args, "steps", 6)?;
    if !(1..=32).contains(&steps) {
        bail!("steps must be between 1 and 32");
    }
    let mut ops = vec![
        actions::pointer_move(from),
        InputOp::PointerButton {
            button,
            state: KeyState::Down,
        },
    ];
    for step in 1..=steps {
        let t = step as f32 / steps as f32;
        ops.push(InputOp::PointerMoveAbs {
            region_id: to.region_id,
            x: from.x + (to.x - from.x) * t,
            y: from.y + (to.y - from.y) * t,
        });
    }
    ops.push(InputOp::PointerButton {
        button,
        state: KeyState::Up,
    });
    actions::submit_ops(server, seat_id, ops)
}

/// `mio_type_text`: commit UTF-8 text with append or replace semantics.
pub(crate) fn type_text(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let text = required_str(args, "text")?.to_owned();
    let replace = optional_bool(args, "replace", false)?;
    let mode = if replace {
        TextCommitMode::ReplaceValue
    } else {
        TextCommitMode::Append
    };
    let before = verify::before_if_requested(server, args)?;
    let result = actions::submit_ops(server, seat_id, vec![InputOp::TextCommit { text, mode }])?;
    verify::attach(server, before, result)
}

/// `mio_press_key`: send a HID key down and up in one atomic frame.
pub(crate) fn press_key(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let key = optional_str(args, "key")?;
    let hid_usage = optional_u32_value(args, "hid_usage")?;
    let explicit = keys::parse_modifiers_value(args.get("modifiers"))?;
    let spec = keys::resolve_key(key, hid_usage, explicit)?;
    let ops = vec![
        InputOp::KeyEvent {
            usage: spec.usage,
            state: KeyState::Down,
            modifiers: spec.modifiers,
        },
        InputOp::KeyEvent {
            usage: spec.usage,
            state: KeyState::Up,
            modifiers: spec.modifiers,
        },
    ];
    let before = verify::before_if_requested(server, args)?;
    let result = actions::submit_ops(server, seat_id, ops)?;
    verify::attach(server, before, result)
}

/// `mio_semantic_action`: dispatch an accessibility/bridge semantic action.
pub(crate) fn semantic_action(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let action = actions::parse_action(required_str(args, "action")?)?;
    let locator = optional_str(args, "locator")?
        .unwrap_or_default()
        .as_bytes()
        .to_vec();
    let before = verify::before_if_requested(server, args)?;
    let result = actions::submit_ops(
        server,
        seat_id,
        vec![InputOp::SemanticAction {
            action,
            element_locator: locator,
        }],
    )?;
    verify::attach(server, before, result)
}

/// `mio_insert_block`: commit up to 64 KiB of text in <=4096-byte chunks.
pub(crate) fn insert_block(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let text = required_str(args, "text")?.to_owned();
    if text.len() > MAX_BLOCK_BYTES {
        bail!("text exceeds {MAX_BLOCK_BYTES} bytes");
    }
    let replace = optional_bool(args, "replace", false)?;
    let chunks = split_text_chunks(&text, MAX_TEXT_COMMIT_BYTES);
    let mut ops = Vec::with_capacity(chunks.len());
    for (index, chunk) in chunks.iter().enumerate() {
        let mode = if index == 0 && replace {
            TextCommitMode::ReplaceValue
        } else {
            TextCommitMode::Append
        };
        ops.push(InputOp::TextCommit {
            text: (*chunk).to_owned(),
            mode,
        });
    }
    let mut result = actions::submit_ops(server, seat_id, ops)?;
    if let Some(object) = result.as_object_mut() {
        object.insert("chunks".to_owned(), json!(chunks.len()));
        object.insert("byte_len".to_owned(), json!(text.len()));
    }
    Ok(result)
}

/// Splits text on UTF-8 char boundaries into chunks no larger than `max_bytes`.
#[must_use]
pub fn split_text_chunks(text: &str, max_bytes: usize) -> Vec<&str> {
    if text.is_empty() {
        return vec![text];
    }
    let max_bytes = max_bytes.max(1);
    let mut chunks = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut end = rest.len().min(max_bytes);
        while end > 0 && !rest.is_char_boundary(end) {
            end -= 1;
        }
        if end == 0 {
            end = rest.chars().next().map_or(0, char::len_utf8);
        }
        chunks.push(&rest[..end]);
        rest = &rest[end..];
    }
    chunks
}

fn parse_scroll_unit(value: &str) -> Result<ScrollUnit> {
    match value.to_ascii_lowercase().as_str() {
        "lines" => Ok(ScrollUnit::Lines),
        "pixels" => Ok(ScrollUnit::Pixels),
        other => bail!("invalid scroll unit `{other}`; expected lines or pixels"),
    }
}
