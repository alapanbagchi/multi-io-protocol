//! Input-frame tools: pointer, scrolling, dragging, text, keyboard, and semantics.

use anyhow::{anyhow, bail, Result};
use mio_proto::{
    AnnotationKind, InputFrame, InputOp, KeyState, MouseButton, ScrollUnit, SemanticActionKind,
    TextCommitMode, MAX_OPS_PER_FRAME,
};
use serde_json::Value;

use super::{
    frame_ack_json, optional_bool, optional_f32, optional_f32_value, optional_str, optional_u32,
    optional_u32_value, required_f32, required_str, required_u32,
};
use crate::coords::{self, ResolvedPoint};
use crate::keys;
use crate::server::McpServer;

/// `mio_move_and_click`: move the pointer, optionally click, and highlight.
pub(crate) fn move_and_click(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let x = required_f32(args, "x")?;
    let y = required_f32(args, "y")?;
    let point = coords::resolve_pointer(server, args, x, y)?;
    let button = parse_button(optional_str(args, "button")?.unwrap_or("left"))?;
    let single_click = optional_bool(args, "click", true)?;
    let double_click = optional_bool(args, "double_click", false)?;
    let highlight = optional_bool(args, "highlight", false)?;
    let mut ops = vec![pointer_move(point)];
    if highlight {
        ops.push(InputOp::OverlayAnnotate {
            kind: AnnotationKind::PulseClick,
            x: point.x,
            y: point.y,
            w: 24.0,
            h: 24.0,
            ttl_ms: 400,
            text: String::new(),
        });
    }
    let clicks = if double_click {
        2
    } else if single_click {
        1
    } else {
        0
    };
    for _ in 0..clicks {
        ops.push(InputOp::PointerButton {
            button,
            state: KeyState::Down,
        });
        ops.push(InputOp::PointerButton {
            button,
            state: KeyState::Up,
        });
    }
    submit_ops(server, seat_id, ops)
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
            ops.push(pointer_move(point));
        }
        (None, None) => {}
        _ => bail!("x and y must be provided together"),
    }
    ops.push(InputOp::PointerScroll { dx, dy, unit });
    submit_ops(server, seat_id, ops)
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
    let button = parse_button(optional_str(args, "button")?.unwrap_or("left"))?;
    let steps = optional_u32(args, "steps", 6)?;
    if !(1..=32).contains(&steps) {
        bail!("steps must be between 1 and 32");
    }
    let mut ops = vec![
        pointer_move(from),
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
    submit_ops(server, seat_id, ops)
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
    submit_ops(server, seat_id, vec![InputOp::TextCommit { text, mode }])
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
    submit_ops(server, seat_id, ops)
}

/// `mio_semantic_action`: dispatch an accessibility/bridge semantic action.
pub(crate) fn semantic_action(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let action = parse_action(required_str(args, "action")?)?;
    let locator = optional_str(args, "locator")?
        .unwrap_or_default()
        .as_bytes()
        .to_vec();
    submit_ops(
        server,
        seat_id,
        vec![InputOp::SemanticAction {
            action,
            element_locator: locator,
        }],
    )
}

fn pointer_move(point: ResolvedPoint) -> InputOp {
    InputOp::PointerMoveAbs {
        region_id: point.region_id,
        x: point.x,
        y: point.y,
    }
}

fn submit_ops(server: &mut McpServer, seat_id: u32, ops: Vec<InputOp>) -> Result<Value> {
    let mut last_ack = None;
    for chunk in ops.chunks(MAX_OPS_PER_FRAME) {
        let frame = InputFrame {
            seat_id,
            frame_seq: server.next_frame_seq(seat_id),
            ops: chunk.to_vec(),
        };
        frame.validate()?;
        last_ack = Some(server.client()?.submit_frame(frame)?);
    }
    let ack = last_ack.ok_or_else(|| anyhow!("input frame contains no operations"))?;
    Ok(frame_ack_json(&ack))
}

fn parse_button(value: &str) -> Result<MouseButton> {
    match value.to_ascii_lowercase().as_str() {
        "left" => Ok(MouseButton::Left),
        "right" => Ok(MouseButton::Right),
        "middle" => Ok(MouseButton::Middle),
        other => bail!("invalid button `{other}`; expected left, right, or middle"),
    }
}

fn parse_scroll_unit(value: &str) -> Result<ScrollUnit> {
    match value.to_ascii_lowercase().as_str() {
        "lines" => Ok(ScrollUnit::Lines),
        "pixels" => Ok(ScrollUnit::Pixels),
        other => bail!("invalid scroll unit `{other}`; expected lines or pixels"),
    }
}

fn parse_action(value: &str) -> Result<SemanticActionKind> {
    match value.to_ascii_lowercase().as_str() {
        "invoke" => Ok(SemanticActionKind::Invoke),
        "focus" => Ok(SemanticActionKind::Focus),
        "scroll_into_view" => Ok(SemanticActionKind::ScrollIntoView),
        "toggle" => Ok(SemanticActionKind::Toggle),
        "select" => Ok(SemanticActionKind::Select),
        other => bail!(
            "invalid semantic action `{other}`; expected invoke, focus, scroll_into_view, toggle, or select"
        ),
    }
}
