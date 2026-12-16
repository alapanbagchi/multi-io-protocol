//! C status codes returned by every `mio-cabi` entry point.

use mio_client::ClientError;
use mio_proto::ErrorCode;

/// Result status returned across the MIO C ABI.
///
/// `0` ([`MioStatus::Ok`]) indicates success. Negative values are local ABI or
/// transport failures, while positive values mirror the daemon protocol
/// [`ErrorCode`] values from `docs/protocol-spec.md`.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MioStatus {
    /// Success.
    Ok = 0,
    /// A caller-supplied argument was malformed or out of range.
    InvalidArg = -1,
    /// A required pointer argument was null.
    NullPointer = -2,
    /// Transport I/O failure or timeout.
    IoError = -3,
    /// Wire framing or protocol decoding failure.
    ProtocolError = -4,
    /// The daemon closed the connection.
    Disconnected = -5,
    /// A panic was caught at the FFI boundary.
    Panic = -6,
    /// Unsupported protocol major version.
    VersionMismatch = 1,
    /// Missing/invalid local auth token or OS permission denied.
    Unauthorized = 2,
    /// Malformed binary frame, NaN coordinates, or oversized message.
    InvalidPayload = 3,
    /// Invalid `workspace_id`, `seat_id`, or `region_id`.
    UnknownHandle = 4,
    /// Requested capability unavailable on the current OS/backend.
    CapabilityUnsupported = 5,
    /// Target rejected by the Anti-Cheat / Security Policy Guard.
    PolicyBlocked = 6,
    /// Frame rejected because the seat is yielded to the human user.
    SeatYielded = 7,
    /// Another seat holds an exclusive lease on the target window.
    LeaseContested = 8,
    /// Seat exceeded its configured input rate quota.
    RateLimited = 9,
    /// OS API returned an unexpected transient failure.
    BackendFault = 10,
}

impl MioStatus {
    /// Returns the numeric status value exposed to C callers.
    #[must_use]
    pub const fn as_i32(self) -> i32 {
        self as i32
    }

    /// Returns `true` when the status is [`MioStatus::Ok`].
    #[must_use]
    pub const fn is_ok(self) -> bool {
        matches!(self, Self::Ok)
    }
}

impl From<ErrorCode> for MioStatus {
    fn from(code: ErrorCode) -> Self {
        match code {
            ErrorCode::Ok => Self::Ok,
            ErrorCode::VersionMismatch => Self::VersionMismatch,
            ErrorCode::Unauthorized => Self::Unauthorized,
            ErrorCode::InvalidPayload => Self::InvalidPayload,
            ErrorCode::UnknownHandle => Self::UnknownHandle,
            ErrorCode::CapabilityUnsupported => Self::CapabilityUnsupported,
            ErrorCode::PolicyBlocked => Self::PolicyBlocked,
            ErrorCode::SeatYielded => Self::SeatYielded,
            ErrorCode::LeaseContested => Self::LeaseContested,
            ErrorCode::RateLimited => Self::RateLimited,
            ErrorCode::BackendFault => Self::BackendFault,
        }
    }
}

impl From<&ClientError> for MioStatus {
    fn from(err: &ClientError) -> Self {
        match err {
            ClientError::Io(_) => Self::IoError,
            ClientError::Protocol(_) => Self::ProtocolError,
            ClientError::DaemonError(code, _) => Self::from(*code),
            ClientError::UnexpectedResponse(_) => Self::ProtocolError,
            ClientError::Timeout => Self::IoError,
            ClientError::InvalidEndpoint(_) => Self::InvalidArg,
            ClientError::Disconnected => Self::Disconnected,
        }
    }
}

impl From<ClientError> for MioStatus {
    fn from(err: ClientError) -> Self {
        Self::from(&err)
    }
}
