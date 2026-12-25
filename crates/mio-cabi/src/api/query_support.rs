//! Helpers for query, target binding, and capture FFI entry points.

use std::ffi::{c_char, CString};
use std::ptr;

use mio_proto::{CaptureFrame, Rect, Region, TargetKind, UiElementInfo, WindowInfo, WorkspaceInfo};
use serde_json::{json, Value};

use super::{ffi_guard, ClientResult};
use crate::convert::c_str_to_string;
use crate::status::MioStatus;
use crate::types::MioCaptureFrame;

pub(super) unsafe fn target_ref_bytes(
    kind: TargetKind,
    target_ref: *const c_char,
) -> ClientResult<Vec<u8>> {
    if matches!(kind, TargetKind::None) {
        return Ok(Vec::new());
    }
    if target_ref.is_null() {
        return Err(MioStatus::NullPointer);
    }
    // SAFETY: Caller guarantees `target_ref` is a valid C string when non-null.
    let text = unsafe { c_str_to_string(target_ref)? };
    match kind {
        TargetKind::None => Ok(Vec::new()),
        TargetKind::WindowId => {
            let window_id =
                if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
                    u64::from_str_radix(hex, 16).map_err(|_| MioStatus::InvalidArg)?
                } else {
                    text.parse::<u64>().map_err(|_| MioStatus::InvalidArg)?
                };
            Ok(window_id.to_le_bytes().to_vec())
        }
        TargetKind::Pid => {
            let pid = text.parse::<u32>().map_err(|_| MioStatus::InvalidArg)?;
            Ok(pid.to_le_bytes().to_vec())
        }
        TargetKind::CdpEndpoint => Ok(text.into_bytes()),
    }
}

fn json_to_c_string(value: &Value) -> ClientResult<*mut c_char> {
    let text = serde_json::to_string(value).map_err(|_| MioStatus::InvalidArg)?;
    let encoded = CString::new(text).map_err(|_| MioStatus::ProtocolError)?;
    Ok(encoded.into_raw())
}

pub(super) unsafe fn write_json<F>(out_json: *mut *mut c_char, build: F) -> MioStatus
where
    F: FnOnce() -> ClientResult<Value>,
{
    ffi_guard(|| {
        if out_json.is_null() {
            return Err(MioStatus::NullPointer);
        }
        // SAFETY: `out_json` was checked for null.
        unsafe {
            *out_json = ptr::null_mut();
        }
        let value = build()?;
        let ptr = json_to_c_string(&value)?;
        // SAFETY: `out_json` was checked for null.
        unsafe {
            *out_json = ptr;
        }
        Ok(())
    })
}

fn region_json(region: &Region) -> Value {
    json!({
        "region_id": region.region_id, "x": region.x, "y": region.y,
        "width": region.width, "height": region.height,
        "scale_x_fp16": region.scale_x_fp16, "scale_y_fp16": region.scale_y_fp16,
        "refresh_mhz": region.refresh_mhz, "flags": region.flags, "name": region.name
    })
}

fn rect_json(rect: &Rect) -> Value {
    json!({ "x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height })
}

pub(super) fn workspace_json(workspace: &WorkspaceInfo) -> Value {
    json!({
        "workspace_id": workspace.workspace_id,
        "kind": workspace.kind.as_u8(),
        "capabilities": workspace.capabilities,
        "regions": workspace.regions.iter().map(region_json).collect::<Vec<_>>(),
        "capture_descriptor": workspace.capture_descriptor
    })
}

pub(super) fn window_json(window: &WindowInfo) -> Value {
    json!({
        "window_id": window.window_id,
        "pid": window.pid,
        "title": window.title,
        "app_id": window.app_id,
        "bounds": rect_json(&window.bounds),
        "resolved_tier": window.resolved_tier.as_u8(),
        "policy_flags": window.policy_flags
    })
}

pub(super) fn element_json(element: &UiElementInfo) -> Value {
    json!({
        "automation_id": element.automation_id,
        "name": element.name,
        "control_type": element.control_type,
        "bounds": rect_json(&element.bounds),
        "patterns": element.patterns,
        "depth": element.depth
    })
}

pub(super) fn capture_to_c(frame: CaptureFrame) -> MioCaptureFrame {
    let CaptureFrame {
        width,
        height,
        data: bytes,
        ..
    } = frame;
    let mut boxed = bytes.into_boxed_slice();
    let data_len = boxed.len();
    let data = if data_len == 0 {
        ptr::null_mut()
    } else {
        let raw = boxed.as_mut_ptr();
        std::mem::forget(boxed);
        raw
    };
    MioCaptureFrame {
        width,
        height,
        data,
        data_len,
    }
}
