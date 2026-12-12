//! Session and handshake messages (`0x0001-0x00FF`).

use crate::error::ErrorCode;
use crate::types::OsKind;

// ---------------------------------------------------------------------------
// Session & handshake opcodes (0x0001-0x00FF)
// ---------------------------------------------------------------------------

/// `Hello` request opcode.
pub const OP_HELLO: u16 = 0x0001;
/// `HelloAck` response opcode.
pub const OP_HELLO_ACK: u16 = 0x0002;
/// `Ping` opcode.
pub const OP_PING: u16 = 0x0003;
/// `Pong` opcode.
pub const OP_PONG: u16 = 0x0004;
/// `Error` opcode.
pub const OP_ERROR: u16 = 0x0005;
/// `Goodbye` opcode.
pub const OP_GOODBYE: u16 = 0x0006;

/// Client handshake request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    /// Human-readable client name.
    pub client_name: String,
    /// Client process identifier.
    pub client_pid: u32,
    /// Capability bitmask requested by the client.
    pub requested_caps: u64,
    /// Requested heartbeat interval in milliseconds.
    pub heartbeat_ms: u32,
    /// Local authentication token bytes.
    pub auth_token: Vec<u8>,
}

/// Daemon handshake response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelloAck {
    /// Assigned session handle.
    pub session_id: u32,
    /// Daemon version string.
    pub daemon_version: String,
    /// Host operating system kind.
    pub os_kind: OsKind,
    /// Capability bitmask granted to the session.
    pub granted_caps: u64,
    /// Negotiated heartbeat interval in milliseconds.
    pub heartbeat_ms: u32,
}

/// Heartbeat request with an opaque nonce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ping {
    /// Opaque nonce echoed in the corresponding [`Pong`].
    pub nonce: u64,
}

/// Heartbeat response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pong {
    /// Nonce echoed from the [`Ping`].
    pub nonce: u64,
    /// Daemon monotonic clock timestamp in nanoseconds.
    pub daemon_time_ns: u64,
}

/// Protocol-level error response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// Sequence number of the request that failed.
    pub ref_seq_id: u32,
    /// Standard error code.
    pub error_code: ErrorCode,
    /// Seat associated with the failure, or [`crate::constants::INVALID_ID`].
    pub seat_id: u32,
    /// Human-readable diagnostic message.
    pub message: String,
}

/// Graceful disconnect notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Goodbye {
    /// Client-supplied reason code.
    pub reason: u16,
}
