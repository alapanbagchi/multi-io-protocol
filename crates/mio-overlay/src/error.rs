#![forbid(unsafe_code)]
//! Error types for the MIO overlay engine.

use thiserror::Error;

/// Errors produced while initializing or driving an overlay renderer.
#[derive(Debug, Error)]
pub enum OverlayError {
    /// A Win32 overlay window could not be created or configured.
    #[error("overlay window error: {0}")]
    Window(String),

    /// Graphics resources (Direct3D, Direct2D, DirectComposition, DXGI) failed.
    #[error("overlay graphics error: {0}")]
    Graphics(String),

    /// The dedicated overlay render thread failed to start or joined abnormally.
    #[error("overlay renderer thread error: {0}")]
    Thread(String),

    /// A cursor theme specification or file was invalid.
    #[error("overlay theme error: {0}")]
    Theme(String),
}

#[cfg(windows)]
impl From<windows::core::Error> for OverlayError {
    fn from(error: windows::core::Error) -> Self {
        Self::Graphics(error.to_string())
    }
}
