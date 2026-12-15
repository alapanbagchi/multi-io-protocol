//! Error types returned by the MIO IPC client.

use mio_proto::{ErrorCode, ProtoError};
use thiserror::Error;

/// Errors produced while connecting to or communicating with `mio-daemon`.
#[derive(Debug, Error)]
pub enum ClientError {
    /// Transport I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Wire protocol encoding or decoding failure.
    #[error("protocol error: {0}")]
    Protocol(#[from] ProtoError),

    /// Daemon rejected a request with an `Error` message.
    #[error("daemon error {0:?}: {1}")]
    DaemonError(ErrorCode, String),

    /// Daemon replied with a message that does not match the request.
    #[error("unexpected response: {0}")]
    UnexpectedResponse(String),

    /// A bounded wait elapsed before the operation completed.
    #[error("operation timed out")]
    Timeout,

    /// The configured endpoint is not a valid MIO transport endpoint.
    #[error("invalid endpoint: {0}")]
    InvalidEndpoint(String),

    /// The daemon closed the connection.
    #[error("connection closed by daemon")]
    Disconnected,
}
