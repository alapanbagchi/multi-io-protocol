//! Bounded per-window and per-process policy caches for fast dispatch paths.

#![cfg(windows)]

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::Foundation::HWND;

use crate::policy_probe::{is_fullscreen_exclusive, query_pid_security};
use crate::raii::hwnd_to_u64;
use crate::windows::window_pid;

const MAX_PID_ENTRIES: usize = 256;
const MAX_HWND_ENTRIES: usize = 512;
const HWND_SECURITY_TTL: Duration = Duration::from_millis(250);

/// Cached per-process security metadata, immutable for a live PID.
#[derive(Debug, Clone, Default)]
pub(crate) struct PidSecurity {
    pub(crate) is_protected: bool,
    pub(crate) is_elevated: bool,
    pub(crate) process_name: String,
}

#[derive(Debug, Clone, Copy)]
struct HwndSecurity {
    is_protected_or_elevated: bool,
    checked_at: Instant,
}

#[derive(Debug, Default)]
struct PolicyCache {
    pids: Mutex<HashMap<u32, PidSecurity>>,
    hwnds: Mutex<HashMap<u64, HwndSecurity>>,
}

fn cache() -> &'static PolicyCache {
    static CACHE: OnceLock<PolicyCache> = OnceLock::new();
    CACHE.get_or_init(PolicyCache::default)
}

/// Returns cached security metadata for `pid`, querying only on a miss.
#[must_use]
pub(crate) fn pid_security(pid: u32) -> PidSecurity {
    let cache = cache();
    {
        let pids = cache.pids.lock();
        if let Some(found) = pids.get(&pid) {
            return found.clone();
        }
    }
    let queried = query_pid_security(pid);
    let mut pids = cache.pids.lock();
    if pids.len() >= MAX_PID_ENTRIES {
        pids.clear();
    }
    pids.insert(pid, queried.clone());
    queried
}

/// Returns whether policy must block input to `hwnd`, using bounded caches.
#[must_use]
pub(crate) fn is_hwnd_security_blocked_fast(hwnd: HWND) -> bool {
    if is_fullscreen_exclusive(hwnd) {
        return true;
    }
    let key = hwnd_to_u64(hwnd);
    {
        let hwnds = cache().hwnds.lock();
        if let Some(entry) = hwnds.get(&key) {
            if entry.checked_at.elapsed() < HWND_SECURITY_TTL {
                return entry.is_protected_or_elevated;
            }
        }
    }
    let blocked = match window_pid(hwnd) {
        Some(pid) => {
            let security = pid_security(pid);
            security.is_protected || security.is_elevated
        }
        None => false,
    };
    let mut hwnds = cache().hwnds.lock();
    if hwnds.len() >= MAX_HWND_ENTRIES {
        hwnds.clear();
    }
    hwnds.insert(
        key,
        HwndSecurity {
            is_protected_or_elevated: blocked,
            checked_at: Instant::now(),
        },
    );
    blocked
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{GetDesktopWindow, GetForegroundWindow};

    use super::is_hwnd_security_blocked_fast;
    use crate::policy_probe::{probe_hwnd_security, security_blocked};

    #[test]
    fn fast_block_check_matches_full_probe_on_live_window() {
        // SAFETY: No preconditions; returns the current foreground window or NULL.
        let foreground = unsafe { GetForegroundWindow() };
        let hwnd = if foreground.is_invalid() {
            // SAFETY: No preconditions; returns the desktop window handle.
            unsafe { GetDesktopWindow() }
        } else {
            foreground
        };
        assert!(!hwnd.is_invalid(), "expected a live test window");
        let full = security_blocked(&probe_hwnd_security(hwnd));
        let fast = is_hwnd_security_blocked_fast(hwnd);
        assert_eq!(fast, full, "cached fast path diverged from full probe");
        assert_eq!(
            is_hwnd_security_blocked_fast(hwnd),
            full,
            "cached hit diverged from full probe"
        );
    }
}
