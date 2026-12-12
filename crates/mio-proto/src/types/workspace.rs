//! Workspace, region, and window data types.

use crate::types::seat::DeliveryTier;

/// Operating system hosting the MIO daemon.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OsKind {
    /// Microsoft Windows.
    Windows = 1,
    /// Linux (X11 or Wayland).
    Linux = 2,
    /// Apple macOS.
    MacOs = 3,
}

impl OsKind {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::Windows),
            2 => Some(Self::Linux),
            3 => Some(Self::MacOs),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Kind of coordinate space and windowing context.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WorkspaceKind {
    /// The human's live interactive desktop.
    #[default]
    SharedDesktop = 0,
    /// Off-screen virtual monitor attached to the active session.
    IsolatedVisual = 1,
    /// Fully independent display and focus context.
    IsolatedSession = 2,
}

impl WorkspaceKind {
    /// Parses the wire representation.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::SharedDesktop),
            1 => Some(Self::IsolatedVisual),
            2 => Some(Self::IsolatedSession),
            _ => None,
        }
    }

    /// Returns the wire representation.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Logical monitor/output inside a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    /// Opaque region handle.
    pub region_id: u32,
    /// Virtual-desktop origin X in logical pixels.
    pub x: i32,
    /// Virtual-desktop origin Y in logical pixels.
    pub y: i32,
    /// Logical width in pixels.
    pub width: u32,
    /// Logical height in pixels.
    pub height: u32,
    /// Horizontal DPI scale in 16.16 fixed-point.
    pub scale_x_fp16: u32,
    /// Vertical DPI scale in 16.16 fixed-point.
    pub scale_y_fp16: u32,
    /// Refresh rate in millihertz.
    pub refresh_mhz: u32,
    /// Region flags (`REGION_FLAG_*`).
    pub flags: u32,
    /// Human-readable output name (e.g. `"DP-1"`).
    pub name: String,
}

/// Descriptor for a workspace and its exposed regions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceInfo {
    /// Opaque workspace handle.
    pub workspace_id: u32,
    /// Workspace kind.
    pub kind: WorkspaceKind,
    /// Workspace-level capability bitmask.
    pub capabilities: u64,
    /// Regions exposed by this workspace.
    pub regions: Vec<Region>,
    /// Optional capture backend descriptor (PipeWire node / WGC target).
    pub capture_descriptor: Option<String>,
}

/// Axis-aligned rectangle in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// Left edge X.
    pub x: i32,
    /// Top edge Y.
    pub y: i32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Metadata for a top-level window visible in a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    /// OS window handle or stable identifier.
    pub window_id: u64,
    /// Owning process identifier.
    pub pid: u32,
    /// Window title.
    pub title: String,
    /// Application identifier (executable name or app ID).
    pub app_id: String,
    /// Window bounds in workspace logical pixels.
    pub bounds: Rect,
    /// Delivery tier resolved by the backend for this window.
    pub resolved_tier: DeliveryTier,
    /// Policy flags associated with the window.
    pub policy_flags: u32,
}

/// Semantic UI element discovered within a window's accessibility tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiElementInfo {
    /// Stable automation/accessibility identifier, if exposed.
    pub automation_id: String,
    /// Human-readable element name/label.
    pub name: String,
    /// Control type name (e.g. `"Button"`, `"Edit"`, `"MenuItem"`).
    pub control_type: String,
    /// Element bounds in physical/workspace pixels.
    pub bounds: Rect,
    /// Supported semantic pattern flags (`UI_PATTERN_*`).
    pub patterns: u32,
    /// Depth in the accessibility tree relative to the window root.
    pub depth: u8,
}
