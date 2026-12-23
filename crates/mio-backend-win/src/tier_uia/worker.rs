//! Dedicated COM MTA worker loop for UI Automation commands.

use std::sync::mpsc;

use mio_core::BackendError;
use windows::core::Interface;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, IUIAutomation2};

use super::{actions, inspect, UiaCommand};
use crate::raii::ComMtaGuard;

/// Serializes UIA engine creation because concurrent CUIAutomation
/// initialization can transiently fail inside `CreateCacheRequest`.
static INIT_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

pub(super) fn worker_main(
    timeout_ms: u32,
    rx: mpsc::Receiver<UiaCommand>,
    init_tx: mpsc::SyncSender<Result<(), BackendError>>,
) {
    let Some(_com) = ComMtaGuard::init_mta() else {
        let _ = init_tx.send(Err(BackendError::Fault(
            "CoInitializeEx(MTA) failed for UIA worker".to_owned(),
        )));
        return;
    };
    let init_guard = INIT_LOCK.lock();
    // SAFETY: CoCreateInstance runs on a COM-initialized MTA thread and
    // returns a reference-counted `IUIAutomation`.
    let automation: IUIAutomation =
        match unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) } {
            Ok(automation) => automation,
            Err(err) => {
                let _ = init_tx.send(Err(BackendError::Fault(format!(
                    "CoCreateInstance(CUIAutomation) failed: {err}"
                ))));
                return;
            }
        };
    if let Ok(automation2) = automation.cast::<IUIAutomation2>() {
        // SAFETY: Cap the transaction timeout so a hung app cannot stall for 20s.
        let _ = unsafe { automation2.SetTransactionTimeout(timeout_ms) };
    }
    let cache_request = match inspect::build_cache_request(&automation) {
        Ok(request) => request,
        Err(err) => {
            let _ = init_tx.send(Err(BackendError::Fault(format!(
                "UIA cache request setup failed: {err}"
            ))));
            return;
        }
    };
    drop(init_guard);
    let _ = init_tx.send(Ok(()));

    while let Ok(command) = rx.recv() {
        match command {
            UiaCommand::Shutdown => break,
            UiaCommand::InvokeAtPoint { px, py, reply } => {
                let _ = reply.send(actions::invoke_at_point(&automation, px, py));
            }
            UiaCommand::SetValueAtPoint {
                px,
                py,
                text,
                replace,
                reply,
            } => {
                let _ = reply.send(actions::set_value_at_point(
                    &automation,
                    px,
                    py,
                    &text,
                    replace,
                ));
            }
            UiaCommand::ToggleAtPoint { px, py, reply } => {
                let _ = reply.send(actions::toggle_at_point(&automation, px, py));
            }
            UiaCommand::ScrollAtPoint {
                px,
                py,
                dx,
                dy,
                reply,
            } => {
                let _ = reply.send(actions::scroll_at_point(&automation, px, py, dx, dy));
            }
            UiaCommand::SemanticAction {
                hwnd,
                px,
                py,
                action,
                locator,
                reply,
            } => {
                let _ = reply.send(actions::semantic_action(
                    &automation,
                    hwnd,
                    px,
                    py,
                    action,
                    &locator,
                ));
            }
            UiaCommand::InspectWindow {
                hwnd,
                max_depth,
                max_elements,
                reply,
            } => {
                let _ = reply.send(inspect::inspect_window(
                    &automation,
                    &cache_request,
                    hwnd,
                    max_depth,
                    max_elements,
                ));
            }
        }
    }
}
