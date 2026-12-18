//! Per-seat Windows lock-free SPSC shared-memory input rings.

#![cfg(windows)]

use std::collections::HashMap;
use std::sync::Arc;

use mio_core::BackendError;
use mio_proto::{ShmInputRecord, ShmRingReady};
use parking_lot::Mutex;
use tokio::sync::mpsc::UnboundedSender;

mod convert;
mod slot;
mod waiter;
pub use convert::shm_record_to_input_op;
use slot::ShmRingSlot;
use waiter::{RingEvent, ShmWakeThread, MAX_WAIT_EVENTS};

/// Manager of per-seat shared-memory rings and wake events.
#[derive(Debug)]
pub(crate) struct ShmRingManager {
    slots: Mutex<HashMap<u32, ShmRingSlot>>,
    wake_tx: Arc<Mutex<Option<UnboundedSender<()>>>>,
    waiter: Option<ShmWakeThread>,
}

impl Default for ShmRingManager {
    fn default() -> Self {
        let wake_tx = Arc::new(Mutex::new(None));
        Self {
            slots: Mutex::new(HashMap::new()),
            wake_tx: Arc::clone(&wake_tx),
            waiter: ShmWakeThread::start(wake_tx),
        }
    }
}

impl ShmRingManager {
    pub(crate) fn set_wake_sender(&self, tx: UnboundedSender<()>) {
        *self.wake_tx.lock() = Some(tx);
    }

    pub(crate) fn open_ring(
        &self,
        seat_id: u32,
        capacity: u32,
    ) -> Result<ShmRingReady, BackendError> {
        let slot = ShmRingSlot::open(seat_id, capacity)?;
        let ready = slot.ready();
        let mut slots = self.slots.lock();
        slots.insert(seat_id, slot);
        self.refresh_wake_events(&slots);
        Ok(ready)
    }

    #[allow(dead_code)]
    pub(crate) fn drain_seat(&self, seat_id: u32) -> Vec<ShmInputRecord> {
        let slots = self.slots.lock();
        slots
            .get(&seat_id)
            .map_or_else(Vec::new, ShmRingSlot::drain)
    }

    pub(crate) fn drain_all(&self) -> Vec<(u32, ShmInputRecord)> {
        let slots = self.slots.lock();
        let mut keys: Vec<u32> = slots.keys().copied().collect();
        keys.sort_unstable();
        let mut out = Vec::new();
        for key in keys {
            if let Some(slot) = slots.get(&key) {
                for record in slot.drain() {
                    out.push((key, record));
                }
            }
        }
        out
    }

    pub(crate) fn remove_seat(&self, seat_id: u32) {
        let mut slots = self.slots.lock();
        let removed = slots.remove(&seat_id);
        drop(removed);
        self.refresh_wake_events(&slots);
    }

    fn refresh_wake_events(&self, slots: &HashMap<u32, ShmRingSlot>) {
        let Some(waiter) = self.waiter.as_ref() else {
            return;
        };
        let mut keyed: Vec<(u32, Arc<RingEvent>)> =
            slots.iter().map(|(id, slot)| (*id, slot.event())).collect();
        keyed.sort_unstable_by_key(|(id, _)| *id);
        let events = keyed
            .into_iter()
            .take(MAX_WAIT_EVENTS)
            .map(|(_, event)| event)
            .collect();
        waiter.update_events(events);
    }
}

impl Drop for ShmRingManager {
    fn drop(&mut self) {
        if let Some(mut waiter) = self.waiter.take() {
            waiter.shutdown();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows::core::HSTRING;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};

    use super::ShmRingManager;

    #[test]
    fn ring_event_wakes_tokio_receiver_and_shutdown_joins() {
        let manager = ShmRingManager::default();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        manager.set_wake_sender(tx);
        let ready = manager.open_ring(7, 8).expect("ring opens");
        let event_name = HSTRING::from(format!("{}-evt", ready.shm_descriptor));
        // SAFETY: opens the named ring signal event created by the manager.
        let event =
            unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &event_name) }.expect("event opens");

        // Give the waiter thread time to rebuild its handle list and block.
        std::thread::sleep(Duration::from_millis(5));
        let signaled_at = Instant::now();
        // SAFETY: `event` is a valid client event handle owned by this test.
        unsafe { SetEvent(event) }.expect("SetEvent");
        rx.blocking_recv().expect("wake notification");
        let elapsed = signaled_at.elapsed();
        assert!(elapsed < Duration::from_millis(5), "wake took {elapsed:?}");
        // SAFETY: `event` was opened by this test and is closed once here.
        unsafe {
            let _ = CloseHandle(event);
        }

        let drop_started = Instant::now();
        drop(manager);
        assert!(
            drop_started.elapsed() < Duration::from_millis(500),
            "manager drop did not join promptly"
        );
    }
}
