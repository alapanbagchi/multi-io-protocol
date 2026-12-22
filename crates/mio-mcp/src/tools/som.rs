//! Set-of-Mark capture and mark action tools (#4).

use anyhow::{anyhow, bail, Result};
use mio_proto::{
    InputOp, MouseButton, Rect, SemanticActionKind, TextCommitMode, MAX_INSPECT_DEPTH,
    MAX_INSPECT_ELEMENTS, SHARED_DESKTOP_WORKSPACE_ID,
};
use serde_json::{json, Value};

use super::{
    actions, optional_bool, optional_str, optional_u16, optional_u32, optional_u64, optional_u8,
    required_u32, required_u64,
};
use crate::coords;
use crate::protocol::{tool_image_result, ToolCallResult};
use crate::server::McpServer;
use crate::som::{self, CachedMark};
use crate::verify;

/// `mio_capture_annotated`: capture a window with numbered Set-of-Mark overlays.
pub(crate) fn capture_annotated(server: &mut McpServer, args: &Value) -> Result<ToolCallResult> {
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let window_id = required_u64(args, "window_id")?;
    let max_width = optional_u32(args, "max_width", 1280)?;
    let max_depth = optional_u8(args, "max_depth", MAX_INSPECT_DEPTH)?;
    let max_elements = optional_u16(args, "max_elements", MAX_INSPECT_ELEMENTS)?;
    let (meta, png) = annotate_capture(
        server,
        workspace_id,
        window_id,
        max_width,
        max_depth,
        max_elements,
    )?;
    Ok(tool_image_result(meta, &png, "image/png".to_owned()))
}

pub(crate) fn annotate_capture(
    server: &mut McpServer,
    workspace_id: u32,
    window_id: u64,
    max_width: u32,
    max_depth: u8,
    max_elements: u16,
) -> Result<(Value, Vec<u8>)> {
    let (frame, windows) = {
        let client = server.client()?;
        let frame = client.capture_target(workspace_id, window_id, 0, max_width)?;
        let windows = client.list_windows(workspace_id)?;
        (frame, windows)
    };
    let window = windows
        .iter()
        .find(|window| window.window_id == window_id)
        .ok_or_else(|| anyhow!("window {window_id} was not found in workspace {workspace_id}"))?;
    let bounds = coords::window_bounds(window);
    let tree = server
        .client()?
        .inspect_window(workspace_id, window_id, max_depth, max_elements)?;
    let (annotated, marks) =
        som::annotate_window_png(&frame.data, &bounds, &tree.elements, window_id)?;
    let (scale_x, scale_y) =
        coords::capture_scales(bounds.width, bounds.height, frame.width, frame.height);
    let legend: Vec<Value> = marks
        .iter()
        .map(|mark| mark_json(window_id, mark))
        .collect();
    let meta = json!({
        "workspace_id": workspace_id,
        "window_id": window_id,
        "width": frame.width,
        "height": frame.height,
        "scale_x": scale_x,
        "scale_y": scale_y,
        "mark_count": marks.len(),
        "marks": legend
    });
    server.cache_marks(window_id, marks);
    Ok((meta, annotated))
}

/// `mio_act_mark`: act on a cached Set-of-Mark element by `mark_id`.
pub(crate) fn act_mark(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let mark_id = required_u32(args, "mark_id")?;
    let window_id = match optional_u64(args, "window_id")? {
        Some(id) if id != 0 => id,
        _ => server
            .last_marked_window()
            .ok_or_else(|| anyhow!("no window_id given and no marked window cached"))?,
    };
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let action = optional_str(args, "action")?.unwrap_or("click");
    let highlight = optional_bool(args, "highlight", true)?;
    let replace = optional_bool(args, "replace", false)?;
    let mark = server
        .marks(window_id)
        .and_then(|marks| marks.iter().find(|mark| mark.mark_id == mark_id).cloned())
        .ok_or_else(|| {
            anyhow!("mark_id {mark_id} was not found for window {window_id}; recapture first")
        })?;
    let before = verify::before_for(server, args, workspace_id, window_id)?;
    let point = actions::resolve_desktop_point(server, workspace_id, mark.center_x, mark.center_y)?;
    let mut ops = vec![actions::pointer_move(point)];
    if highlight {
        ops.push(actions::pulse_op(point, 400));
    }
    match action.to_ascii_lowercase().as_str() {
        "click" => actions::push_clicks(&mut ops, MouseButton::Left, 1),
        "double_click" => actions::push_clicks(&mut ops, MouseButton::Left, 2),
        "right_click" => actions::push_clicks(&mut ops, MouseButton::Right, 1),
        "click_and_type" => {
            actions::push_clicks(&mut ops, MouseButton::Left, 1);
            let text = optional_str(args, "text")?
                .ok_or_else(|| anyhow!("action click_and_type requires `text`"))?;
            push_text_commit(&mut ops, text, replace);
        }
        "focus" => ops.push(InputOp::SemanticAction {
            action: SemanticActionKind::Focus,
            element_locator: locator_bytes(&mark),
        }),
        "invoke" => ops.push(InputOp::SemanticAction {
            action: SemanticActionKind::Invoke,
            element_locator: locator_bytes(&mark),
        }),
        other => bail!(
            "invalid action `{other}`; expected click, double_click, right_click, click_and_type, focus, or invoke"
        ),
    }
    let mut result = actions::submit_ops(server, seat_id, ops)?;
    insert_fields(
        &mut result,
        json!({ "mark_id": mark.mark_id, "window_id": window_id }),
    );
    verify::attach(server, before, result)
}

fn mark_json(window_id: u64, mark: &CachedMark) -> Value {
    json!({
        "mark_id": mark.mark_id,
        "window_id": window_id,
        "name": mark.name,
        "automation_id": mark.automation_id,
        "control_type": mark.control_type,
        "center_x": mark.center_x,
        "center_y": mark.center_y,
        "bounds": rect_json(&mark.bounds)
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

fn locator_bytes(mark: &CachedMark) -> Vec<u8> {
    if !mark.automation_id.is_empty() {
        mark.automation_id.as_bytes().to_vec()
    } else {
        mark.name.as_bytes().to_vec()
    }
}

fn push_text_commit(ops: &mut Vec<InputOp>, text: &str, replace: bool) {
    let mode = if replace {
        TextCommitMode::ReplaceValue
    } else {
        TextCommitMode::Append
    };
    ops.push(InputOp::TextCommit {
        text: text.to_owned(),
        mode,
    });
}

fn insert_fields(result: &mut Value, fields: Value) {
    if let (Some(object), Some(fields)) = (result.as_object_mut(), fields.as_object()) {
        for (key, value) in fields {
            object.insert(key.clone(), value.clone());
        }
    }
}
