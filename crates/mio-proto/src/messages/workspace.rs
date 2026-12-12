//! Workspace and window messages (`0x0100-0x01FF`).

use crate::types::{Region, UiElementInfo, WindowInfo, WorkspaceInfo, WorkspaceKind};

// ---------------------------------------------------------------------------
// Workspace & region opcodes (0x0100-0x01FF)
// ---------------------------------------------------------------------------

/// `ListWorkspaces` opcode.
pub const OP_LIST_WORKSPACES: u16 = 0x0101;
/// `WorkspaceList` opcode.
pub const OP_WORKSPACE_LIST: u16 = 0x0102;
/// `CreateWorkspace` opcode.
pub const OP_CREATE_WORKSPACE: u16 = 0x0103;
/// `WorkspaceCreated` opcode.
pub const OP_WORKSPACE_CREATED: u16 = 0x0104;
/// `DestroyWorkspace` opcode.
pub const OP_DESTROY_WORKSPACE: u16 = 0x0105;
/// `WorkspaceTopologyChanged` opcode.
pub const OP_WORKSPACE_TOPOLOGY_CHANGED: u16 = 0x0106;
/// `ListWindows` opcode.
pub const OP_LIST_WINDOWS: u16 = 0x0110;
/// `WindowList` opcode.
pub const OP_WINDOW_LIST: u16 = 0x0111;
/// `InspectWindow` opcode.
pub const OP_INSPECT_WINDOW: u16 = 0x0112;
/// `ElementTree` opcode.
pub const OP_ELEMENT_TREE: u16 = 0x0113;
/// `CaptureTarget` opcode.
pub const OP_CAPTURE_TARGET: u16 = 0x0114;
/// `CaptureFrame` opcode.
pub const OP_CAPTURE_FRAME: u16 = 0x0115;

/// Response listing all workspaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceList {
    /// Descriptors for every workspace visible to the session.
    pub workspaces: Vec<WorkspaceInfo>,
}

/// Request to provision an isolated workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateWorkspace {
    /// Kind of workspace to create.
    pub kind: WorkspaceKind,
    /// Requested logical width.
    pub width: u32,
    /// Requested logical height.
    pub height: u32,
    /// Requested DPI scale in 16.16 fixed-point.
    pub scale_fp16: u32,
    /// Human-readable label.
    pub label: String,
}

/// Response describing a newly created workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceCreated {
    /// Workspace descriptor, including any capture descriptor.
    pub workspace: WorkspaceInfo,
}

/// Request to destroy an isolated workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DestroyWorkspace {
    /// Workspace handle to destroy.
    pub workspace_id: u32,
}

/// Notification that a workspace's region topology changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceTopologyChanged {
    /// Workspace whose regions changed.
    pub workspace_id: u32,
    /// Complete updated region list.
    pub regions: Vec<Region>,
}

/// Request to enumerate windows in a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListWindows {
    /// Workspace to enumerate.
    pub workspace_id: u32,
}

/// Response listing windows visible in a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowList {
    /// Window descriptors.
    pub windows: Vec<WindowInfo>,
}

/// Request to inspect a window's semantic accessibility tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InspectWindow {
    /// Workspace containing the target window.
    pub workspace_id: u32,
    /// Window to inspect.
    pub window_id: u64,
    /// Maximum accessibility-tree depth to traverse.
    pub max_depth: u8,
    /// Maximum number of elements to return.
    pub max_elements: u16,
}

/// Response carrying discovered semantic UI elements for a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementTree {
    /// Window whose tree was inspected.
    pub window_id: u64,
    /// Discovered UI elements.
    pub elements: Vec<UiElementInfo>,
}

/// Request to capture a screenshot of a window or region.
///
/// When `window_id != 0` the capture targets that window; otherwise it targets
/// `region_id`, or the primary region when `region_id == 0`. `max_width == 0`
/// uses the default 1280px downscale cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureTarget {
    /// Workspace containing the capture target.
    pub workspace_id: u32,
    /// Target window identifier (`0` selects a region instead).
    pub window_id: u64,
    /// Target region identifier (`0` selects the primary region).
    pub region_id: u32,
    /// Maximum output width in pixels (`0` uses the default cap).
    pub max_width: u32,
}

/// Response carrying an encoded screenshot frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureFrame {
    /// Encoded image width in pixels.
    pub width: u32,
    /// Encoded image height in pixels.
    pub height: u32,
    /// MIME type of the encoded image (for example `image/png`).
    pub mime_type: String,
    /// Encoded image bytes (`data.len() <= MAX_CAPTURE_BYTES`).
    pub data: Vec<u8>,
}
