//! Query, target binding, capture, and heap-release FFI entry points.

use std::ffi::{c_char, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

use mio_proto::{BindTarget, LeaseMode, TargetKind};
use serde_json::{json, Value};

use super::ffi_guard;
use super::query_support::{
    capture_to_c, element_json, target_ref_bytes, window_json, workspace_json, write_json,
};
use crate::status::MioStatus;
use crate::types::{MioCaptureFrame, MioClient};

/// Binds a seat to a window, PID, or CDP endpoint.
///
/// # Safety
/// `client` must be valid, `target_ref` valid for non-`None` kinds, outputs writable.
#[no_mangle]
pub unsafe extern "C" fn mio_bind_target(
    client: *mut MioClient,
    seat_id: u32,
    target_kind: u8,
    target_ref: *const c_char,
    lease_mode: u8,
    out_resolved_tier: *mut u8,
    out_lease_id: *mut u32,
) -> MioStatus {
    ffi_guard(|| {
        if client.is_null() || out_resolved_tier.is_null() || out_lease_id.is_null() {
            return Err(MioStatus::NullPointer);
        }
        let kind = TargetKind::from_u8(target_kind).ok_or(MioStatus::InvalidArg)?;
        let lease = LeaseMode::from_u8(lease_mode).ok_or(MioStatus::InvalidArg)?;
        // SAFETY: Caller guarantees `target_ref` is valid for non-None kinds.
        let target_ref = unsafe { target_ref_bytes(kind, target_ref)? };
        // SAFETY: `client` was checked for null.
        let client = unsafe { &mut *client };
        let bound = client
            .inner
            .bind_target(BindTarget {
                seat_id,
                target_kind: kind,
                target_ref,
                lease_mode: lease,
            })
            .map_err(|err| MioStatus::from(&err))?;
        // SAFETY: Output pointers were checked for null.
        unsafe {
            *out_resolved_tier = bound.resolved_tier.as_u8();
            *out_lease_id = bound.lease_id;
        }
        Ok(())
    })
}

/// Lists workspaces as a JSON string (free with [`mio_free_string`]).
///
/// # Safety
/// `client` must be valid and `out_json` writable.
#[no_mangle]
pub unsafe extern "C" fn mio_list_workspaces_json(
    client: *mut MioClient,
    out_json: *mut *mut c_char,
) -> MioStatus {
    // SAFETY: Caller guarantees `out_json` is writable when non-null.
    unsafe {
        write_json(out_json, || {
            if client.is_null() {
                return Err(MioStatus::NullPointer);
            }
            // SAFETY: `client` was checked for null.
            let client = &mut *client;
            let workspaces = client
                .inner
                .list_workspaces()
                .map_err(|err| MioStatus::from(&err))?;
            let items: Vec<Value> = workspaces.iter().map(workspace_json).collect();
            Ok(json!({ "workspaces": items }))
        })
    }
}

/// Lists windows in a workspace as a JSON string.
///
/// # Safety
/// `client` must be valid and `out_json` writable.
#[no_mangle]
pub unsafe extern "C" fn mio_list_windows_json(
    client: *mut MioClient,
    workspace_id: u32,
    out_json: *mut *mut c_char,
) -> MioStatus {
    // SAFETY: Caller guarantees `out_json` is writable when non-null.
    unsafe {
        write_json(out_json, || {
            if client.is_null() {
                return Err(MioStatus::NullPointer);
            }
            // SAFETY: `client` was checked for null.
            let client = &mut *client;
            let windows = client
                .inner
                .list_windows(workspace_id)
                .map_err(|err| MioStatus::from(&err))?;
            let items: Vec<Value> = windows.iter().map(window_json).collect();
            Ok(json!({ "workspace_id": workspace_id, "windows": items }))
        })
    }
}

/// Inspects a window's semantic tree as a JSON string.
///
/// # Safety
/// `client` must be valid and `out_json` writable.
#[no_mangle]
pub unsafe extern "C" fn mio_inspect_window_json(
    client: *mut MioClient,
    workspace_id: u32,
    window_id: u64,
    max_depth: u8,
    max_elements: u16,
    out_json: *mut *mut c_char,
) -> MioStatus {
    // SAFETY: Caller guarantees `out_json` is writable when non-null.
    unsafe {
        write_json(out_json, || {
            if client.is_null() {
                return Err(MioStatus::NullPointer);
            }
            // SAFETY: `client` was checked for null.
            let client = &mut *client;
            let tree = client
                .inner
                .inspect_window(workspace_id, window_id, max_depth, max_elements)
                .map_err(|err| MioStatus::from(&err))?;
            let elements: Vec<Value> = tree.elements.iter().map(element_json).collect();
            Ok(json!({ "window_id": tree.window_id, "elements": elements }))
        })
    }
}

/// Captures a window or region as encoded image bytes.
///
/// # Safety
/// `client` must be valid and `out_frame` writable.
#[no_mangle]
pub unsafe extern "C" fn mio_capture_target(
    client: *mut MioClient,
    workspace_id: u32,
    window_id: u64,
    region_id: u32,
    max_width: u32,
    out_frame: *mut MioCaptureFrame,
) -> MioStatus {
    ffi_guard(|| {
        if client.is_null() || out_frame.is_null() {
            return Err(MioStatus::NullPointer);
        }
        // SAFETY: `out_frame` was checked for null.
        unsafe {
            *out_frame = MioCaptureFrame {
                width: 0,
                height: 0,
                data: ptr::null_mut(),
                data_len: 0,
            };
        }
        // SAFETY: `client` was checked for null.
        let client = unsafe { &mut *client };
        let frame = client
            .inner
            .capture_target(workspace_id, window_id, region_id, max_width)
            .map_err(|err| MioStatus::from(&err))?;
        let converted = capture_to_c(frame);
        // SAFETY: `out_frame` was checked for null.
        unsafe {
            *out_frame = converted;
        }
        Ok(())
    })
}

/// Clears an active daemon emergency stop.
///
/// # Safety
/// `client` must be a valid handle.
#[no_mangle]
pub unsafe extern "C" fn mio_resume_emergency_stop(client: *mut MioClient) -> MioStatus {
    ffi_guard(|| {
        if client.is_null() {
            return Err(MioStatus::NullPointer);
        }
        // SAFETY: `client` was checked for null.
        let client = unsafe { &mut *client };
        client
            .inner
            .resume_emergency_stop()
            .map_err(|err| MioStatus::from(&err))
    })
}

/// Frees a heap-allocated string. `NULL` is a no-op.
///
/// # Safety
/// `ptr` must be `NULL` or returned by a `mio_*_json` entry point.
#[no_mangle]
pub unsafe extern "C" fn mio_free_string(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `ptr` is non-null and originates from `CString::into_raw`.
        drop(unsafe { CString::from_raw(ptr) });
    }));
}

/// Frees heap-allocated capture bytes. `NULL` or `len == 0` is a no-op.
///
/// # Safety
/// `ptr` must be `NULL` or match allocation from [`mio_capture_target`].
#[no_mangle]
pub unsafe extern "C" fn mio_free_bytes(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let slice = std::ptr::slice_from_raw_parts_mut(ptr, len);
        // SAFETY: `ptr` and `len` reconstruct the leaked boxed byte slice.
        drop(unsafe { Box::from_raw(slice) });
    }));
}
