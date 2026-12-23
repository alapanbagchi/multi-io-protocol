//! Event-driven Win32 wake thread for shared-memory ring events.

#![cfg(windows)]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use parking_lot::{Condvar, Mutex};
use tokio::sync::mpsc::UnboundedSender;
use windows::Win32::Foundation::{HANDLE, WAIT_FAILED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE};

use crate::raii::OwnedHandle;

const MAX_WAIT_HANDLES: usize = 64;
/// Maximum slot events that fit alongside the control event in one wait.
pub(super) const MAX_WAIT_EVENTS: usize = MAX_WAIT_HANDLES - 1;

#[derive(Debug)]
struct WakeState {
    wake_tx: Arc<Mutex<Option<UnboundedSender<()>>>>,
    events: Mutex<Vec<Arc<RingEvent>>>,
    control: OwnedHandle,
    shutdown: AtomicBool,
    requested: AtomicU64,
    completed: Mutex<u64>,
    ack: Condvar,
}

/// Shared handle to a Win32 auto-reset ring signal event.
#[derive(Debug)]
pub(super) struct RingEvent(OwnedHandle);

impl RingEvent {
    pub(super) fn new(handle: OwnedHandle) -> Self {
        Self(handle)
    }

    pub(super) fn raw(&self) -> HANDLE {
        self.0.raw()
    }
}

// SAFETY: `RingEvent` wraps a process-wide Win32 event handle. Event waits and
// `SetEvent` are thread-safe, and the handle closes only when the last `Arc` drops.
unsafe impl Send for RingEvent {}
unsafe impl Sync for RingEvent {}

// SAFETY: `OwnedHandle` wraps a process-wide Win32 event handle. Event waits
// and `SetEvent` are thread-safe, `WakeState`'s mutable fields use locks and
// atomics, and the handle is closed only after the waiter thread is joined.
unsafe impl Send for WakeState {}
// SAFETY: Same shared state and handle-ownership guarantees as the Send impl above.
unsafe impl Sync for WakeState {}

/// Owns the dedicated OS waiter thread and its auto-reset control event.
#[derive(Debug)]
pub(crate) struct ShmWakeThread {
    state: Arc<WakeState>,
    join: Option<JoinHandle<()>>,
}

impl ShmWakeThread {
    /// Starts the waiter thread when a Win32 control event can be created.
    pub(crate) fn start(wake_tx: Arc<Mutex<Option<UnboundedSender<()>>>>) -> Option<Self> {
        // SAFETY: Creates an unnamed auto-reset event with no security attributes.
        let control = unsafe { CreateEventW(None, false, false, None) }.ok()?;
        let control = OwnedHandle::new(control)?;
        let state = Arc::new(WakeState {
            wake_tx,
            events: Mutex::new(Vec::new()),
            control,
            shutdown: AtomicBool::new(false),
            requested: AtomicU64::new(0),
            completed: Mutex::new(0),
            ack: Condvar::new(),
        });
        let thread_state = Arc::clone(&state);
        let join = thread::Builder::new()
            .name("mio-shm-wake".to_owned())
            .spawn(move || waiter_loop(&thread_state))
            .ok()?;
        Some(Self {
            state,
            join: Some(join),
        })
    }

    /// Replaces the watched slot event list and wakes the waiter to rebuild.
    pub(crate) fn update_events(&self, events: Vec<Arc<RingEvent>>) {
        *self.state.events.lock() = events;
        let target = self.state.requested.fetch_add(1, Ordering::AcqRel) + 1;
        self.signal_control();
        let mut completed = self.state.completed.lock();
        while *completed < target {
            self.state.ack.wait(&mut completed);
        }
    }

    fn signal_control(&self) {
        // SAFETY: `control` is a live owned handle for the shared state lifetime.
        let _ = unsafe { SetEvent(self.state.control.raw()) };
    }

    /// Signals shutdown and joins the waiter thread.
    pub(crate) fn shutdown(&mut self) {
        self.state.shutdown.store(true, Ordering::Release);
        self.signal_control();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for ShmWakeThread {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn waiter_loop(state: &WakeState) {
    let control = state.control.raw();
    let mut snapshot: Vec<Arc<RingEvent>> = Vec::new();
    loop {
        if state.shutdown.load(Ordering::Acquire) {
            break;
        }
        let mut handles = Vec::with_capacity(snapshot.len() + 1);
        handles.push(control);
        handles.extend(snapshot.iter().map(|event| event.raw()));
        // SAFETY: every handle stays live for the wait: the control event is
        // owned by `state` and slot events are held by `snapshot`.
        let result = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        if state.shutdown.load(Ordering::Acquire) {
            break;
        }
        if result == WAIT_FAILED {
            thread::sleep(Duration::from_millis(1));
            snapshot = state.events.lock().clone();
            continue;
        }
        let index = result.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if index == 0 {
            snapshot = state.events.lock().clone();
            let done = state.requested.load(Ordering::Acquire);
            let mut completed = state.completed.lock();
            if *completed < done {
                *completed = done;
                state.ack.notify_all();
            }
        } else if index < handles.len() {
            if let Some(tx) = state.wake_tx.lock().as_ref() {
                let _ = tx.send(());
            }
        }
    }
}
