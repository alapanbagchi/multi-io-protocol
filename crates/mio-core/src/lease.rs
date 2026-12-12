//! Per-window lease arbitration for exclusive and shared read-only access.

use std::collections::BTreeMap;

use mio_proto::LeaseMode;

/// Result of acquiring a lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeaseAcquireResult {
    /// Assigned lease handle (never zero).
    pub lease_id: u32,
    /// Effective lease mode.
    pub mode: LeaseMode,
    /// Seat evicted by an `ExclusivePreempt` acquisition, if any.
    pub evicted_seat_id: Option<u32>,
}

/// Reason a lease acquisition was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaseConflict {
    /// Another seat currently holds a conflicting lease.
    HeldBy {
        /// Seat identifier holding the conflicting lease.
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

#[derive(Debug, Clone, Copy)]
struct LeaseHolder {
    seat_id: u32,
    lease_id: u32,
}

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

    fn allocate_lease_id(&mut self) -> u32 {
        let id = self.next_lease_id;
        self.next_lease_id = self.next_lease_id.wrapping_add(1).max(1);
        id
    }

    /// Acquires a lease on `window_id` for `seat_id`.
    pub fn acquire(
        &mut self,
        seat_id: u32,
        window_id: u64,
        mode: LeaseMode,
    ) -> Result<LeaseAcquireResult, LeaseConflict> {
        match mode {
            LeaseMode::None => {
                let lease_id = self.allocate_lease_id();
                Ok(LeaseAcquireResult {
                    lease_id,
                    mode,
                    evicted_seat_id: None,
                })
            }
            LeaseMode::SharedReadOnly => self.acquire_shared(seat_id, window_id),
            LeaseMode::Exclusive => self.acquire_exclusive(seat_id, window_id, false),
            LeaseMode::ExclusivePreempt => self.acquire_exclusive(seat_id, window_id, true),
        }
    }

    fn acquire_shared(
        &mut self,
        seat_id: u32,
        window_id: u64,
    ) -> Result<LeaseAcquireResult, LeaseConflict> {
        let entry = self.windows.entry(window_id).or_default();
        if let Some(holder) = entry.exclusive {
            if holder.seat_id != seat_id {
                return Err(LeaseConflict::HeldBy {
                    seat_id: holder.seat_id,
                });
            }
        }
        let lease_id = if let Some(existing) = entry.shared.get(&seat_id) {
            existing.lease_id
        } else {
            let id = self.next_lease_id;
            self.next_lease_id = self.next_lease_id.wrapping_add(1).max(1);
            entry.shared.insert(
                seat_id,
                LeaseHolder {
                    seat_id,
                    lease_id: id,
                },
            );
            id
        };
        Ok(LeaseAcquireResult {
            lease_id,
            mode: LeaseMode::SharedReadOnly,
            evicted_seat_id: None,
        })
    }

    fn acquire_exclusive(
        &mut self,
        seat_id: u32,
        window_id: u64,
        preempt: bool,
    ) -> Result<LeaseAcquireResult, LeaseConflict> {
        let existing = self
            .windows
            .get(&window_id)
            .and_then(|entry| entry.exclusive);
        let mut evicted_seat_id = None;

        match existing {
            Some(holder) if holder.seat_id == seat_id => {
                return Ok(LeaseAcquireResult {
                    lease_id: holder.lease_id,
                    mode: if preempt {
                        LeaseMode::ExclusivePreempt
                    } else {
                        LeaseMode::Exclusive
                    },
                    evicted_seat_id: None,
                });
            }
            Some(holder) if !preempt => {
                return Err(LeaseConflict::HeldBy {
                    seat_id: holder.seat_id,
                });
            }
            Some(holder) => {
                evicted_seat_id = Some(holder.seat_id);
            }
            None => {}
        }

        let lease_id = self.allocate_lease_id();
        let entry = self.windows.entry(window_id).or_default();
        entry.exclusive = Some(LeaseHolder { seat_id, lease_id });
        Ok(LeaseAcquireResult {
            lease_id,
            mode: if preempt {
                LeaseMode::ExclusivePreempt
            } else {
                LeaseMode::Exclusive
            },
            evicted_seat_id,
        })
    }

    /// Checks whether `seat_id` may write to `window_id`.
    ///
    /// Returns the conflicting seat identifier on failure.
    pub fn check_write_access(&self, seat_id: u32, window_id: u64) -> Result<(), u32> {
        let Some(entry) = self.windows.get(&window_id) else {
            return Ok(());
        };
        if let Some(holder) = entry.exclusive {
            if holder.seat_id == seat_id {
                return Ok(());
            }
            return Err(holder.seat_id);
        }
        if entry.shared.contains_key(&seat_id) {
            return Err(seat_id);
        }
        if let Some((&first_seat, _)) = entry.shared.iter().next() {
            return Err(first_seat);
        }
        Ok(())
    }

    /// Releases every lease held by `seat_id`.
    pub fn release_seat(&mut self, seat_id: u32) {
        self.windows.retain(|_, entry| {
            if entry
                .exclusive
                .is_some_and(|holder| holder.seat_id == seat_id)
            {
                entry.exclusive = None;
            }
            entry.shared.remove(&seat_id);
            !entry.is_empty()
        });
    }
}
