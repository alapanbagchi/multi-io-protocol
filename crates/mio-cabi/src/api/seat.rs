//! Seat and frame submission FFI entry points.

use mio_proto::{CreateSeat, InputFrame, OverlayConfig, MAX_OPS_PER_FRAME};

use super::ffi_guard;
use crate::convert::{c_op_to_proto, c_str_to_string, opt_c_str_to_string};
use crate::status::MioStatus;
use crate::types::{MioClient, MioFrameAck, MioInputOp, MioSeatConfig};

/// Creates a virtual input seat in `workspace_id`.
///
/// # Safety
/// `client` must be a valid handle, `cfg` readable (including its string
/// fields), and `out_seat_id` writable.
#[no_mangle]
pub unsafe extern "C" fn mio_create_seat(
    client: *mut MioClient,
    workspace_id: u32,
    cfg: *const MioSeatConfig,
    out_seat_id: *mut u32,
) -> MioStatus {
    ffi_guard(|| {
        if client.is_null() || cfg.is_null() || out_seat_id.is_null() {
            return Err(MioStatus::NullPointer);
        }
        // SAFETY: All pointers were checked for null.
        let client = unsafe { &mut *client };
        let cfg = unsafe { &*cfg };
        let req = CreateSeat {
            workspace_id,
            // SAFETY: `cfg.label` is readable and NUL-terminated per caller contract.
            label: unsafe { c_str_to_string(cfg.label)? },
            requested_caps: cfg.requested_caps,
            flags: cfg.flags,
            overlay: OverlayConfig {
                visible: cfg.overlay_visible,
                exclude_from_capture: cfg.exclude_from_capture,
                rgba_color: cfg.rgba_color,
                cursor_style: cfg.cursor_style,
                // SAFETY: `cfg.badge_text` is readable and NUL-terminated per contract.
                badge_text: unsafe { c_str_to_string(cfg.badge_text)? },
                // SAFETY: `cfg.theme_json` is null or a valid NUL-terminated string per contract.
                theme_json: unsafe { opt_c_str_to_string(cfg.theme_json)? },
            },
        };
        let created = client
            .inner
            .create_seat(req)
            .map_err(|err| MioStatus::from(&err))?;
        // SAFETY: `out_seat_id` was checked for null.
        unsafe {
            *out_seat_id = created.seat_id;
        }
        Ok(())
    })
}

/// Submits one atomic input frame and writes its acknowledgement.
///
/// An empty frame (`op_count == 0`) is permitted with `ops == NULL`.
///
/// # Safety
/// `client` must be a valid handle, `ops` must point to `op_count` readable
/// [`MioInputOp`] values when `op_count > 0` (with valid string pointers for
/// `TextCommit` / `SemanticAction`), and `out_ack` must be writable.
#[no_mangle]
pub unsafe extern "C" fn mio_submit_frame(
    client: *mut MioClient,
    seat_id: u32,
    frame_seq: u32,
    ops: *const MioInputOp,
    op_count: usize,
    out_ack: *mut MioFrameAck,
) -> MioStatus {
    ffi_guard(|| {
        if client.is_null() || out_ack.is_null() || (op_count > 0 && ops.is_null()) {
            return Err(MioStatus::NullPointer);
        }
        if op_count > MAX_OPS_PER_FRAME {
            return Err(MioStatus::InvalidArg);
        }
        let raw_ops = if op_count == 0 {
            &[]
        } else {
            // SAFETY: `ops` was checked for null and `op_count` is bounded.
            unsafe { std::slice::from_raw_parts(ops, op_count) }
        };
        let mut converted = Vec::with_capacity(op_count);
        for raw in raw_ops {
            // SAFETY: Caller guarantees valid string pointers inside each op.
            converted.push(unsafe { c_op_to_proto(raw)? });
        }
        let frame = InputFrame {
            seat_id,
            frame_seq,
            ops: converted,
        };
        frame.validate().map_err(|_| MioStatus::InvalidArg)?;
        // SAFETY: `client` was checked for null.
        let client = unsafe { &mut *client };
        let ack = client
            .inner
            .submit_frame(frame)
            .map_err(|err| MioStatus::from(&err))?;
        // SAFETY: `out_ack` was checked for null.
        unsafe {
            *out_ack = MioFrameAck {
                seat_id: ack.seat_id,
                frame_seq: ack.frame_seq,
                applied_tier: ack.applied_tier.as_u8(),
                latency_us: ack.latency_us,
                status: ack.status,
            };
        }
        Ok(())
    })
}

/// Destroys a previously created seat.
///
/// # Safety
/// `client` must be a valid handle from [`mio_connect`](super::mio_connect).
#[no_mangle]
pub unsafe extern "C" fn mio_destroy_seat(client: *mut MioClient, seat_id: u32) -> MioStatus {
    ffi_guard(|| {
        if client.is_null() {
            return Err(MioStatus::NullPointer);
        }
        // SAFETY: `client` was checked for null.
        let client = unsafe { &mut *client };
        client
            .inner
            .destroy_seat(seat_id)
            .map_err(|err| MioStatus::from(&err))?;
        Ok(())
    })
}
