//! Per-seat Windows lock-free SPSC shared-memory input rings.

use std::collections::HashMap;
use std::mem::size_of;
use std::sync::atomic::{AtomicU32, Ordering};

use mio_core::BackendError;
use mio_proto::shm::{shm_ring_total_bytes, ShmInputRecord, ShmRingHeader};
use mio_proto::{ShmRingReady, MAX_SHM_CAPACITY, SHM_MAGIC};
use parking_lot::Mutex;
use windows::core::HSTRING;
use windows::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
    MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
};
use windows::Win32::System::Threading::CreateEventW;

use crate::raii::OwnedHandle;

mod convert;
pub use convert::shm_record_to_input_op;

/// Manager of per-seat shared-memory rings and wake events.
#[derive(Debug, Default)]
pub(crate) struct ShmRingManager {
    slots: Mutex<HashMap<u32, ShmRingSlot>>,
}

impl ShmRingManager {
    pub(crate) fn open_ring(
        &self,
        seat_id: u32,
        capacity: u32,
    ) -> Result<ShmRingReady, BackendError> {
        if capacity == 0 || !capacity.is_power_of_two() || capacity > MAX_SHM_CAPACITY {
            return Err(BackendError::Unsupported(format!(
                "invalid shared-memory ring capacity {capacity}"
            )));
        }
        let mut slots = self.slots.lock();
        slots.remove(&seat_id);
        let slot = ShmRingSlot::open(seat_id, capacity)?;
        let ready = slot.ready();
        slots.insert(seat_id, slot);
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
        let removed = self.slots.lock().remove(&seat_id);
        drop(removed);
    }
}

#[derive(Debug)]
struct ShmRingSlot {
    _mapping: OwnedHandle,
    event: OwnedHandle,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    header: *mut ShmRingHeader,
    records: *mut ShmInputRecord,
    capacity: u32,
    seat_id: u32,
    ring_bytes: u32,
    name: String,
}

// SAFETY: the mapped header indices are accessed with atomic Acquire/Release
// operations and all slot mutation is serialized by `ShmRingManager`'s mutex.
unsafe impl Send for ShmRingSlot {}

impl ShmRingSlot {
    fn open(seat_id: u32, capacity: u32) -> Result<Self, BackendError> {
        let ring_bytes = shm_ring_total_bytes(capacity)
            .ok_or_else(|| BackendError::Fault("shm ring size overflow".to_owned()))?;
        let pid = std::process::id();
        let name = format!("Local\\mio-shm-{pid}-{seat_id}");
        let event_name = format!("{name}-evt");
        // SAFETY: names are valid NUL-terminated HSTRING values for this call.
        let event = unsafe { CreateEventW(None, false, false, &HSTRING::from(&event_name)) }
            .map_err(|err| BackendError::Fault(format!("CreateEventW failed: {err}")))?;
        let event = OwnedHandle::new(event).ok_or_else(|| {
            BackendError::Fault("CreateEventW returned invalid handle".to_owned())
        })?;
        // SAFETY: INVALID_HANDLE_VALUE creates a pagefile-backed section; the
        // Local\ namespace scopes it to the current interactive session.
        let mapping = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                ring_bytes,
                &HSTRING::from(&name),
            )
        }
        .map_err(|err| BackendError::Fault(format!("CreateFileMappingW failed: {err}")))?;
        let mapping = OwnedHandle::new(mapping)
            .ok_or_else(|| BackendError::Fault("CreateFileMappingW returned null".to_owned()))?;
        // SAFETY: `mapping` is a live section handle and `ring_bytes` covers it.
        let view = unsafe {
            MapViewOfFile(
                mapping.raw(),
                FILE_MAP_ALL_ACCESS,
                0,
                0,
                ring_bytes as usize,
            )
        };
        if view.Value.is_null() {
            return Err(BackendError::Fault(
                "MapViewOfFile failed for shared-memory ring".to_owned(),
            ));
        }
        let base = view.Value.cast::<u8>();
        // SAFETY: the mapped view is at least header + capacity records bytes.
        let header = base.cast::<ShmRingHeader>();
        // SAFETY: header is 64 bytes and records start immediately after it.
        let records = unsafe { base.add(size_of::<ShmRingHeader>()) }.cast::<ShmInputRecord>();
        // SAFETY: the mapping is exclusively owned during initialization.
        unsafe {
            std::ptr::write(
                header,
                ShmRingHeader {
                    magic: SHM_MAGIC,
                    version: 1,
                    capacity,
                    seat_id,
                    write_idx: 0,
                    read_idx: 0,
                    dropped: 0,
                    flags: 0,
                    reserved: [0; 32],
                },
            );
        }
        Ok(Self {
            _mapping: mapping,
            event,
            view,
            header,
            records,
            capacity,
            seat_id,
            ring_bytes,
            name,
        })
    }

    fn ready(&self) -> ShmRingReady {
        ShmRingReady {
            seat_id: self.seat_id,
            shm_descriptor: self.name.clone(),
            ring_bytes: self.ring_bytes,
            signal_handle: self.event.raw().0 as usize as u64,
        }
    }

    fn drain(&self) -> Vec<ShmInputRecord> {
        let mut out = Vec::new();
        if self.capacity == 0 || self.records.is_null() {
            return out;
        }
        // SAFETY: `header` points at the live mapped ring header.
        let (read_atomic, write_atomic) = unsafe {
            (
                std::ptr::addr_of!((*self.header).read_idx).cast::<AtomicU32>(),
                std::ptr::addr_of!((*self.header).write_idx).cast::<AtomicU32>(),
            )
        };
        // SAFETY: the consumer owns `read_idx`; this is the sole reader slot.
        let mut read_idx = unsafe { (&*read_atomic).load(Ordering::Relaxed) };
        loop {
            // SAFETY: producer publishes records before Release-storing write_idx.
            let write_idx = unsafe { (&*write_atomic).load(Ordering::Acquire) };
            if read_idx == write_idx {
                break;
            }
            if write_idx.wrapping_sub(read_idx) > self.capacity {
                read_idx = write_idx.wrapping_sub(self.capacity);
            }
            let slot = (read_idx & (self.capacity - 1)) as usize;
            // SAFETY: slot is within capacity and copied before publishing read.
            let record = unsafe { std::ptr::read(self.records.add(slot)) };
            read_idx = read_idx.wrapping_add(1);
            // SAFETY: consumer publishes the advanced index with Release ordering.
            unsafe {
                (&*read_atomic).store(read_idx, Ordering::Release);
            }
            out.push(record);
        }
        out
    }
}

impl Drop for ShmRingSlot {
    fn drop(&mut self) {
        if !self.view.Value.is_null() {
            // SAFETY: `view` came from MapViewOfFile and is unmapped exactly once.
            unsafe {
                let _ = UnmapViewOfFile(self.view);
            }
        }
    }
}
