//! Core protocol data model: workspaces, regions, windows, and policy enums.

mod policy;
mod seat;
mod workspace;

pub use policy::*;
pub use seat::*;
pub use workspace::*;

use crate::error::ProtoError;

/// Helper to turn an out-of-range enum discriminant into a [`ProtoError`].
#[must_use]
pub(crate) fn invalid_enum(field: &'static str, value: impl Into<u64>) -> ProtoError {
    ProtoError::InvalidEnumValue {
        field,
        value: value.into(),
    }
}
