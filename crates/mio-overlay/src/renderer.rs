#![forbid(unsafe_code)]
//! Renderer abstraction and a headless/no-op implementation for tests.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::error::OverlayError;

/// Platform-independent overlay renderer lifecycle.
pub trait OverlayRenderer: Send + Sync {
    /// Starts the renderer (for Windows, spawns the overlay render thread).
    fn start(&mut self) -> Result<(), OverlayError>;

    /// Requests an immediate redraw of the latest snapshot.
    fn request_redraw(&self);

    /// Reports whether the overlay window is currently capture-excluded.
    fn is_capture_excluded(&self) -> bool;

    /// Stops the renderer and releases platform resources.
    fn shutdown(&mut self);
}

/// Headless renderer used by tests and non-Windows targets.
#[derive(Debug, Default)]
pub struct NullOverlayRenderer {
    started: AtomicBool,
    redraw_requests: AtomicU64,
}

impl NullOverlayRenderer {
    /// Creates a stopped headless renderer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns whether the renderer has been started and not yet shut down.
    #[must_use]
    pub fn is_started(&self) -> bool {
        self.started.load(Ordering::SeqCst)
    }

    /// Returns how many redraw requests have been observed.
    #[must_use]
    pub fn redraw_requests(&self) -> u64 {
        self.redraw_requests.load(Ordering::SeqCst)
    }
}

impl OverlayRenderer for NullOverlayRenderer {
    fn start(&mut self) -> Result<(), OverlayError> {
        self.started.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn request_redraw(&self) {
        self.redraw_requests.fetch_add(1, Ordering::SeqCst);
    }

    fn is_capture_excluded(&self) -> bool {
        false
    }

    fn shutdown(&mut self) {
        self.started.store(false, Ordering::SeqCst);
    }
}
