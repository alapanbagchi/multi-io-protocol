//! Per-window lease arbitration for exclusive and shared read-only access.

use std::collections::BTreeMap;

use mio_proto::LeaseMode;

mod acquire;

/// Result of acquiring a lease.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseAcquireResult {
    /// Assigned lease handle (never zero).
    pub lease_id: u32,
    /// Effective lease mode.
    pub mode: LeaseMode,
    /// Seats evicted by an `ExclusivePreempt` acquisition.
    pub evicted_seat_ids: Vec<u32>,
}

/// Reason a lease operation was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaseConflict {
    /// Another seat (or no seat, when zero) holds the conflicting lease.
    HeldBy {
        /// Seat identifier holding the conflicting lease; zero if unleased.
        seat_id: u32,
    },
}

impl LeaseConflict {
    /// Returns the seat identifier holding the conflicting lease.
    #[must_use]
    pub const fn holder(&self) -> u32 {
        match self {
            Self::HeldBy { seat_id } => *seat_id,
        }
    }
}

/// Lease holder as `(seat_id, lease_id)`.
#[derive(Debug, Clone, Copy)]
struct LeaseHolder(u32, u32);

#[derive(Debug, Default)]
struct WindowLeases {
    exclusive: Option<LeaseHolder>,
    shared: BTreeMap<u32, LeaseHolder>,
}

impl WindowLeases {
    fn is_empty(&self) -> bool {
        self.exclusive.is_none() && self.shared.is_empty()
    }
}

/// Manages per-window leases held by seats.
#[derive(Debug)]
pub struct LeaseManager {
    windows: BTreeMap<u64, WindowLeases>,
    next_lease_id: u32,
}

impl Default for LeaseManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LeaseManager {
    /// Creates an empty lease manager.
    #[must_use]
    pub fn new() -> Self {
        Self {
            windows: BTreeMap::new(),
            next_lease_id: 1,
        }
    }

    /// Checks whether `seat_id` may write to `window_id`.
    ///
    /// Returns the conflicting seat identifier on failure.
    pub fn check_write_access(&self, seat_id: u32, window_id: u64) -> Result<(), u32> {
        let Some(entry) = self.windows.get(&window_id) else {
            return Ok(());
        };
        if let Some(holder) = entry.exclusive {
            if holder.0 == seat_id {
                return Ok(());
            }
            return Err(holder.0);
        }
        if entry.shared.contains_key(&seat_id) {
            return Err(seat_id);
        }
        if let Some((&first_seat, _)) = entry.shared.iter().next() {
            return Err(first_seat);
        }
        Ok(())
    }

    /// Releases any lease held by `seat_id` on `window_id`.
    pub fn release_seat_window(&mut self, seat_id: u32, window_id: u64) {
        let is_empty = match self.windows.get_mut(&window_id) {
            Some(entry) => {
                if entry.exclusive.is_some_and(|holder| holder.0 == seat_id) {
                    entry.exclusive = None;
                }
                entry.shared.remove(&seat_id);
                entry.is_empty()
            }
            None => false,
        };
        if is_empty {
            self.windows.remove(&window_id);
        }
    }

    /// Releases every lease held by `seat_id`.
    pub fn release_seat(&mut self, seat_id: u32) {
        self.windows.retain(|_, entry| {
            if entry.exclusive.is_some_and(|holder| holder.0 == seat_id) {
                entry.exclusive = None;
            }
            entry.shared.remove(&seat_id);
            !entry.is_empty()
        });
    }
}
