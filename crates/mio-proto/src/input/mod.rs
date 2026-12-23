//! Atomic input frame operations and validation.

mod enums;

pub use enums::*;

use crate::constants::{MAX_OPS_PER_FRAME, MAX_TEXT_COMMIT_BYTES};
use crate::error::ProtoError;

/// One operation inside an atomic [`InputFrame`].
#[derive(Debug, Clone, PartialEq)]
pub enum InputOp {
    /// Absolute pointer position inside a region.
    PointerMoveAbs {
        /// Target region handle.
        region_id: u32,
        /// Logical X coordinate.
        x: f32,
        /// Logical Y coordinate.
        y: f32,
    },
    /// Relative pointer motion delta.
    PointerMoveRel {
        /// Horizontal delta in logical pixels.
        dx: f32,
        /// Vertical delta in logical pixels.
        dy: f32,
    },
    /// Mouse button press/release. `Repeat` is not meaningful here.
    PointerButton {
        /// Button identifier.
        button: MouseButton,
        /// Press or release state.
        state: KeyState,
    },
    /// Scroll wheel or pixel scroll.
    PointerScroll {
        /// Horizontal scroll delta.
        dx: f32,
        /// Vertical scroll delta.
        dy: f32,
        /// Unit of the deltas.
        unit: ScrollUnit,
    },
    /// Direct multi-contact touch/pen input.
    TouchContact {
        /// Contact/pointer identifier.
        contact_id: u16,
        /// Contact lifecycle phase.
        phase: TouchPhase,
        /// Target region handle.
        region_id: u32,
        /// Logical X coordinate.
        x: f32,
        /// Logical Y coordinate.
        y: f32,
        /// Contact pressure.
        pressure: u16,
    },
    /// Physical USB HID key event.
    KeyEvent {
        /// USB HID Usage Page `0x07` usage code.
        usage: u32,
        /// Key state.
        state: KeyState,
        /// Active modifier bitmask.
        modifiers: u16,
    },
    /// Layout-independent UTF-8 text commit.
    TextCommit {
        /// Text to insert (max [`MAX_TEXT_COMMIT_BYTES`]).
        text: String,
        /// Replacement strategy.
        mode: TextCommitMode,
    },
    /// Accessibility / CDP semantic action.
    SemanticAction {
        /// Action kind.
        action: SemanticActionKind,
        /// Opaque element locator bytes.
        element_locator: Vec<u8>,
    },
    /// Non-interactive visual overlay cue.
    OverlayAnnotate {
        /// Annotation kind.
        kind: AnnotationKind,
        /// Rectangle/label X.
        x: f32,
        /// Rectangle/label Y.
        y: f32,
        /// Rectangle width.
        w: f32,
        /// Rectangle height.
        h: f32,
        /// Time-to-live in milliseconds.
        ttl_ms: u32,
        /// Annotation label text.
        text: String,
    },
}

/// Atomically applied batch of input operations for one seat.
#[derive(Debug, Clone, PartialEq)]
pub struct InputFrame {
    /// Seat the frame targets.
    pub seat_id: u32,
    /// Monotonic per-seat frame sequence number.
    pub frame_seq: u32,
    /// Operations applied atomically.
    pub ops: Vec<InputOp>,
}

impl InputFrame {
    /// Validates frame invariants: op count, finite floats, and text length.
    pub fn validate(&self) -> Result<(), ProtoError> {
        if self.ops.len() > MAX_OPS_PER_FRAME {
            return Err(ProtoError::TooManyOps {
                count: self.ops.len(),
                max: MAX_OPS_PER_FRAME,
            });
        }

        for op in &self.ops {
            match op {
                InputOp::PointerMoveAbs { x, y, .. } => check_finite(&[*x, *y])?,
                InputOp::PointerMoveRel { dx, dy } => check_finite(&[*dx, *dy])?,
                InputOp::PointerScroll { dx, dy, .. } => check_finite(&[*dx, *dy])?,
                InputOp::TouchContact { x, y, .. } => check_finite(&[*x, *y])?,
                InputOp::OverlayAnnotate { x, y, w, h, .. } => check_finite(&[*x, *y, *w, *h])?,
                InputOp::TextCommit { text, .. } => {
                    if text.len() > MAX_TEXT_COMMIT_BYTES {
                        return Err(ProtoError::TextTooLong {
                            len: text.len(),
                            max: MAX_TEXT_COMMIT_BYTES,
                        });
                    }
                }
                InputOp::PointerButton {
                    state: KeyState::Repeat,
                    ..
                } => {
                    return Err(ProtoError::InvalidEnumValue {
                        field: "pointer_button_state",
                        value: u64::from(KeyState::Repeat.as_u8()),
                    });
                }
                InputOp::PointerButton { .. }
                | InputOp::KeyEvent { .. }
                | InputOp::SemanticAction { .. } => {}
            }
        }
        Ok(())
    }
}

fn check_finite(values: &[f32]) -> Result<(), ProtoError> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(ProtoError::InvalidFloat)
    }
}
