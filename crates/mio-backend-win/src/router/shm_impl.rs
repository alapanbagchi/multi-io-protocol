//! Shared-memory ring wiring for [`super::WindowsBackend`].

use mio_core::BackendError;
use mio_proto::{ShmInputRecord, ShmRingReady};

use super::WindowsBackend;

impl WindowsBackend {
    /// Drains all pending records from every active per-seat shared-memory ring.
    #[must_use]
    pub fn drain_shm_records(&self) -> Vec<(u32, ShmInputRecord)> {
        self.shm.drain_all()
    }

    /// Registers a Tokio sender notified when any ring event is signaled.
    pub fn set_shm_wake_sender(&self, tx: tokio::sync::mpsc::UnboundedSender<()>) {
        self.shm.set_wake_sender(tx);
    }

    pub(super) fn open_shm_ring_impl(
        &self,
        seat_id: u32,
        capacity_entries: u32,
    ) -> Result<ShmRingReady, BackendError> {
        self.shm.open_ring(seat_id, capacity_entries)
    }
}
