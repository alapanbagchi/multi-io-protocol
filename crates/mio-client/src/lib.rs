#![deny(unsafe_code)]
//! Native Rust IPC client for `mio-daemon`.
//!
//! The client speaks the MIO binary wire protocol from `mio-proto` over a
//! blocking Windows Named Pipe (`\\.\pipe\mio-daemon-v0` by default), or over
//! any generic `Read + Write` stream for tests and alternate transports.
//!
//! All framing and high-level request/response logic is safe Rust. Platform
//! FFI is isolated in the Windows-only [`NamedPipeStream`].

mod client;
mod error;
mod framing;
#[cfg(windows)]
#[allow(unsafe_code)]
mod pipe_win;
#[cfg(windows)]
#[allow(unsafe_code)]
mod shm_win;

pub use client::{ClientConfig, MioClient};
pub use error::ClientError;
pub use framing::{read_envelope, write_envelope, FrameStream};

#[cfg(windows)]
pub use pipe_win::NamedPipeStream;
#[cfg(windows)]
pub use shm_win::ShmRingWriter;

/// Placeholder transport type on non-Windows targets.
#[cfg(not(windows))]
pub type NamedPipeStream = std::io::Empty;
