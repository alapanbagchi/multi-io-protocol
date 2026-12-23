//! Atomic multi-step batch runner (#1).

use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use mio_client::ClientError;
use mio_proto::{ErrorCode, MAX_INSPECT_DEPTH, MAX_INSPECT_ELEMENTS, SHARED_DESKTOP_WORKSPACE_ID};
use serde_json::{json, Value};

use super::{
    input, optional_bool, optional_u32, optional_u64, required_u32, semantic_ops, som, wait,
};
use crate::protocol::{tool_image_result, tool_json_result, ToolCallResult};
use crate::server::McpServer;
use crate::verify;

const MAX_BATCH_STEPS: usize = 32;

/// `mio_run_batch`: run an ordered list of input/semantic steps in one call.
pub(crate) fn run_batch(server: &mut McpServer, args: &Value) -> Result<ToolCallResult> {
    let seat_id = required_u32(args, "seat_id")?;
    let window_id = optional_u64(args, "window_id")?;
    let workspace_id = optional_u32(args, "workspace_id", SHARED_DESKTOP_WORKSPACE_ID)?;
    let steps = args
        .get("steps")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("argument `steps` must be an array"))?;
    if steps.is_empty() {
        bail!("`steps` must contain at least one step");
    }
    if steps.len() > MAX_BATCH_STEPS {
        bail!("`steps` supports at most {MAX_BATCH_STEPS} entries");
    }
    let stop_on_error = optional_bool(args, "stop_on_error", true)?;
    let capture_after = optional_bool(args, "capture_after", false)?;
    let annotated_after = optional_bool(args, "annotated_after", false)?;
    let before = verify::before_for(server, args, workspace_id, window_id.unwrap_or(0))?;
    let mut results = Vec::new();
    let mut stopped_reason = "completed".to_owned();
    for (index, step) in steps.iter().enumerate() {
        let object = step
            .as_object()
            .ok_or_else(|| anyhow!("steps[{index}] must be an object"))?;
        let op = object
            .get("op")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("steps[{index}].op must be a string"))?
            .to_ascii_lowercase();
        let mut step_args = Value::Object(object.clone());
        inject(&mut step_args, "seat_id", json!(seat_id));
        inject(&mut step_args, "workspace_id", json!(workspace_id));
        if let Some(window_id) = window_id {
            inject(&mut step_args, "window_id", json!(window_id));
        }
        let outcome = dispatch_op(server, &op, &step_args);
        match outcome {
            Ok(value) => {
                let ok = value.get("ok").and_then(Value::as_bool).unwrap_or(true);
                let status = value
                    .get("status_name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                results.push(json!({
                    "index": index,
                    "op": op,
                    "ok": ok,
                    "result": value
                }));
                if !ok && (status == "seat_yielded" || status == "policy_blocked") {
                    stopped_reason = status;
                    break;
                }
            }
            Err(error) => {
                let stop = daemon_stop_reason(&error);
                results.push(json!({
                    "index": index,
                    "op": op,
                    "ok": false,
                    "error": error.to_string()
                }));
                if let Some(reason) = stop {
                    stopped_reason = reason.to_owned();
                    break;
                }
                if stop_on_error {
                    stopped_reason = "error".to_owned();
                    break;
                }
            }
        }
    }
    let summary = json!({
        "completed_steps": results.len(),
        "total_steps": steps.len(),
        "stopped_reason": stopped_reason,
        "results": results
    });
    let summary = verify::attach(server, before, summary)?;
    if !capture_after && !annotated_after {
        return Ok(tool_json_result(summary));
    }
    let window_id = window_id
        .filter(|id| *id != 0)
        .ok_or_else(|| anyhow!("capture_after/annotated_after requires a non-zero window_id"))?;
    if annotated_after {
        let (mut meta, png) = som::annotate_capture(
            server,
            workspace_id,
            window_id,
            1280,
            MAX_INSPECT_DEPTH,
            MAX_INSPECT_ELEMENTS,
        )?;
        merge(&mut meta, &summary);
        return Ok(tool_image_result(meta, &png, "image/png".to_owned()));
    }
    let frame = server
        .client()?
        .capture_target(workspace_id, window_id, 0, 1280)?;
    let mut meta = json!({
        "workspace_id": workspace_id,
        "window_id": window_id,
        "width": frame.width,
        "height": frame.height,
        "mime_type": frame.mime_type
    });
    merge(&mut meta, &summary);
    Ok(tool_image_result(meta, &frame.data, frame.mime_type))
}

fn dispatch_op(server: &mut McpServer, op: &str, args: &Value) -> Result<Value> {
    match op.strip_prefix("mio_").unwrap_or(op) {
        "move_and_click" => input::move_and_click(server, args),
        "click_element" => semantic_ops::click_element(server, args),
        "act_mark" => som::act_mark(server, args),
        "type_text" => input::type_text(server, args),
        "insert_block" => input::insert_block(server, args),
        "press_key" => input::press_key(server, args),
        "scroll" => input::scroll(server, args),
        "drag" => input::drag(server, args),
        "semantic_action" => input::semantic_action(server, args),
        "wait_ms" => wait_ms(args),
        "wait_for_ui" => wait::wait_for_ui(server, args),
        other => Err(anyhow!("unsupported batch op `{other}`")),
    }
}

fn wait_ms(args: &Value) -> Result<Value> {
    let ms = if args.get("ms").is_some_and(|value| !value.is_null()) {
        optional_u32(args, "ms", 0)?
    } else {
        optional_u32(args, "duration_ms", 100)?
    };
    let ms = ms.min(30_000);
    std::thread::sleep(Duration::from_millis(u64::from(ms)));
    Ok(json!({ "waited_ms": ms }))
}

fn inject(args: &mut Value, key: &str, value: Value) {
    if let Some(object) = args.as_object_mut() {
        if !object.contains_key(key) || object.get(key).is_some_and(Value::is_null) {
            object.insert(key.to_owned(), value);
        }
    }
}

fn merge(meta: &mut Value, summary: &Value) {
    if let (Some(object), Some(summary)) = (meta.as_object_mut(), summary.as_object()) {
        for (key, value) in summary {
            object.insert(key.clone(), value.clone());
        }
    }
}

fn daemon_stop_reason(error: &anyhow::Error) -> Option<&'static str> {
    for cause in error.chain() {
        if let Some(ClientError::DaemonError(code, _)) = cause.downcast_ref::<ClientError>() {
            return match code {
                ErrorCode::SeatYielded => Some("seat_yielded"),
                ErrorCode::PolicyBlocked => Some("policy_blocked"),
                _ => None,
            };
        }
    }
    None
}
