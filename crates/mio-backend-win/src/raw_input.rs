//! Passive Raw Input human-activity watcher and global emergency hotkey.
//!
//! The watcher uses `RegisterRawInputDevices` with `RIDEV_INPUTSINK` on a
//! message-only window. It never blocks, intercepts, or injects physical input.

#![cfg(windows)]

mod input;
mod window;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use mio_core::BackendError;
use mio_proto::HumanActivityKind;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use crate::raii::u64_to_hwnd;

/// High-priority event emitted by the passive human-input watcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HumanWatcherEvent {
    /// Physical pointer or keyboard activity was observed.
    Activity {
        /// Kind of physical input device.
        kind: HumanActivityKind,
        /// Screen-space X at the time of the event.
        x: i32,
        /// Screen-space Y at the time of the event.
        y: i32,
    },
    /// The global emergency kill-switch hotkey was pressed.
    EmergencyStopHotkey,
    /// The display topology or per-monitor DPI changed.
    DisplayTopologyChanged,
}

/// Dedicated passive Raw Input watcher thread.
#[derive(Debug)]
pub struct HumanWatcher {
    hwnd: Arc<AtomicU64>,
    thread: Option<JoinHandle<()>>,
}

impl HumanWatcher {
    /// Starts a watcher and creates a receiver for its events.
    pub fn spawn(
        last_human_input_ns: Arc<AtomicU64>,
    ) -> Result<(Self, UnboundedReceiver<HumanWatcherEvent>), BackendError> {
        let (events_tx, events_rx) = tokio::sync::mpsc::unbounded_channel();
        let watcher = Self::start(last_human_input_ns, events_tx)?;
        Ok((watcher, events_rx))
    }

    /// Starts a watcher that forwards events to an existing sender.
    pub fn start(
        last_human_input_ns: Arc<AtomicU64>,
        events: UnboundedSender<HumanWatcherEvent>,
    ) -> Result<Self, BackendError> {
        let hwnd_slot = Arc::new(AtomicU64::new(0));
        let thread_hwnd = Arc::clone(&hwnd_slot);
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), BackendError>>(1);
        let thread = thread::Builder::new()
            .name("mio-human-watcher".to_owned())
            .spawn(move || window::run_watcher(last_human_input_ns, events, thread_hwnd, init_tx))
            .map_err(|err| BackendError::Fault(format!("spawn human watcher failed: {err}")))?;

        match init_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self {
                hwnd: hwnd_slot,
                thread: Some(thread),
            }),
            Ok(Err(err)) => Err(err),
            Err(err) => Err(BackendError::Fault(format!(
                "human watcher failed to initialize: {err}"
            ))),
        }
    }

    /// Alias for [`Self::start`].
    pub fn new(
        last_human_input_ns: Arc<AtomicU64>,
        events: UnboundedSender<HumanWatcherEvent>,
    ) -> Result<Self, BackendError> {
        Self::start(last_human_input_ns, events)
    }
}

impl Drop for HumanWatcher {
    fn drop(&mut self) {
        let raw = self.hwnd.swap(0, Ordering::AcqRel);
        if let Some(hwnd) = u64_to_hwnd(raw) {
            input::post_quit(hwnd);
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}
