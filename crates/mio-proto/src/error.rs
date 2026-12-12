//! Protocol error codes and decoding/encoding errors.

use thiserror::Error;

/// Standard wire error codes (`u16`) from Section 8 of the spec.
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    /// Success.
    Ok = 0,
    /// Unsupported protocol major version.
    VersionMismatch = 1,
    /// Missing/invalid local auth token or OS permission denied.
    Unauthorized = 2,
    /// Malformed binary frame, NaN coordinates, or oversized message.
    InvalidPayload = 3,
    /// Invalid `workspace_id`, `seat_id`, or `region_id`.
    UnknownHandle = 4,
    /// Requested capability unavailable on current OS/backend.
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

impl ErrorCode {
    /// Converts a wire `u16` into an [`ErrorCode`], if recognized.
    #[must_use]
    pub const fn from_u16(value: u16) -> Option<Self> {
        match value {
            0 => Some(Self::Ok),
            1 => Some(Self::VersionMismatch),
            2 => Some(Self::Unauthorized),
            3 => Some(Self::InvalidPayload),
            4 => Some(Self::UnknownHandle),
            5 => Some(Self::CapabilityUnsupported),
            6 => Some(Self::PolicyBlocked),
            7 => Some(Self::SeatYielded),
            8 => Some(Self::LeaseContested),
            9 => Some(Self::RateLimited),
            10 => Some(Self::BackendFault),
            _ => None,
        }
    }

    /// Returns the numeric wire representation of this error code.
    #[must_use]
    pub const fn as_u16(self) -> u16 {
        self as u16
    }
}

/// Errors produced while encoding or decoding protocol messages.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProtoError {
    /// Envelope magic did not match [`crate::constants::MAGIC`].
    #[error("invalid protocol magic: 0x{0:04X}")]
    InvalidMagic(u16),
    /// The protocol major version is not supported.
    #[error("unsupported protocol major version: {0}")]
    VersionMismatch(u8),
    /// A payload exceeds the protocol's hard size limit.
    #[error("payload length {len} exceeds maximum {max}")]
    PayloadTooLarge {
        /// Actual payload length in bytes.
        len: usize,
        /// Maximum permitted length in bytes.
        max: usize,
    },
    /// The input ended before a complete value could be read.
    #[error("unexpected end of input: needed {needed} bytes, {remaining} remaining")]
    UnexpectedEof {
        /// Number of additional bytes required.
        needed: usize,
        /// Number of bytes actually remaining.
        remaining: usize,
    },
    /// Extra bytes remained after decoding a complete message.
    #[error("trailing bytes after message: {0}")]
    TrailingBytes(usize),
    /// A string field was not valid UTF-8.
    #[error("string field is not valid UTF-8")]
    InvalidUtf8,
    /// An enum or boolean field held an out-of-range value.
    #[error("invalid value {value} for {field}")]
    InvalidEnumValue {
        /// Field or type name being decoded.
        field: &'static str,
        /// Raw numeric value encountered.
        value: u64,
    },
    /// A floating-point coordinate/field was NaN or infinite.
    #[error("non-finite floating-point value")]
    InvalidFloat,
    /// An atomic input frame contained too many operations.
    #[error("input frame has {count} operations, maximum is {max}")]
    TooManyOps {
        /// Number of operations found.
        count: usize,
        /// Maximum permitted operations.
        max: usize,
    },
    /// A `TextCommit` payload exceeded its byte limit.
    #[error("text payload is {len} bytes, maximum is {max}")]
    TextTooLong {
        /// Actual UTF-8 byte length.
        len: usize,
        /// Maximum permitted byte length.
        max: usize,
    },
    /// A semantic element tree contained too many elements.
    #[error("element tree has {count} elements, maximum is {max}")]
    TooManyElements {
        /// Number of elements found.
        count: usize,
        /// Maximum permitted elements.
        max: usize,
    },
    /// A `msg_type` or input-op tag is not defined by this protocol version.
    #[error("unknown opcode: 0x{0:04X}")]
    UnknownOpcode(u16),
}
