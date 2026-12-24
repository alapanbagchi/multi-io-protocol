//! Lease acquisition, exclusive-lease lookup, and atomic lease transfer.

use mio_proto::LeaseMode;

use super::{LeaseAcquireResult, LeaseConflict, LeaseHolder, LeaseManager};

impl LeaseManager {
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
            LeaseMode::None => Ok(LeaseAcquireResult {
                lease_id: self.allocate_lease_id(),
                mode,
                evicted_seat_ids: Vec::new(),
            }),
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
        if let Some(holder) = self.windows.get(&window_id).and_then(|e| e.exclusive) {
            if holder.0 != seat_id {
                return Err(LeaseConflict::HeldBy { seat_id: holder.0 });
            }
        }
        let existing = self
            .windows
            .get(&window_id)
            .and_then(|e| e.shared.get(&seat_id))
            .map(|h| h.1);
        let lease_id = match existing {
            Some(id) => id,
            None => {
                let id = self.allocate_lease_id();
                let holder = LeaseHolder(seat_id, id);
                self.windows
                    .entry(window_id)
                    .or_default()
                    .shared
                    .insert(seat_id, holder);
                id
            }
        };
        Ok(LeaseAcquireResult {
            lease_id,
            mode: LeaseMode::SharedReadOnly,
            evicted_seat_ids: Vec::new(),
        })
    }

    fn acquire_exclusive(
        &mut self,
        seat_id: u32,
        window_id: u64,
        preempt: bool,
    ) -> Result<LeaseAcquireResult, LeaseConflict> {
        let mode = if preempt {
            LeaseMode::ExclusivePreempt
        } else {
            LeaseMode::Exclusive
        };
        let mut evicted_seat_ids = Vec::new();
        if let Some(entry) = self.windows.get(&window_id) {
            if let Some(holder) = entry.exclusive {
                if holder.0 == seat_id {
                    return Ok(LeaseAcquireResult {
                        lease_id: holder.1,
                        mode,
                        evicted_seat_ids,
                    });
                }
                if !preempt {
                    return Err(LeaseConflict::HeldBy { seat_id: holder.0 });
                }
                evicted_seat_ids.push(holder.0);
            }
            for &shared_seat in entry.shared.keys() {
                if shared_seat != seat_id {
                    if !preempt {
                        return Err(LeaseConflict::HeldBy {
                            seat_id: shared_seat,
                        });
                    }
                    if !evicted_seat_ids.contains(&shared_seat) {
                        evicted_seat_ids.push(shared_seat);
                    }
                }
            }
        }
        let lease_id = self.allocate_lease_id();
        let entry = self.windows.entry(window_id).or_default();
        entry.shared.clear();
        entry.exclusive = Some(LeaseHolder(seat_id, lease_id));
        Ok(LeaseAcquireResult {
            lease_id,
            mode,
            evicted_seat_ids,
        })
    }

    /// Checks whether `seat_id` currently owns an exclusive lease on `window_id`.
    pub fn holds_exclusive(&self, seat_id: u32, window_id: u64) -> Result<(), LeaseConflict> {
        let existing = self.windows.get(&window_id).and_then(|e| e.exclusive);
        if existing.is_some_and(|holder| holder.0 == seat_id) {
            Ok(())
        } else {
            Err(LeaseConflict::HeldBy {
                seat_id: existing.map_or(0, |holder| holder.0),
            })
        }
    }

    /// Atomically transfers the exclusive lease on `window_id` from
    /// `from_seat_id` to `to_seat_id` with no unleased gap, assigning a fresh
    /// handle. Fails with the holder (`0` if unleased) when the source does not
    /// own an exclusive lease.
    pub fn transfer_exclusive(
        &mut self,
        from_seat_id: u32,
        to_seat_id: u32,
        window_id: u64,
    ) -> Result<u32, LeaseConflict> {
        let existing = self.windows.get(&window_id).and_then(|e| e.exclusive);
        if existing.is_none_or(|holder| holder.0 != from_seat_id) {
            let seat_id = existing.map_or(0, |holder| holder.0);
            return Err(LeaseConflict::HeldBy { seat_id });
        }
        let lease_id = self.allocate_lease_id();
        let holder = LeaseHolder(to_seat_id, lease_id);
        self.windows.entry(window_id).or_default().exclusive = Some(holder);
        Ok(lease_id)
    }
}
