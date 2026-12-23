//! Tier 4 opt-in cooperative serialized `SendInput` fallback.

#![cfg(windows)]

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use mio_core::BackendError;
use mio_proto::{KeyState, ScrollUnit};
use parking_lot::Mutex;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY,
};

use crate::hid_map::WinKeyMapping;

/// One prepared foreground input action for the serialized fallback.
#[derive(Debug, Clone)]
pub(crate) enum SendAction {
    Scroll {
        dx: f32,
        dy: f32,
        unit: ScrollUnit,
    },
    Key {
        mapping: WinKeyMapping,
        state: KeyState,
    },
    Text(String),
}

/// Cooperative serialized `SendInput` executor gated by human activity.
#[derive(Debug)]
pub(crate) struct SerializedFallback {
    lock: Mutex<()>,
    last_human_input_ns: Arc<AtomicU64>,
    human_idle_threshold_ms: u64,
}

impl SerializedFallback {
    pub(crate) fn new(last_human_input_ns: Arc<AtomicU64>, human_idle_threshold_ms: u64) -> Self {
        Self {
            lock: Mutex::new(()),
            last_human_input_ns,
            human_idle_threshold_ms,
        }
    }

    /// Executes prepared actions while holding the global micro-transaction lock.
    ///
    /// When `force` is false, execution aborts if physical human activity was
    /// observed within `human_idle_threshold_ms`. Release paths pass `force`
    /// so dead-man cleanup can never leave inputs stuck.
    pub(crate) fn execute(&self, actions: &[SendAction], force: bool) -> Result<(), BackendError> {
        if actions.is_empty() {
            return Ok(());
        }
        let _guard = self.lock.lock();
        if !force && !self.human_is_idle() {
            return Err(BackendError::Fault(
                "serialized fallback aborted: human activity within idle threshold".to_owned(),
            ));
        }

        let inputs = build_inputs(actions);
        if inputs.is_empty() {
            return Ok(());
        }
        let cbsize = i32::try_from(core::mem::size_of::<INPUT>())
            .map_err(|_| BackendError::Fault("INPUT size overflow".to_owned()))?;
        // SAFETY: `inputs` is a contiguous, correctly sized INPUT slice.
        let sent = unsafe { SendInput(&inputs, cbsize) };
        let expected = u32::try_from(inputs.len()).unwrap_or(u32::MAX);
        if sent != expected {
            return Err(BackendError::Fault(format!(
                "SendInput inserted {sent} of {expected} inputs"
            )));
        }

        // Re-check after the call so a co-resident human event aborts future work.
        if !force && !self.human_is_idle() {
            return Err(BackendError::Fault(
                "serialized fallback yielded after human activity".to_owned(),
            ));
        }
        Ok(())
    }

    fn human_is_idle(&self) -> bool {
        let threshold_ns = self.human_idle_threshold_ms.saturating_mul(1_000_000);
        let last = self.last_human_input_ns.load(Ordering::Acquire);
        if last == 0 || threshold_ns == 0 {
            return true;
        }
        crate::now_ns().saturating_sub(last) >= threshold_ns
    }
}

fn build_inputs(actions: &[SendAction]) -> Vec<INPUT> {
    let mut inputs = Vec::new();
    for action in actions {
        match action {
            SendAction::Scroll { dx, dy, unit } => {
                let scale = match unit {
                    ScrollUnit::Lines => 120.0,
                    ScrollUnit::Pixels => 1.0,
                };
                let vertical = (dy * scale).round() as i32;
                let horizontal = (dx * scale).round() as i32;
                if vertical != 0 {
                    inputs.push(mouse_input(0, 0, vertical as u32, MOUSEEVENTF_WHEEL.0));
                }
                if horizontal != 0 {
                    inputs.push(mouse_input(0, 0, horizontal as u32, MOUSEEVENTF_HWHEEL.0));
                }
            }
            SendAction::Key { mapping, state } => {
                let mut flags = 0u32;
                if mapping.extended {
                    flags |= KEYEVENTF_EXTENDEDKEY.0;
                }
                if matches!(state, KeyState::Up) {
                    flags |= KEYEVENTF_KEYUP.0;
                }
                inputs.push(key_input(VIRTUAL_KEY(mapping.vk), mapping.scan_code, flags));
            }
            SendAction::Text(text) => {
                for unit in text.encode_utf16() {
                    inputs.push(key_input(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE.0));
                    inputs.push(key_input(
                        VIRTUAL_KEY(0),
                        unit,
                        KEYEVENTF_UNICODE.0 | KEYEVENTF_KEYUP.0,
                    ));
                }
            }
        }
    }
    inputs
}

fn mouse_input(dx: i32, dy: i32, mouse_data: u32, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: mouse_data,
                dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS(flags),
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn key_input(vk: VIRTUAL_KEY, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: KEYBD_EVENT_FLAGS(flags),
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
