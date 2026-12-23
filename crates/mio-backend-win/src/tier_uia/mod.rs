//! Dedicated COM MTA worker for UI Automation semantic actions.
//!
//! All UIA calls run on one worker thread with an explicit transaction
//! timeout so an unresponsive target application cannot stall dispatch.

#![cfg(windows)]

mod actions;
mod control_types;
mod inspect;
mod locator;
mod worker;

use std::fmt;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use mio_core::BackendError;
use mio_proto::{SemanticActionKind, UiElementInfo};

pub use locator::{parse_locator, LocatorKind};

type UiaReply<T> = Sender<Result<T, String>>;

enum UiaCommand {
    InvokeAtPoint {
        px: i32,
        py: i32,
        reply: UiaReply<()>,
    },
    SetValueAtPoint {
        px: i32,
        py: i32,
        text: String,
        replace: bool,
        reply: UiaReply<()>,
    },
    ToggleAtPoint {
        px: i32,
        py: i32,
        reply: UiaReply<()>,
    },
    ScrollAtPoint {
        px: i32,
        py: i32,
        dx: f32,
        dy: f32,
        reply: UiaReply<()>,
    },
    SemanticAction {
        hwnd: Option<u64>,
        px: i32,
        py: i32,
        action: SemanticActionKind,
        locator: Vec<u8>,
        reply: UiaReply<()>,
    },
    InspectWindow {
        hwnd: u64,
        max_depth: u8,
        max_elements: u16,
        reply: UiaReply<Vec<UiElementInfo>>,
    },
    Shutdown,
}

/// Handle to the dedicated UIA worker thread.
pub(crate) struct UiaWorker {
    tx: Sender<UiaCommand>,
    wait_timeout: Duration,
    join: Option<JoinHandle<()>>,
}

impl fmt::Debug for UiaWorker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UiaWorker")
            .field("wait_timeout", &self.wait_timeout)
            .finish_non_exhaustive()
    }
}

impl UiaWorker {
    /// Spawns the worker and initializes `IUIAutomation` on a COM MTA thread.
    pub(crate) fn new(transaction_timeout_ms: u32) -> Result<Self, BackendError> {
        let timeout_ms = transaction_timeout_ms.max(50);
        let (tx, rx) = mpsc::channel::<UiaCommand>();
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), BackendError>>(1);
        let join = thread::Builder::new()
            .name("mio-uia-worker".to_owned())
            .spawn(move || worker::worker_main(timeout_ms, rx, init_tx))
            .map_err(|err| BackendError::Fault(format!("spawn UIA worker failed: {err}")))?;

        match init_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self {
                tx,
                wait_timeout: Duration::from_millis(u64::from(timeout_ms) + 750),
                join: Some(join),
            }),
            Ok(Err(err)) => Err(err),
            Err(err) => Err(BackendError::Fault(format!(
                "UIA worker failed to initialize: {err}"
            ))),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn invoke_at_point(&self, px: i32, py: i32) -> Result<(), BackendError> {
        self.run(|reply| UiaCommand::InvokeAtPoint { px, py, reply })
    }

    pub(crate) fn set_value_at_point(
        &self,
        px: i32,
        py: i32,
        text: &str,
        replace: bool,
    ) -> Result<(), BackendError> {
        let text = text.to_owned();
        self.run(move |reply| UiaCommand::SetValueAtPoint {
            px,
            py,
            text,
            replace,
            reply,
        })
    }

    #[allow(dead_code)]
    pub(crate) fn toggle_at_point(&self, px: i32, py: i32) -> Result<(), BackendError> {
        self.run(|reply| UiaCommand::ToggleAtPoint { px, py, reply })
    }

    #[allow(dead_code)]
    pub(crate) fn scroll_at_point(
        &self,
        px: i32,
        py: i32,
        dx: f32,
        dy: f32,
    ) -> Result<(), BackendError> {
        self.run(|reply| UiaCommand::ScrollAtPoint {
            px,
            py,
            dx,
            dy,
            reply,
        })
    }

    pub(crate) fn semantic_action(
        &self,
        hwnd: Option<u64>,
        px: i32,
        py: i32,
        action: SemanticActionKind,
        locator: &[u8],
    ) -> Result<(), BackendError> {
        let locator = locator.to_vec();
        self.run(move |reply| UiaCommand::SemanticAction {
            hwnd,
            px,
            py,
            action,
            locator,
            reply,
        })
    }

    pub(crate) fn inspect_window(
        &self,
        hwnd: u64,
        max_depth: u8,
        max_elements: u16,
    ) -> Result<Vec<UiElementInfo>, BackendError> {
        self.run(move |reply| UiaCommand::InspectWindow {
            hwnd,
            max_depth,
            max_elements,
            reply,
        })
    }

    fn run<T, F>(&self, build: F) -> Result<T, BackendError>
    where
        F: FnOnce(UiaReply<T>) -> UiaCommand,
    {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(build(reply_tx))
            .map_err(|_| BackendError::Fault("UIA worker is not running".to_owned()))?;
        match reply_rx.recv_timeout(self.wait_timeout) {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(message)) => Err(BackendError::Fault(message)),
            Err(_) => Err(BackendError::Fault(
                "UIA command timed out waiting for worker".to_owned(),
            )),
        }
    }
}

impl Drop for UiaWorker {
    fn drop(&mut self) {
        let _ = self.tx.send(UiaCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
