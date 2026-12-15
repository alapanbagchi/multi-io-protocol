#![deny(unsafe_code)]
//! Native Windows `mio-daemon` runtime library.
//!
//! The binary entrypoint and integration tests share [`run_daemon`], which
//! wires the Windows backend, overlay renderer, broker event loop, and secure
//! Named Pipe listener together.

mod args;
mod audit_sink;
#[cfg(windows)]
mod bootstrap;
mod config;
mod framing;
mod overlay_bridge;
#[cfg(windows)]
#[allow(unsafe_code)]
mod pipe_security;
#[cfg(windows)]
mod runtime;
#[cfg(windows)]
mod runtime_commands;
#[cfg(windows)]
mod runtime_events;
#[cfg(windows)]
mod runtime_state;
#[cfg(windows)]
mod server;
#[cfg(windows)]
#[allow(unsafe_code)]
mod tray;

pub use args::DaemonArgs;
pub use audit_sink::{AuditFileSink, MAX_AUDIT_BYTES};
pub use config::{DaemonFileConfig, EffectiveConfig};
pub use framing::{read_envelope, write_envelope, FramingError};
pub use overlay_bridge::OverlayStoreSink;

#[cfg(windows)]
pub use bootstrap::{run_daemon, DaemonHandle};
#[cfg(windows)]
pub use tray::{SystemTray, TrayCommand};

/// Stub handle for non-Windows targets.
#[cfg(not(windows))]
#[derive(Debug)]
pub struct DaemonHandle;

#[cfg(not(windows))]
impl DaemonHandle {
    /// No-op shutdown on unsupported targets.
    pub async fn shutdown(self) -> anyhow::Result<()> {
        Ok(())
    }
}

/// Returns an error on non-Windows targets where Named Pipe IPC is unavailable.
#[cfg(not(windows))]
pub async fn run_daemon(_args: DaemonArgs) -> anyhow::Result<DaemonHandle> {
    anyhow::bail!("mio-daemon Named Pipe runtime requires Windows")
}
