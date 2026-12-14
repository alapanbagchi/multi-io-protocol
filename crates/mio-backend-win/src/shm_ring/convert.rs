//! Conversion from shared-memory records into protocol input operations.

use mio_proto::shm::{
    ShmInputRecord, SHM_OP_KEY_EVENT, SHM_OP_POINTER_BUTTON, SHM_OP_POINTER_MOVE_ABS,
    SHM_OP_POINTER_MOVE_REL, SHM_OP_POINTER_SCROLL,
};
use mio_proto::{InputOp, KeyState, MouseButton, ScrollUnit};

/// Converts one shared-memory record into a protocol [`InputOp`].
#[must_use]
pub fn shm_record_to_input_op(rec: &ShmInputRecord) -> Option<InputOp> {
    match rec.op_tag {
        SHM_OP_POINTER_MOVE_ABS => Some(InputOp::PointerMoveAbs {
            region_id: rec.region_id,
            x: rec.x,
            y: rec.y,
        }),
        SHM_OP_POINTER_MOVE_REL => Some(InputOp::PointerMoveRel {
            dx: rec.x,
            dy: rec.y,
        }),
        SHM_OP_POINTER_BUTTON => {
            let button = MouseButton::from_u16(rec.flags & 0x00ff)?;
            let state = if rec.flags & 0x0100 != 0 {
                KeyState::Down
            } else {
                KeyState::Up
            };
            Some(InputOp::PointerButton { button, state })
        }
        SHM_OP_POINTER_SCROLL => {
            let unit = ScrollUnit::from_u8((rec.flags & 0xff) as u8).unwrap_or(ScrollUnit::Lines);
            Some(InputOp::PointerScroll {
                dx: rec.dx,
                dy: rec.dy,
                unit,
            })
        }
        SHM_OP_KEY_EVENT => {
            let state = KeyState::from_u8((rec.flags & 0xff) as u8)?;
            let modifiers = (rec.flags >> 8) & 0xff;
            Some(InputOp::KeyEvent {
                usage: rec.region_id,
                state,
                modifiers,
            })
        }
        _ => None,
    }
}
