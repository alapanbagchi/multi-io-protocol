//! Live semantic locators, teleport click, and form fill tools (#5).

use anyhow::{anyhow, bail, Result};
use mio_proto::{
    MouseButton, SemanticActionKind, TextCommitMode, UiElementInfo, MAX_INSPECT_DEPTH,
    MAX_INSPECT_ELEMENTS, MAX_TEXT_COMMIT_BYTES, SHARED_DESKTOP_WORKSPACE_ID, UI_PATTERN_INVOKE,
};
use serde_json::{json, Value};

use super::actions;
use super::input::split_text_chunks;
use super::{optional_bool, optional_str, optional_u32, required_str, required_u32, required_u64};
use crate::server::McpServer;
use crate::verify;

/// Resolves `id:`, `name:`, `role:`/`role:#index`, or substring locators.
#[must_use]
pub fn find_element<'a>(elements: &'a [UiElementInfo], locator: &str) -> Option<&'a UiElementInfo> {
    let locator = locator.trim();
    if locator.is_empty() {
        return None;
    }
    if let Some(rest) = locator.strip_prefix("id:") {
        return find_by(elements, rest, |element| &element.automation_id);
    }
    if let Some(rest) = locator.strip_prefix("name:") {
        return find_by(elements, rest, |element| &element.name);
    }
    if let Some(rest) = locator.strip_prefix("role:") {
        if let Some((role, index)) = rest.rsplit_once('#') {
            let index: usize = index.parse().ok()?;
            return elements
                .iter()
                .filter(|element| element.control_type.eq_ignore_ascii_case(role))
                .nth(index);
        }
        return elements
            .iter()
            .find(|element| element.control_type.eq_ignore_ascii_case(rest));
    }
    let needle = locator.to_lowercase();
    elements.iter().find(|element| {
        element.name.to_lowercase().contains(&needle)
            || element.automation_id.to_lowercase().contains(&needle)
    })
}

fn find_by<'a>(
    elements: &'a [UiElementInfo],
    needle: &str,
    field: impl Fn(&UiElementInfo) -> &str,
) -> Option<&'a UiElementInfo> {
    if needle.is_empty() {
        return None;
    }
    elements
        .iter()
        .find(|element| field(element).eq_ignore_ascii_case(needle))
        .or_else(|| {
            let needle = needle.to_lowercase();
            elements
                .iter()
                .find(|element| field(element).to_lowercase().contains(&needle))
        })
}

/// `mio_click_element`: inspect fresh UI, teleport to element, click or invoke.
pub(crate) fn click_element(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let window_id = required_u64(args, "window_id")?;
    let locator = required_str(args, "locator")?;
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let button = actions::parse_button(optional_str(args, "button")?.unwrap_or("left"))?;
    let double_click = optional_bool(args, "double_click", false)?;
    let prefer_invoke = optional_bool(args, "prefer_invoke", false)?;
    let highlight = optional_bool(args, "highlight", true)?;
    let tree = server.client()?.inspect_window(
        workspace_id,
        window_id,
        MAX_INSPECT_DEPTH,
        MAX_INSPECT_ELEMENTS,
    )?;
    let element = find_element(&tree.elements, locator).ok_or_else(|| {
        anyhow!("locator `{locator}` did not match any element in window {window_id}")
    })?;
    let (cx, cy) = actions::center_of(&element.bounds);
    let before = verify::before_for(server, args, workspace_id, window_id)?;
    let point = actions::resolve_desktop_point(server, workspace_id, cx, cy)?;
    let mut ops = vec![actions::pointer_move(point)];
    if highlight {
        ops.push(actions::pulse_op(point, 400));
    }
    if prefer_invoke && element.patterns & UI_PATTERN_INVOKE != 0 {
        ops.push(mio_proto::InputOp::SemanticAction {
            action: SemanticActionKind::Invoke,
            element_locator: actions::element_locator_bytes(element),
        });
    } else {
        let clicks = if double_click { 2 } else { 1 };
        actions::push_clicks(&mut ops, button, clicks);
    }
    let mut result = actions::submit_ops(server, seat_id, ops)?;
    if let Some(object) = result.as_object_mut() {
        object.insert("element".to_owned(), actions::element_json(element, cx, cy));
    }
    verify::attach(server, before, result)
}

