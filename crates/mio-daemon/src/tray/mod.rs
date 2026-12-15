//! Pure-Win32 system tray icon (`Shell_NotifyIconW`) and context menu.

#![cfg(windows)]
#![deny(unsafe_op_in_unsafe_fn)]

mod menu;
mod window;

use std::io;
use std::mem::size_of;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIM_DELETE, NOTIFYICONDATAW};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

use self::menu::{u64_to_hwnd, TRAY_ICON_ID, WM_TRAY_REFRESH};

/// User action chosen from the Windows system tray context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    /// Halts all seats immediately (`EmergencyStop`).
    EmergencyStop,
    /// Resumes yielded seats after an emergency stop.
    ResumeSeats,
    /// Toggles overlay visibility / pause state.
    ToggleOverlay,
    /// Requests graceful daemon shutdown.
    Quit,
}

/// RAII handle to the background Win32 system tray thread.
#[derive(Debug)]
pub struct SystemTray {
    hwnd: Arc<AtomicU64>,
    active_seats: Arc<AtomicU32>,
    thread: Option<JoinHandle<()>>,
}

impl SystemTray {
    /// Starts the tray thread and returns its command receiver.
    pub fn spawn() -> io::Result<(Self, UnboundedReceiver<TrayCommand>)> {
        let (events, receiver) = tokio::sync::mpsc::unbounded_channel();
        Ok((Self::launch(events)?, receiver))
    }

    /// Starts the tray thread forwarding commands to `events`.
    pub fn start(events: UnboundedSender<TrayCommand>) -> io::Result<Self> {
        Self::launch(events)
    }

    fn launch(events: UnboundedSender<TrayCommand>) -> io::Result<Self> {
        let hwnd = Arc::new(AtomicU64::new(0));
        let active_seats = Arc::new(AtomicU32::new(0));
        let thread_hwnd = Arc::clone(&hwnd);
        let thread_active = Arc::clone(&active_seats);
        let (init_tx, init_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
        let thread = thread::Builder::new()
            .name("mio-tray".to_owned())
            .spawn(move || window::run_tray(events, thread_active, thread_hwnd, init_tx))
            .map_err(io::Error::other)?;
        match init_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self {
                hwnd,
                active_seats,
                thread: Some(thread),
            }),
            Ok(Err(err)) => Err(io::Error::other(err)),
            Err(err) => Err(io::Error::other(format!("tray init failed: {err}"))),
        }
    }

    /// Updates the tray tooltip with the live active-seat count.
    pub fn set_active_seats(&self, count: usize) {
        let next = u32::try_from(count).unwrap_or(u32::MAX);
        if self.active_seats.swap(next, Ordering::AcqRel) == next {
            return;
        }
        if let Some(hwnd) = u64_to_hwnd(self.hwnd.load(Ordering::Acquire)) {
            // SAFETY: Posting WM_TRAY_REFRESH to our live tray window is safe.
            let _ = unsafe { PostMessageW(hwnd, WM_TRAY_REFRESH, WPARAM(0), LPARAM(0)) };
        }
    }
}

impl Drop for SystemTray {
    fn drop(&mut self) {
        if let Some(hwnd) = u64_to_hwnd(self.hwnd.swap(0, Ordering::AcqRel)) {
            let data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: TRAY_ICON_ID,
                ..Default::default()
            };
            // SAFETY: Removes our tray icon and requests tray message-loop exit.
            let _ = unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0))
            };
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}
