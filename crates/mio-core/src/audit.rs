//! Bounded audit log with optional keystroke/text redaction.

use std::collections::VecDeque;

use mio_proto::{DeliveryTier, InputOp};

/// One audit log record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    /// Monotonic timestamp in nanoseconds.
    pub timestamp_ns: u64,
    /// Owning session handle.
    pub session_id: u32,
    /// Seat handle.
    pub seat_id: u32,
    /// Target application/window label.
    pub target_app: String,
    /// Delivery tier used for the operation.
    pub delivery_tier: DeliveryTier,
    /// Redacted-or-detailed summary of the input operations.
    pub op_summary: String,
}

/// Bounded ring buffer of audit entries.
#[derive(Debug, Clone)]
pub struct AuditLog {
    entries: VecDeque<AuditEntry>,
    capacity: usize,
    privacy_redact: bool,
}

impl AuditLog {
    /// Creates a bounded audit log.
    #[must_use]
    pub fn new(capacity: usize, privacy_redact: bool) -> Self {
        Self {
            entries: VecDeque::with_capacity(capacity),
            capacity,
            privacy_redact,
        }
    }

    /// Appends an entry, evicting the oldest when at capacity.
    pub fn push(&mut self, entry: AuditEntry) {
        if self.capacity == 0 {
            return;
        }
        while self.entries.len() >= self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    /// Returns the recorded entries oldest-first.
    #[must_use]
    pub fn entries(&self) -> Vec<AuditEntry> {
        self.entries.iter().cloned().collect()
    }

    /// Returns whether sensitive text/keystroke payloads are redacted.
    #[must_use]
    pub const fn privacy_redact(&self) -> bool {
        self.privacy_redact
    }

    /// Returns the current number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns whether the log is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Produces a compact, optionally redacted summary of input operations.
#[must_use]
pub fn summarize_ops(ops: &[InputOp], privacy_redact: bool) -> String {
    if ops.is_empty() {
        return String::new();
    }
    let mut parts = Vec::with_capacity(ops.len());
    for op in ops {
        let part = match op {
            InputOp::PointerMoveAbs { region_id, x, y } if !privacy_redact => {
                format!("PointerMoveAbs({region_id},{x:.1},{y:.1})")
            }
            InputOp::PointerMoveAbs { .. } => "PointerMoveAbs".to_owned(),
            InputOp::PointerMoveRel { dx, dy } if !privacy_redact => {
                format!("PointerMoveRel({dx:.1},{dy:.1})")
            }
            InputOp::PointerMoveRel { .. } => "PointerMoveRel".to_owned(),
            InputOp::PointerButton { button, state } => {
                if privacy_redact {
                    "PointerButton".to_owned()
                } else {
                    format!("PointerButton({},{})", button.as_u16(), state.as_u8())
                }
            }
            InputOp::PointerScroll { dx, dy, unit } => {
                if privacy_redact {
                    "PointerScroll".to_owned()
                } else {
                    format!("PointerScroll({dx:.1},{dy:.1},{})", unit.as_u8())
                }
            }
            InputOp::TouchContact {
                contact_id, phase, ..
            } => {
                if privacy_redact {
                    "TouchContact".to_owned()
                } else {
                    format!("TouchContact({contact_id},{})", phase.as_u8())
                }
            }
            InputOp::KeyEvent { usage, state, .. } if !privacy_redact => {
                format!("KeyEvent({usage},{})", state.as_u8())
            }
            InputOp::KeyEvent { .. } => "KeyEvent(redacted)".to_owned(),
            InputOp::TextCommit { text, mode } if !privacy_redact => {
                format!("TextCommit({mode:?},{text:?})")
            }
            InputOp::TextCommit { .. } => "TextCommit(redacted)".to_owned(),
            InputOp::SemanticAction { action, .. } => {
                format!("SemanticAction({:?})", action)
            }
            InputOp::OverlayAnnotate { kind, ttl_ms, .. } => {
                format!("OverlayAnnotate({kind:?},{ttl_ms}ms)")
            }
        };
        parts.push(part);
    }
    parts.join(", ")
}
