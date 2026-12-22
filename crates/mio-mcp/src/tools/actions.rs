//! Shared input-frame builders for pointer, click, text, and semantic ops.

use anyhow::{anyhow, bail, Result};
use mio_proto::{
    AnnotationKind, FrameAck, InputFrame, InputOp, KeyState, MouseButton, Rect, SemanticActionKind,
    UiElementInfo, MAX_OPS_PER_FRAME,
};
use serde_json::{json, Value};

use super::frame_ack_json;
use crate::coords::{self, ResolvedPoint};
use crate::server::McpServer;

pub(crate) fn pointer_move(point: ResolvedPoint) -> InputOp {
    InputOp::PointerMoveAbs {
        region_id: point.region_id,
        x: point.x,
        y: point.y,
    }
}

pub(crate) fn pulse_op(point: ResolvedPoint, ttl_ms: u32) -> InputOp {
    InputOp::OverlayAnnotate {
        kind: AnnotationKind::PulseClick,
        x: point.x,
        y: point.y,
        w: 24.0,
        h: 24.0,
        ttl_ms,
        text: String::new(),
    }
}

pub(crate) fn push_clicks(ops: &mut Vec<InputOp>, button: MouseButton, count: u32) {
    for _ in 0..count {
        ops.push(InputOp::PointerButton {
            button,
            state: KeyState::Down,
        });
        ops.push(InputOp::PointerButton {
            button,
            state: KeyState::Up,
        });
    }
}

pub(crate) fn submit_ops(server: &mut McpServer, seat_id: u32, ops: Vec<InputOp>) -> Result<Value> {
    let mut last_ack: Option<FrameAck> = None;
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

pub(crate) fn parse_button(value: &str) -> Result<MouseButton> {
    match value.to_ascii_lowercase().as_str() {
        "left" => Ok(MouseButton::Left),
        "right" => Ok(MouseButton::Right),
        "middle" => Ok(MouseButton::Middle),
        other => bail!("invalid button `{other}`; expected left, right, or middle"),
    }
}

pub(crate) fn parse_action(value: &str) -> Result<SemanticActionKind> {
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

pub(crate) fn resolve_desktop_point(
    server: &mut McpServer,
    workspace_id: u32,
    x: f32,
    y: f32,
) -> Result<ResolvedPoint> {
    let workspaces = server.client()?.list_workspaces()?;
    let regions = coords::workspace_regions(&workspaces, workspace_id);
    if regions.is_empty() {
        bail!("workspace {workspace_id} has no regions");
    }
    coords::desktop_to_region(regions, x, y)
}

pub(crate) fn center_of(rect: &Rect) -> (f32, f32) {
    let (w, h) = (rect.width as f32, rect.height as f32);
    (rect.x as f32 + w / 2.0, rect.y as f32 + h / 2.0)
}

pub(crate) fn element_locator_bytes(element: &UiElementInfo) -> Vec<u8> {
    let text = if element.automation_id.is_empty() {
        &element.name
    } else {
        &element.automation_id
    };
    text.as_bytes().to_vec()
}

pub(crate) fn element_json(element: &UiElementInfo, cx: f32, cy: f32) -> Value {
    json!({
        "automation_id": element.automation_id,
        "name": element.name,
        "control_type": element.control_type,
        "patterns": element.patterns,
        "center_x": cx,
        "center_y": cy,
        "bounds": {
            "x": element.bounds.x,
            "y": element.bounds.y,
            "width": element.bounds.width,
            "height": element.bounds.height
        }
    })
}
