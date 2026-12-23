//! Input operation payload tags and per-operation codecs.

use crate::codec::reader::ByteReader;
use crate::codec::writer::ByteWriter;
use crate::error::ProtoError;
use crate::input::{
    AnnotationKind, InputOp, KeyState, MouseButton, ScrollUnit, SemanticActionKind, TextCommitMode,
    TouchPhase,
};
use crate::types::invalid_enum;

const OP_TAG_POINTER_MOVE_ABS: u8 = 0x01;
const OP_TAG_POINTER_MOVE_REL: u8 = 0x02;
const OP_TAG_POINTER_BUTTON: u8 = 0x03;
const OP_TAG_POINTER_SCROLL: u8 = 0x04;
const OP_TAG_TOUCH_CONTACT: u8 = 0x05;
const OP_TAG_KEY_EVENT: u8 = 0x06;
const OP_TAG_TEXT_COMMIT: u8 = 0x07;
const OP_TAG_SEMANTIC_ACTION: u8 = 0x08;
const OP_TAG_OVERLAY_ANNOTATE: u8 = 0x09;

pub(crate) fn encode_op(w: &mut ByteWriter, op: &InputOp) -> Result<(), ProtoError> {
    match op {
        InputOp::PointerMoveAbs { region_id, x, y } => {
            w.write_u8(OP_TAG_POINTER_MOVE_ABS);
            w.write_u32(*region_id);
            w.write_f32(*x)?;
            w.write_f32(*y)
        }
        InputOp::PointerMoveRel { dx, dy } => {
            w.write_u8(OP_TAG_POINTER_MOVE_REL);
            w.write_f32(*dx)?;
            w.write_f32(*dy)
        }
        InputOp::PointerButton { button, state } => {
            w.write_u8(OP_TAG_POINTER_BUTTON);
            w.write_u16(button.as_u16());
            w.write_u8(state.as_u8());
            Ok(())
        }
        InputOp::PointerScroll { dx, dy, unit } => {
            w.write_u8(OP_TAG_POINTER_SCROLL);
            w.write_f32(*dx)?;
            w.write_f32(*dy)?;
            w.write_u8(unit.as_u8());
            Ok(())
        }
        InputOp::TouchContact {
            contact_id,
            phase,
            region_id,
            x,
            y,
            pressure,
        } => {
            w.write_u8(OP_TAG_TOUCH_CONTACT);
            w.write_u16(*contact_id);
            w.write_u8(phase.as_u8());
            w.write_u32(*region_id);
            w.write_f32(*x)?;
            w.write_f32(*y)?;
            w.write_u16(*pressure);
            Ok(())
        }
        InputOp::KeyEvent {
            usage,
            state,
            modifiers,
        } => {
            w.write_u8(OP_TAG_KEY_EVENT);
            w.write_u32(*usage);
            w.write_u8(state.as_u8());
            w.write_u16(*modifiers);
            Ok(())
        }
        InputOp::TextCommit { text, mode } => {
            w.write_u8(OP_TAG_TEXT_COMMIT);
            w.write_string(text)?;
            w.write_u8(mode.as_u8());
            Ok(())
        }
        InputOp::SemanticAction {
            action,
            element_locator,
        } => {
            w.write_u8(OP_TAG_SEMANTIC_ACTION);
            w.write_u8(action.as_u8());
            w.write_bytes(element_locator)
        }
        InputOp::OverlayAnnotate {
            kind,
            x,
            y,
            w: width,
            h,
            ttl_ms,
            text,
        } => {
            w.write_u8(OP_TAG_OVERLAY_ANNOTATE);
            w.write_u8(kind.as_u8());
            w.write_f32(*x)?;
            w.write_f32(*y)?;
            w.write_f32(*width)?;
            w.write_f32(*h)?;
            w.write_u32(*ttl_ms);
            w.write_string(text)
        }
    }
}

pub(crate) fn decode_op(r: &mut ByteReader<'_>) -> Result<InputOp, ProtoError> {
    let tag = r.read_u8()?;
    match tag {
        OP_TAG_POINTER_MOVE_ABS => Ok(InputOp::PointerMoveAbs {
            region_id: r.read_u32()?,
            x: r.read_f32()?,
            y: r.read_f32()?,
        }),
        OP_TAG_POINTER_MOVE_REL => Ok(InputOp::PointerMoveRel {
            dx: r.read_f32()?,
            dy: r.read_f32()?,
        }),
        OP_TAG_POINTER_BUTTON => {
            let raw_button = r.read_u16()?;
            let button = MouseButton::from_u16(raw_button)
                .ok_or_else(|| invalid_enum("mouse_button", raw_button))?;
            let raw_state = r.read_u8()?;
            let state =
                KeyState::from_u8(raw_state).ok_or_else(|| invalid_enum("key_state", raw_state))?;
            if matches!(state, KeyState::Repeat) {
                return Err(invalid_enum("pointer_button_state", raw_state));
            }
            Ok(InputOp::PointerButton { button, state })
        }
        OP_TAG_POINTER_SCROLL => {
            let dx = r.read_f32()?;
            let dy = r.read_f32()?;
            let raw_unit = r.read_u8()?;
            let unit = ScrollUnit::from_u8(raw_unit)
                .ok_or_else(|| invalid_enum("scroll_unit", raw_unit))?;
            Ok(InputOp::PointerScroll { dx, dy, unit })
        }
        OP_TAG_TOUCH_CONTACT => {
            let contact_id = r.read_u16()?;
            let raw_phase = r.read_u8()?;
            let phase = TouchPhase::from_u8(raw_phase)
                .ok_or_else(|| invalid_enum("touch_phase", raw_phase))?;
            Ok(InputOp::TouchContact {
                contact_id,
                phase,
                region_id: r.read_u32()?,
                x: r.read_f32()?,
                y: r.read_f32()?,
                pressure: r.read_u16()?,
            })
        }
        OP_TAG_KEY_EVENT => {
            let usage = r.read_u32()?;
            let raw_state = r.read_u8()?;
            let state =
                KeyState::from_u8(raw_state).ok_or_else(|| invalid_enum("key_state", raw_state))?;
            let modifiers = r.read_u16()?;
            Ok(InputOp::KeyEvent {
                usage,
                state,
                modifiers,
            })
        }
        OP_TAG_TEXT_COMMIT => {
            let text = r.read_string()?;
            let raw_mode = r.read_u8()?;
            let mode = TextCommitMode::from_u8(raw_mode)
                .ok_or_else(|| invalid_enum("text_commit_mode", raw_mode))?;
            Ok(InputOp::TextCommit { text, mode })
        }
        OP_TAG_SEMANTIC_ACTION => {
            let raw_action = r.read_u8()?;
            let action = SemanticActionKind::from_u8(raw_action)
                .ok_or_else(|| invalid_enum("semantic_action", raw_action))?;
            let element_locator = r.read_bytes()?;
            Ok(InputOp::SemanticAction {
                action,
                element_locator,
            })
        }
        OP_TAG_OVERLAY_ANNOTATE => {
            let raw_kind = r.read_u8()?;
            let kind = AnnotationKind::from_u8(raw_kind)
                .ok_or_else(|| invalid_enum("annotation_kind", raw_kind))?;
            Ok(InputOp::OverlayAnnotate {
                kind,
                x: r.read_f32()?,
                y: r.read_f32()?,
                w: r.read_f32()?,
                h: r.read_f32()?,
                ttl_ms: r.read_u32()?,
                text: r.read_string()?,
            })
        }
        other => Err(ProtoError::UnknownOpcode(u16::from(other))),
    }
}