/// `mio_fill_form`: inspect once, then teleport/click/type each field in order.
pub(crate) fn fill_form(server: &mut McpServer, args: &Value) -> Result<Value> {
    let seat_id = required_u32(args, "seat_id")?;
    let window_id = required_u64(args, "window_id")?;
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let fields = args
        .get("fields")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("argument `fields` must be an array"))?;
    if fields.is_empty() {
        bail!("`fields` must contain at least one field");
    }
    if fields.len() > 32 {
        bail!("`fields` supports at most 32 entries");
    }
    let tree = server.client()?.inspect_window(
        workspace_id,
        window_id,
        MAX_INSPECT_DEPTH,
        MAX_INSPECT_ELEMENTS,
    )?;
    let before = verify::before_for(server, args, workspace_id, window_id)?;
    let mut results = Vec::new();
    for (index, field) in fields.iter().enumerate() {
        let locator = field
            .get("locator")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("fields[{index}].locator must be a string"))?;
        let value = field
            .get("value")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("fields[{index}].value must be a string"))?;
        let replace = field
            .get("replace")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let element = find_element(&tree.elements, locator).ok_or_else(|| {
            anyhow!("field {index} locator `{locator}` matched no element in window {window_id}")
        })?;
        let (cx, cy) = actions::center_of(&element.bounds);
        let point = actions::resolve_desktop_point(server, workspace_id, cx, cy)?;
        let mut ops = vec![actions::pointer_move(point)];
        actions::push_clicks(&mut ops, MouseButton::Left, 1);
        for (chunk_index, chunk) in split_text_chunks(value, MAX_TEXT_COMMIT_BYTES)
            .into_iter()
            .enumerate()
        {
            let mode = if chunk_index == 0 && replace {
                TextCommitMode::ReplaceValue
            } else {
                TextCommitMode::Append
            };
            ops.push(mio_proto::InputOp::TextCommit {
                text: chunk.to_owned(),
                mode,
            });
        }
        let ack = actions::submit_ops(server, seat_id, ops)?;
        results.push(json!({
            "index": index,
            "locator": locator,
            "element": actions::element_json(element, cx, cy),
            "ack": ack
        }));
    }
    let submit = match optional_str(args, "submit_locator")? {
        Some(locator) => Some(submit_action(
            server,
            seat_id,
            workspace_id,
            window_id,
            &tree.elements,
            locator,
        )?),
        None => None,
    };
    let result = json!({
        "seat_id": seat_id,
        "window_id": window_id,
        "fields": results,
        "submit": submit
    });
    verify::attach(server, before, result)
}

fn submit_action(
    server: &mut McpServer,
    seat_id: u32,
    workspace_id: u32,
    window_id: u64,
    elements: &[UiElementInfo],
    locator: &str,
) -> Result<Value> {
    let element = find_element(elements, locator).ok_or_else(|| {
        anyhow!("submit_locator `{locator}` matched no element in window {window_id}")
    })?;
    let (cx, cy) = actions::center_of(&element.bounds);
    let point = actions::resolve_desktop_point(server, workspace_id, cx, cy)?;
    let mut ops = vec![actions::pointer_move(point)];
    if element.patterns & UI_PATTERN_INVOKE != 0 {
        ops.push(mio_proto::InputOp::SemanticAction {
            action: SemanticActionKind::Invoke,
            element_locator: actions::element_locator_bytes(element),
        });
    } else {
        actions::push_clicks(&mut ops, MouseButton::Left, 1);
    }
    let ack = actions::submit_ops(server, seat_id, ops)?;
    Ok(json!({ "locator": locator, "element": actions::element_json(element, cx, cy), "ack": ack }))
}
