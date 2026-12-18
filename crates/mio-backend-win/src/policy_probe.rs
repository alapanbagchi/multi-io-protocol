//! Security and delivery-tier probes for Windows windows and processes.

#![cfg(windows)]

use std::sync::OnceLock;

use mio_core::TargetSecurityInfo;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessInformation, OpenProcess, OpenProcessToken,
    ProcessProtectionLevelInfo, PROCESS_PROTECTION_LEVEL_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, PROTECTION_LEVEL_NONE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, IsWindowVisible, GWL_STYLE, WS_CAPTION,
    WS_POPUP,
};

use crate::policy_cache::{pid_security, PidSecurity};
use crate::raii::OwnedHandle;
use crate::windows::{process_name_for_handle, window_pid, window_title};

/// Returns whether security metadata requires policy blocking.
#[must_use]
pub(crate) const fn security_blocked(security: &TargetSecurityInfo) -> bool {
    security.is_protected_process || security.is_elevated_uipi || security.is_fullscreen_exclusive
}

/// Probes a window's process, security, and fullscreen state.
#[must_use]
pub fn probe_hwnd_security(hwnd: HWND) -> TargetSecurityInfo {
    let mut info = TargetSecurityInfo {
        window_title: window_title(hwnd),
        is_fullscreen_exclusive: is_fullscreen_exclusive(hwnd),
        ..Default::default()
    };

    let Some(pid) = window_pid(hwnd) else {
        return info;
    };

    let security = pid_security(pid);
    info.process_name = security.process_name;
    info.is_protected_process = security.is_protected;
    info.is_elevated_uipi = security.is_elevated;
    info.app_id = info.process_name.clone();
    info
}

/// Probes a process identifier when no window handle is bound yet.
#[must_use]
pub(crate) fn probe_pid_security(pid: u32) -> TargetSecurityInfo {
    let security = pid_security(pid);
    let mut info = TargetSecurityInfo {
        process_name: security.process_name,
        is_protected_process: security.is_protected,
        is_elevated_uipi: security.is_elevated,
        ..Default::default()
    };
    info.app_id = info.process_name.clone();
    info
}

/// Queries uncached security metadata for a single process identifier.
#[must_use]
pub(crate) fn query_pid_security(pid: u32) -> PidSecurity {
    let Some(handle) = open_process_for_probe(pid) else {
        return PidSecurity::default();
    };
    let raw = handle.raw();
    PidSecurity {
        is_protected: is_protected_process(raw),
        is_elevated: is_elevated_above_current(raw),
        process_name: process_name_for_handle(raw).unwrap_or_default(),
    }
}

fn open_process_for_probe(pid: u32) -> Option<OwnedHandle> {
    if pid == 0 {
        return None;
    }
    // SAFETY: OpenProcess requests limited query access only and takes no pointers.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    OwnedHandle::new(handle)
}

fn is_elevated_above_current(process: windows::Win32::Foundation::HANDLE) -> bool {
    let Some(target_level) = process_integrity_level(process) else {
        return false;
    };
    let current = current_integrity_level().unwrap_or(target_level);
    target_level > current
}

fn current_integrity_level() -> Option<u32> {
    static CURRENT: OnceLock<Option<u32>> = OnceLock::new();
    *CURRENT.get_or_init(|| {
        // SAFETY: GetCurrentProcess returns a pseudo-handle valid for token
        // queries and must not be closed.
        let pseudo = unsafe { GetCurrentProcess() };
        process_integrity_level(pseudo)
    })
}

fn process_integrity_level(process: windows::Win32::Foundation::HANDLE) -> Option<u32> {
    let mut token_raw = windows::Win32::Foundation::HANDLE::default();
    // SAFETY: `token_raw` is a valid out pointer and `process` is a live handle.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token_raw) }.ok()?;
    let token = OwnedHandle::new(token_raw)?;

    // 512 bytes is ample for TOKEN_MANDATORY_LABEL plus a maximal SID.
    let mut buffer = [0u64; 64];
    let mut returned = 0u32;
    let byte_len = u32::try_from(core::mem::size_of_val(&buffer)).ok()?;
    // SAFETY: `buffer` is writable for `byte_len` bytes and `returned` is a
    // valid out pointer for the required length.
    unsafe {
        GetTokenInformation(
            token.raw(),
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr().cast()),
            byte_len,
            &mut returned,
        )
    }
    .ok()?;

    // SAFETY: On success the buffer begins with a TOKEN_MANDATORY_LABEL.
    let label = unsafe { &*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>() };
    let sid = label.Label.Sid;
    // SAFETY: The SID pointer belongs to the token information buffer, which is
    // still alive for the duration of this function.
    let sub_authority_count = unsafe { *GetSidSubAuthorityCount(sid) };
    if sub_authority_count == 0 {
        return None;
    }
    let index = u32::from(sub_authority_count - 1);
    // SAFETY: The index is within the SID's sub-authority array.
    let rid = unsafe { *GetSidSubAuthority(sid, index) };
    Some(rid)
}

fn is_protected_process(process: windows::Win32::Foundation::HANDLE) -> bool {
    let mut info = PROCESS_PROTECTION_LEVEL_INFORMATION::default();
    let size =
        u32::try_from(core::mem::size_of::<PROCESS_PROTECTION_LEVEL_INFORMATION>()).unwrap_or(0);
    // SAFETY: `info` is a valid out buffer of `size` bytes.
    let ok = unsafe {
        GetProcessInformation(
            process,
            ProcessProtectionLevelInfo,
            (&raw mut info).cast(),
            size,
        )
    };
    ok.is_ok() && info.ProtectionLevel != PROTECTION_LEVEL_NONE
}

/// Returns whether `hwnd` is a visible foreground window covering its monitor
/// without standard caption chrome.
#[must_use]
pub(crate) fn is_fullscreen_exclusive(hwnd: HWND) -> bool {
    // SAFETY: GetForegroundWindow has no preconditions.
    let foreground = unsafe { GetForegroundWindow() };
    if foreground != hwnd {
        return false;
    }
    // SAFETY: IsWindowVisible takes a valid window handle.
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return false;
    }
    let mut window_rect = RECT::default();
    // SAFETY: `window_rect` is a valid out pointer.
    if unsafe { GetWindowRect(hwnd, &mut window_rect) }.is_err() {
        return false;
    }
    // SAFETY: MonitorFromWindow returns the nearest monitor for any window.
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_invalid() {
        return false;
    }
    let mut monitor_info = MONITORINFO {
        cbSize: u32::try_from(core::mem::size_of::<MONITORINFO>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY: `monitor_info` is a valid MONITORINFO out buffer.
    if !unsafe { GetMonitorInfoW(monitor, &mut monitor_info) }.as_bool() {
        return false;
    }
    let mon = monitor_info.rcMonitor;
    let covers_monitor = window_rect.left <= mon.left
        && window_rect.top <= mon.top
        && window_rect.right >= mon.right
        && window_rect.bottom >= mon.bottom;
    if !covers_monitor {
        return false;
    }
    // SAFETY: GWL_STYLE is a documented index and `hwnd` is a valid window.
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    let is_popup = (style & WS_POPUP.0) != 0;
    let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
    is_popup || !has_caption
}
