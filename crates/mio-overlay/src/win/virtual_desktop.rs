//! Read-only virtual-desktop bounds queries for the overlay window.

use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

/// Virtual-desktop bounds in physical desktop pixels.
pub(super) struct VirtualDesktopBounds {
    pub(super) origin_x: i32,
    pub(super) origin_y: i32,
    pub(super) width: i32,
    pub(super) height: i32,
}

/// Queries the virtual desktop origin and size, clamping dimensions to at least 1.
pub(super) fn current_bounds() -> VirtualDesktopBounds {
    // SAFETY: `GetSystemMetrics` is a pure query for the four virtual-screen
    // metrics; it takes integer indices and dereferences no pointers or handles.
    unsafe {
        VirtualDesktopBounds {
            origin_x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            origin_y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            width: GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
            height: GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
        }
    }
}
