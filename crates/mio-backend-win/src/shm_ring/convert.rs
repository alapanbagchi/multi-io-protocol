//! Conversion from shared-memory records into protocol input operations.

use mio_proto::{InputOp, ShmInputRecord};

/// Converts one shared-memory record into a protocol [`InputOp`].
#[must_use]
pub fn shm_record_to_input_op(rec: &ShmInputRecord) -> Option<InputOp> {
    rec.to_input_op()
}
