//! Safe conversion helpers between C ABI types and `mio-proto` types.

use std::ffi::{c_char, CStr};

use mio_proto::{
    InputOp, KeyState, Message, MouseButton, ScrollUnit, SemanticActionKind, TextCommitMode,
    TouchPhase, MAX_TEXT_COMMIT_BYTES, MAX_THEME_JSON_BYTES,
};

use crate::status::MioStatus;
use crate::types::{MioEvent, MioEventKind, MioInputOp, MioInputOpKind};

/// Converts a NUL-terminated UTF-8 C string into an owned Rust `String`.
///
/// Returns [`MioStatus::NullPointer`] for `NULL` and [`MioStatus::InvalidArg`]
/// for invalid UTF-8.
///
/// # Safety
/// If `ptr` is non-null, it must point to a valid, readable NUL-terminated C
/// string for the duration of this call.
pub unsafe fn c_str_to_string(ptr: *const c_char) -> Result<String, MioStatus> {
    if ptr.is_null() {
        return Err(MioStatus::NullPointer);
    }
    // SAFETY: The caller guarantees a valid NUL-terminated C string at `ptr`.
    let cstr = unsafe { CStr::from_ptr(ptr) };
    cstr.to_str()
        .map(ToOwned::to_owned)
        .map_err(|_| MioStatus::InvalidArg)
}

/// Converts an optional NUL-terminated UTF-8 C string into an owned `String`.
///
/// Returns an empty string for `NULL`; rejects invalid UTF-8 or values longer
/// than `MAX_THEME_JSON_BYTES` with [`MioStatus::InvalidArg`].
///
/// # Safety
/// If `ptr` is non-null, it must point to a valid, readable NUL-terminated C
/// string for the duration of this call.
pub unsafe fn opt_c_str_to_string(ptr: *const c_char) -> Result<String, MioStatus> {
    if ptr.is_null() {
        return Ok(String::new());
    }
    // SAFETY: Upheld by caller contract.
    let value = unsafe { c_str_to_string(ptr)? };
    if value.len() > MAX_THEME_JSON_BYTES {
        return Err(MioStatus::InvalidArg);
    }
    Ok(value)
}

fn finite(value: f32) -> Result<f32, MioStatus> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(MioStatus::InvalidArg)
    }
}

fn to_u16(value: u32) -> Result<u16, MioStatus> {
    u16::try_from(value).map_err(|_| MioStatus::InvalidArg)
}

