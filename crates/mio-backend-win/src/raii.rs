//! Small audited RAII wrappers around raw Win32 and COM handles.
//!
//! Every raw OS handle owned by the backend is wrapped here so that handles
//! are released deterministically on every error and unwind path.

#![cfg(windows)]

use core::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::UI::Controls::{
    CreateSyntheticPointerDevice, DestroySyntheticPointerDevice, HSYNTHETICPOINTERDEVICE,
    POINTER_FEEDBACK_NONE,
};
use windows::Win32::UI::WindowsAndMessaging::{POINTER_INPUT_TYPE, PT_TOUCH};

/// Owned Win32 kernel handle closed with `CloseHandle` on drop.
#[derive(Debug)]
pub(crate) struct OwnedHandle(HANDLE);

impl OwnedHandle {
    /// Wraps a raw handle. Returns `None` if the handle is null or `INVALID_HANDLE_VALUE`.
    #[must_use]
    pub(crate) fn new(handle: HANDLE) -> Option<Self> {
        if handle.is_invalid() {
            None
        } else {
            Some(Self(handle))
        }
    }

    /// Returns the raw handle for use with a single documented Win32 call.
    #[must_use]
    pub(crate) const fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is a live owned handle and is closed exactly once here.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Guard that keeps the current thread in a COM multi-threaded apartment.
#[derive(Debug)]
pub(crate) struct ComMtaGuard {
    initialized: bool,
}

impl ComMtaGuard {
    /// Initializes the COM MTA on the calling thread.
    ///
    /// Returns `None` when COM could not be initialized on this thread (for
    /// example, the thread is already initialized in another apartment mode).
    #[must_use]
    pub(crate) fn init_mta() -> Option<Self> {
        // SAFETY: `None` requests no reserved value and `COINIT_MULTITHREADED`
        // is a documented apartment flag. Success (including `S_FALSE`) means
        // this call must be balanced with `CoUninitialize`.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Some(Self { initialized: true })
        } else {
            None
        }
    }
}

impl Drop for ComMtaGuard {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: Balanced one-to-one with the successful CoInitializeEx above.
            unsafe { CoUninitialize() };
        }
    }
}

/// Owned synthetic touch pointer device.
#[derive(Debug)]
pub(crate) struct SyntheticPointerDevice(HSYNTHETICPOINTERDEVICE);

// SAFETY: The synthetic pointer handle is an opaque process-wide Win32 handle.
// Access to the wrapper is serialized by the owning manager's mutex.
unsafe impl Send for SyntheticPointerDevice {}

impl SyntheticPointerDevice {
    /// Creates synthetic touch pointer device supporting up to `max_count` contacts.
    pub(crate) fn create(max_count: u32) -> Result<Self, String> {
        Self::create_with_type(PT_TOUCH, max_count)
    }

    /// Creates a synthetic pointer device of `pointer_type` (e.g. `PT_TOUCH` or `PT_PEN`).
    pub(crate) fn create_with_type(
        pointer_type: POINTER_INPUT_TYPE,
        max_count: u32,
    ) -> Result<Self, String> {
        // SAFETY: `pointer_type` and `POINTER_FEEDBACK_NONE` are documented
        // user-mode constants for `CreateSyntheticPointerDevice`.
        let handle =
            unsafe { CreateSyntheticPointerDevice(pointer_type, max_count, POINTER_FEEDBACK_NONE) }
                .map_err(|err| format!("CreateSyntheticPointerDevice failed: {err}"))?;
        if handle.is_invalid() {
            return Err("CreateSyntheticPointerDevice returned an invalid handle".to_owned());
        }
        Ok(Self(handle))
    }

    /// Returns the raw device handle for `InjectSyntheticPointerInput`.
    #[must_use]
    pub(crate) const fn raw(&self) -> HSYNTHETICPOINTERDEVICE {
        self.0
    }
}

impl Drop for SyntheticPointerDevice {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is a live synthetic pointer device created above
            // and destroyed exactly once here.
            unsafe {
                DestroySyntheticPointerDevice(self.0);
            }
        }
    }
}

/// Converts a window handle into its stable 64-bit identifier representation.
#[must_use]
pub(crate) fn hwnd_to_u64(hwnd: HWND) -> u64 {
    hwnd.0 as usize as u64
}

/// Converts a 64-bit identifier back into a non-null window handle.
#[must_use]
pub(crate) fn u64_to_hwnd(raw: u64) -> Option<HWND> {
    if raw == 0 {
        return None;
    }
    let raw_ptr = usize::try_from(raw).ok()?;
    let hwnd = HWND(raw_ptr as *mut c_void);
    if hwnd.is_invalid() {
        None
    } else {
        Some(hwnd)
    }
}
