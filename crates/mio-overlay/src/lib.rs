#![deny(unsafe_op_in_unsafe_fn)]
//! Capture-excluded multi-cursor and annotation overlay engine.
//!
//! Core state and snapshot types contain no `unsafe` code. All Win32,
//! Direct2D, DXGI, and DirectComposition FFI is confined to the `win` module.

mod error;
mod model;
mod renderer;
mod state;
mod theme;

/// Windows DirectComposition overlay renderer.
#[cfg(windows)]
mod win;

pub use error::OverlayError;
pub use model::{
    Annotation, AnnotationKind, CursorStyle, OverlaySnapshot, RgbaColor, SeatCursorState,
    SeatVisualConfig, TeleportTrail,
};
pub use renderer::{NullOverlayRenderer, OverlayRenderer};
pub use state::OverlayStateStore;
pub use theme::{BadgeSpec, BadgeStyle, CursorTheme, FillStyle, ShadowSpec, ThemePreset};

#[cfg(windows)]
pub use win::WindowsOverlayRenderer;