/// Converts one flat C [`MioInputOp`] into a validated `mio_proto::InputOp`.
///
/// Rejects unknown `kind` tags, non-finite floats, out-of-range enum/state
/// fields, invalid UTF-8 text, and oversized text commits with
/// [`MioStatus::InvalidArg`].
///
/// # Safety
/// If `op.text` is non-null and `op.kind` uses `text` (`TextCommit` or
/// `SemanticAction`), `op.text` must point to a valid, readable NUL-terminated
/// C string for the duration of this call.
pub unsafe fn c_op_to_proto(op: &MioInputOp) -> Result<InputOp, MioStatus> {
    let kind = MioInputOpKind::from_u8(op.kind).ok_or(MioStatus::InvalidArg)?;
    match kind {
        MioInputOpKind::PointerMoveAbs => Ok(InputOp::PointerMoveAbs {
            region_id: op.region_id,
            x: finite(op.x)?,
            y: finite(op.y)?,
        }),
        MioInputOpKind::PointerMoveRel => Ok(InputOp::PointerMoveRel {
            dx: finite(op.x)?,
            dy: finite(op.y)?,
        }),
        MioInputOpKind::PointerButton => {
            let button = MouseButton::from_u16(to_u16(op.code)?).ok_or(MioStatus::InvalidArg)?;
            let state = KeyState::from_u8(op.state).ok_or(MioStatus::InvalidArg)?;
            if matches!(state, KeyState::Repeat) {
                return Err(MioStatus::InvalidArg);
            }
            Ok(InputOp::PointerButton { button, state })
        }
        MioInputOpKind::PointerScroll => {
            let unit = ScrollUnit::from_u8(op.state).ok_or(MioStatus::InvalidArg)?;
            Ok(InputOp::PointerScroll {
                dx: finite(op.x)?,
                dy: finite(op.y)?,
                unit,
            })
        }
        MioInputOpKind::TouchContact => {
            let phase = TouchPhase::from_u8(op.state).ok_or(MioStatus::InvalidArg)?;
            Ok(InputOp::TouchContact {
                contact_id: to_u16(op.code)?,
                phase,
                region_id: op.region_id,
                x: finite(op.x)?,
                y: finite(op.y)?,
                pressure: op.modifiers,
            })
        }
        MioInputOpKind::KeyEvent => {
            let state = KeyState::from_u8(op.state).ok_or(MioStatus::InvalidArg)?;
            Ok(InputOp::KeyEvent {
                usage: op.code,
                state,
                modifiers: op.modifiers,
            })
        }
        MioInputOpKind::TextCommit => {
            // SAFETY: Upheld by caller contract for `op.text`.
            let text = unsafe { c_str_to_string(op.text)? };
            if text.len() > MAX_TEXT_COMMIT_BYTES {
                return Err(MioStatus::InvalidArg);
            }
            let mode = TextCommitMode::from_u8(op.state).ok_or(MioStatus::InvalidArg)?;
            Ok(InputOp::TextCommit { text, mode })
        }
        MioInputOpKind::SemanticAction => {
            let action = SemanticActionKind::from_u8(op.state).ok_or(MioStatus::InvalidArg)?;
            let element_locator = if op.text.is_null() {
                Vec::new()
            } else {
                // SAFETY: Upheld by caller contract for `op.text`.
                unsafe { c_str_to_string(op.text)? }.into_bytes()
            };
            Ok(InputOp::SemanticAction {
                action,
                element_locator,
            })
        }
    }
}

fn empty_event(kind: MioEventKind) -> MioEvent {
    MioEvent {
        kind: kind.as_u8(),
        ..MioEvent::default()
    }
}

/// Converts a protocol [`Message`] event into a flat C [`MioEvent`].
///
/// Non-event messages (and events without a dedicated C representation) yield
/// [`MioEventKind::None`].
#[must_use]
pub fn proto_event_to_c(message: &Message) -> MioEvent {
    match message {
        Message::HumanActivity(ev) => MioEvent {
            kind: MioEventKind::HumanActivity.as_u8(),
            seat_id: 0,
            workspace_id: ev.workspace_id,
            window_id: 0,
            code: u32::from(ev.kind.as_u8()),
            x: ev.x,
            y: ev.y,
        },
        Message::SeatYield(ev) => MioEvent {
            kind: MioEventKind::SeatYield.as_u8(),
            seat_id: ev.seat_id,
            workspace_id: 0,
            window_id: 0,
            code: u32::from(ev.reason.as_u8()),
            x: 0.0,
            y: 0.0,
        },
        Message::SeatResume(ev) => MioEvent {
            kind: MioEventKind::SeatResume.as_u8(),
            seat_id: ev.seat_id,
            workspace_id: 0,
            window_id: 0,
            code: 0,
            x: 0.0,
            y: 0.0,
        },
        Message::DeliveryTierChanged(ev) => MioEvent {
            kind: MioEventKind::DeliveryTierChanged.as_u8(),
            seat_id: ev.seat_id,
            workspace_id: 0,
            window_id: ev.window_id,
            code: u32::from(ev.new_tier.as_u8()),
            x: 0.0,
            y: 0.0,
        },
        Message::PolicyBlocked(ev) => MioEvent {
            kind: MioEventKind::PolicyBlocked.as_u8(),
            seat_id: ev.seat_id,
            workspace_id: 0,
            window_id: ev.window_id,
            code: u32::from(ev.policy_reason.as_u16()),
            x: 0.0,
            y: 0.0,
        },
        Message::EmergencyStop => empty_event(MioEventKind::EmergencyStop),
        _ => empty_event(MioEventKind::None),
    }
}
