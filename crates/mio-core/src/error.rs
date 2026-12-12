//! Error types for the MIO core engine and their mapping to wire error codes.

use mio_proto::{ErrorCode, PolicyReason};
use thiserror::Error;

/// Errors returned by a platform backend.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum BackendError {
    /// The requested target or workspace handle does not exist.
    #[error("target not found: {0}")]
    NotFound(String),
    /// The backend does not support the requested operation.
    #[error("operation unsupported: {0}")]
    Unsupported(String),
    /// A transient OS/backend failure occurred.
    #[error("backend fault: {0}")]
    Fault(String),
}

impl BackendError {
    /// Maps a backend failure to its standard wire error code.
    #[must_use]
    pub const fn error_code(&self) -> ErrorCode {
        match self {
            Self::NotFound(_) => ErrorCode::UnknownHandle,
            Self::Unsupported(_) => ErrorCode::CapabilityUnsupported,
            Self::Fault(_) => ErrorCode::BackendFault,
        }
    }
}

/// Errors produced by the core broker while validating or dispatching work.
#[derive(Debug, Error)]
pub enum CoreError {
    /// Unsupported protocol major version.
    #[error("protocol version mismatch: {0}")]
    VersionMismatch(String),
    /// Missing or invalid authentication / OS permission.
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    /// Malformed frame, non-finite coordinate, or invalid request.
    #[error("invalid payload: {0}")]
    InvalidPayload(String),
    /// Unknown workspace, seat, region, or session handle.
    #[error("unknown handle: {0}")]
    UnknownHandle(String),
    /// Requested capability is unavailable.
    #[error("capability unsupported: {0}")]
    CapabilityUnsupported(String),
    /// Target rejected by the policy guard.
    #[error("target blocked by policy: {0:?}")]
    PolicyBlocked(PolicyReason),
    /// Seat is currently yielded to the human user.
    #[error("seat is yielded to the human user")]
    SeatYielded,
    /// Another seat holds an exclusive lease on the target window.
    #[error("window lease contested by seat {0}")]
    LeaseContested(u32),
    /// Seat exceeded its input rate quota.
    #[error("seat rate limit exceeded")]
    RateLimited,
    /// Platform backend failure.
    #[error(transparent)]
    Backend(#[from] BackendError),
}

impl CoreError {
    /// Maps this error to its standard wire error code.
    #[must_use]
    pub const fn error_code(&self) -> ErrorCode {
        match self {
            Self::VersionMismatch(_) => ErrorCode::VersionMismatch,
            Self::Unauthorized(_) => ErrorCode::Unauthorized,
            Self::InvalidPayload(_) => ErrorCode::InvalidPayload,
            Self::UnknownHandle(_) => ErrorCode::UnknownHandle,
            Self::CapabilityUnsupported(_) => ErrorCode::CapabilityUnsupported,
            Self::PolicyBlocked(_) => ErrorCode::PolicyBlocked,
            Self::SeatYielded => ErrorCode::SeatYielded,
            Self::LeaseContested(_) => ErrorCode::LeaseContested,
            Self::RateLimited => ErrorCode::RateLimited,
            Self::Backend(err) => err.error_code(),
        }
    }
}
