//! Windows 10/11 zero-invasion tiered input delivery and Raw Input watcher backend.
//!
//! The backend strictly uses documented user-mode Windows APIs:
//! * Passive Raw Input human observation (`RIDEV_INPUTSINK`, no hooks).
//! * COM MTA UI Automation with bounded transaction timeouts (Tier 2).
//! * Synthetic touch pointer injection plus targeted `PostMessageW` (Tier 3).
//! * Opt-in, human-idle-gated cooperative `SendInput` (Tier 4).
//! * Chrome DevTools Protocol bridge for Chromium/Electron targets (Tier 2).
//!
//! Zero DLL injection, zero `SetWindowsHookEx` hooks, and zero kernel drivers
//! are used anywhere in this crate.

#![deny(unsafe_op_in_unsafe_fn)]
#![cfg_attr(not(windows), allow(dead_code))]

mod hid_map;

#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod monitors;
#[cfg(windows)]
mod policy_cache;
#[cfg(windows)]
mod policy_probe;
#[cfg(windows)]
mod raii;
#[cfg(windows)]
mod raw_input;
#[cfg(windows)]
mod router;
#[cfg(windows)]
mod shm_ring;
#[cfg(windows)]
mod tier_cdp;
#[cfg(windows)]
mod tier_serialized;
#[cfg(windows)]
mod tier_synthetic;
#[cfg(windows)]
mod tier_uia;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
mod workspaces;

pub use hid_map::{hid_to_cdp_code, hid_to_win_key, WinKeyMapping};

#[cfg(windows)]
pub use monitors::{
    enable_per_monitor_dpi_awareness, enumerate_regions, physical_to_normalized,
    physical_to_region, region_to_physical,
};
#[cfg(windows)]
pub use policy_probe::probe_hwnd_security;
#[cfg(windows)]
pub use raw_input::{HumanWatcher, HumanWatcherEvent};
#[cfg(windows)]
pub use router::{WindowsBackend, WindowsBackendConfig};
#[cfg(windows)]
pub use shm_ring::shm_record_to_input_op;
#[cfg(windows)]
pub use tier_uia::{parse_locator, LocatorKind};
pub use windows::{enumerate_windows, window_from_physical_point};

/// Returns a process-monotonic nanosecond timestamp starting at 1.
///
/// `0` means no human input has been observed yet, and the value is immune to
/// wall-clock or NTP adjustments.
pub(crate) fn now_ns() -> u64 {
    use std::sync::OnceLock;
    use std::time::Instant;

    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    let elapsed_ns = start.elapsed().as_nanos();
    u64::try_from(elapsed_ns)
        .unwrap_or(u64::MAX)
        .saturating_add(1)
}
